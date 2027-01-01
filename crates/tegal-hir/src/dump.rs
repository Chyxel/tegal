//! Deterministic textual descriptions of typed HIR.
//!
//! The dump is intended for tests, debugging, and tooling. It includes typed
//! IDs and resolved types but omits source spans so output is stable across
//! formatting-only changes.

use std::fmt::Write as _;

use tegal_ast::Literal;

use crate::{
    BorrowKind, CallTarget, HirBlock, HirExpr, HirExprKind, HirFunction, HirStatement, HirType,
    HirUnit, MemberVisibility,
};

/// Returns a deterministic textual description of `unit`.
#[must_use]
pub fn unit(unit: &HirUnit) -> String {
    let mut out = String::from("hir\n");
    for module in &unit.modules {
        let _ = write!(out, "  module #{} ", module.id.raw());
        if let Some(package) = &module.package {
            let _ = writeln!(out, "package {package}");
        } else {
            out.push_str("<unnamed>\n");
        }
        for import in &module.imports {
            let _ = writeln!(out, "    import {import}");
        }
        for type_decl in unit
            .types
            .iter()
            .filter(|type_decl| type_decl.module == module.id)
        {
            write_type(&mut out, unit, type_decl);
        }
    }
    out
}

fn write_type(out: &mut String, unit: &HirUnit, type_decl: &HirType) {
    let _ = write!(
        out,
        "  {} {} #{}",
        type_decl.kind.keyword(),
        type_decl.name,
        type_decl.id.raw()
    );
    if type_decl.is_abstract {
        out.push_str(" abstract");
    }
    if type_decl.is_final {
        out.push_str(" final");
    }
    if type_decl.is_public {
        out.push_str(" public");
    }
    if !type_decl.type_parameters.is_empty() {
        let _ = write!(
            out,
            " type-params=[{}]",
            type_decl.type_parameters.join(", ")
        );
    }
    write_type_list(out, " extends", &type_decl.extends);
    write_type_list(out, " implements", &type_decl.implements);
    out.push('\n');

    for field in &type_decl.fields {
        let _ = write!(
            out,
            "    field #{} {}: {}",
            field.id.raw(),
            field.name,
            field.ty
        );
        write_visibility(out, field.visibility);
        if field.is_static {
            out.push_str(" static");
        }
        if field.is_final {
            out.push_str(" final");
        }
        if let Some(symbol) = &field.extern_symbol {
            let _ = write!(out, " extern({symbol})");
        }
        out.push('\n');
        if let Some(initializer) = &field.initializer {
            let _ = writeln!(out, "      init {}", expression_text(unit, initializer));
        }
    }

    for function_id in &type_decl.functions {
        if let Some(function) = unit.function(*function_id) {
            write_function(out, unit, function);
        }
    }

    for variant in &type_decl.variants {
        let _ = writeln!(out, "    variant {}", variant.name);
    }
}

fn write_function(out: &mut String, unit: &HirUnit, function: &HirFunction) {
    let _ = write!(
        out,
        "    function #{} {}.{}",
        function.id.raw(),
        owner_name(unit, function),
        function.name
    );
    write_visibility(out, function.visibility);
    if function.is_constructor {
        out.push_str(" constructor");
    }
    if function.is_static {
        out.push_str(" static");
    }
    if function.is_abstract {
        out.push_str(" abstract");
    }
    if function.is_no_heap {
        out.push_str(" no-heap");
    }
    if function.is_unsafe {
        out.push_str(" unsafe");
    }
    if let Some(symbol) = &function.extern_symbol {
        let _ = write!(out, " extern({symbol})");
    }
    if function.is_destructor {
        out.push_str(" destructor");
    }
    let parameters: Vec<String> = function
        .parameters
        .iter()
        .map(|parameter| {
            format!(
                "{} local#{}: {}",
                parameter.name,
                parameter.local.raw(),
                parameter.ty
            )
        })
        .collect();
    let _ = writeln!(out, "({}): {}", parameters.join(", "), function.return_type);
    match &function.body {
        Some(body) => write_block(out, unit, 3, body),
        None => {
            out.push_str("      no-body\n");
        }
    }
}

fn write_visibility(out: &mut String, visibility: MemberVisibility) {
    if let Some(keyword) = visibility.keyword() {
        out.push(' ');
        out.push_str(keyword);
    }
}

fn owner_name<'a>(unit: &'a HirUnit, function: &HirFunction) -> &'a str {
    unit.type_decl(function.owner)
        .map_or("<unknown>", |owner| owner.name.as_str())
}

fn write_block(out: &mut String, unit: &HirUnit, depth: usize, block: &HirBlock) {
    indent(out, depth);
    out.push_str("block\n");
    for statement in &block.statements {
        write_statement(out, unit, depth + 1, statement);
    }
}

fn write_statement(out: &mut String, unit: &HirUnit, depth: usize, statement: &HirStatement) {
    indent(out, depth);
    match statement {
        HirStatement::Block(block) => {
            write_block(out, unit, depth, block);
        }
        HirStatement::Local {
            local, initializer, ..
        } => {
            let _ = write!(
                out,
                "{} #{} {}: {}",
                match local.borrow {
                    Some(_) => "borrow",
                    None => "local",
                },
                local.id.raw(),
                local.name,
                local.ty
            );
            if let Some(kind) = local.borrow {
                let suffix = match kind {
                    BorrowKind::Shared => "shared",
                    BorrowKind::Exclusive => "mut",
                };
                let _ = write!(out, " {suffix}");
            }
            if local.is_final {
                out.push_str(" final");
            }
            if let Some(storage) = local.storage {
                let _ = write!(out, " storage={}", storage.keyword());
            }
            if let Some(ownership) = local.ownership {
                let _ = write!(out, " ownership={}", ownership.keyword());
            }
            if let Some(initializer) = initializer {
                let _ = write!(out, " = {}", expression_text(unit, initializer));
            }
            out.push('\n');
        }
        HirStatement::Expression { expression, .. } => {
            let _ = writeln!(out, "expr-stmt {}", expression_text(unit, expression));
        }
        HirStatement::Return { value, .. } => match value {
            Some(value) => {
                let _ = writeln!(out, "return {}", expression_text(unit, value));
            }
            None => out.push_str("return\n"),
        },
        HirStatement::If {
            condition,
            then_branch,
            else_branch,
            ..
        } => {
            let _ = writeln!(out, "if {}", expression_text(unit, condition));
            write_statement(out, unit, depth + 1, then_branch);
            if let Some(else_branch) = else_branch {
                indent(out, depth);
                out.push_str("else\n");
                write_statement(out, unit, depth + 1, else_branch);
            }
        }
        HirStatement::While {
            condition, body, ..
        } => {
            let _ = writeln!(out, "while {}", expression_text(unit, condition));
            write_statement(out, unit, depth + 1, body);
        }
        HirStatement::Unsafe { block, .. } => {
            out.push_str("unsafe\n");
            write_block(out, unit, depth + 1, block);
        }
        HirStatement::Break { .. } => out.push_str("break\n"),
        HirStatement::Continue { .. } => out.push_str("continue\n"),
        HirStatement::Empty { .. } => out.push_str("empty\n"),
    }
}

fn expression_text(unit: &HirUnit, expression: &HirExpr) -> String {
    let text = match &expression.kind {
        HirExprKind::Literal(literal) => match literal {
            Literal::Integer(value) => format!("int({value})"),
            Literal::Float(value) => format!("float({value})"),
            Literal::String(value) => format!("string({value:?})"),
            Literal::Char(value) => format!("char({value:?})"),
            Literal::Boolean(value) => format!("bool({value})"),
            Literal::Null => "null".to_owned(),
        },
        HirExprKind::Local(id) => format!("local#{}", id.raw()),
        HirExprKind::This => "this".to_owned(),
        HirExprKind::Super => "super".to_owned(),
        HirExprKind::Field { receiver, field } => {
            let field_text = unit.field(*field).map_or_else(
                || format!("field#{}", field.raw()),
                |found| format!("field#{} {}", field.raw(), found.name),
            );
            match receiver {
                Some(receiver) => format!("{}({})", field_text, expression_text(unit, receiver)),
                None => format!("{}(static)", field_text),
            }
        }
        HirExprKind::Call {
            target,
            receiver,
            arguments,
        } => {
            let target_text = match target {
                CallTarget::Function(id) => match unit.function(*id) {
                    Some(function) => format!("fn#{} {}", id.raw(), function.name),
                    None => format!("fn#{}", id.raw()),
                },
                CallTarget::Builtin(builtin) => format!("builtin {}", builtin.name()),
            };
            let receiver_text = receiver
                .as_ref()
                .map(|receiver| format!(" receiver={}", expression_text(unit, receiver)))
                .unwrap_or_default();
            format!(
                "call({}{}, [{}])",
                target_text,
                receiver_text,
                argument_list_text(unit, arguments)
            )
        }
        HirExprKind::New {
            type_def,
            arguments,
        } => {
            let name = unit
                .type_decl(*type_def)
                .map_or("<unknown>", |type_decl| type_decl.name.as_str());
            format!(
                "new({} #{}, [{}])",
                name,
                type_def.raw(),
                argument_list_text(unit, arguments)
            )
        }
        HirExprKind::SuperCall {
            type_def,
            constructor,
            arguments,
        } => {
            let name = unit
                .type_decl(*type_def)
                .map_or("<unknown>", |type_decl| type_decl.name.as_str());
            let constructor_text = constructor
                .map(|id| format!(" ctor#{}", id.raw()))
                .unwrap_or_default();
            format!(
                "super({} #{}{}, [{}])",
                name,
                type_def.raw(),
                constructor_text,
                argument_list_text(unit, arguments)
            )
        }
        HirExprKind::EnumConstant { type_def, variant } => {
            let name = unit
                .type_decl(*type_def)
                .map_or("<unknown>", |type_decl| type_decl.name.as_str());
            format!("enum-const({name} #{}, {variant})", type_def.raw())
        }
        HirExprKind::Unary { operator, operand } => {
            format!(
                "unary({}, {})",
                operator.symbol(),
                expression_text(unit, operand)
            )
        }
        HirExprKind::Binary {
            left,
            operator,
            right,
        } => format!(
            "binary({}, {}, {})",
            operator.symbol(),
            expression_text(unit, left),
            expression_text(unit, right)
        ),
        HirExprKind::Assignment {
            target,
            operator,
            value,
        } => format!(
            "assign({}, {}, {})",
            operator.symbol(),
            expression_text(unit, target),
            expression_text(unit, value)
        ),
        HirExprKind::Cast { expression, ty } => {
            format!("cast({}, {})", expression_text(unit, expression), ty)
        }
        HirExprKind::Move(inner) => format!("move({})", expression_text(unit, inner)),
        HirExprKind::WeakUpgrade { weak } => {
            format!("weak-upgrade({})", expression_text(unit, weak))
        }
        HirExprKind::Error => "{error}".to_owned(),
    };
    format!("{}: {}", text, expression.ty)
}

fn argument_list_text(unit: &HirUnit, arguments: &[HirExpr]) -> String {
    arguments
        .iter()
        .map(|argument| expression_text(unit, argument))
        .collect::<Vec<_>>()
        .join(", ")
}

fn write_type_list(out: &mut String, label: &str, types: &[crate::Type]) {
    if !types.is_empty() {
        let rendered: Vec<String> = types.iter().map(ToString::to_string).collect();
        let _ = write!(out, "{label}=[{}]", rendered.join(", "));
    }
}

fn indent(out: &mut String, depth: usize) {
    for _ in 0..depth {
        out.push_str("  ");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{HirExprKind, Type};
    use tegal_ast::{PrimitiveType, TypeDeclKind};
    use tegal_source::{FileId, SourceSpan};

    fn span() -> SourceSpan {
        SourceSpan::new(FileId::new(0), 0, 0).expect("valid empty span")
    }

    #[test]
    fn empty_unit_dumps_to_a_single_line() {
        let hir = HirUnit {
            modules: Vec::new(),
            types: Vec::new(),
            functions: Vec::new(),
        };
        assert_eq!(unit(&hir), "hir\n");
    }

    #[test]
    fn dump_includes_resolved_types_and_ids() {
        let hir = HirUnit {
            modules: vec![crate::HirModule {
                id: crate::ModuleId::new(0),
                file: FileId::new(0),
                package: Some("app".to_owned()),
                imports: vec!["app.Helper".to_owned()],
            }],
            types: vec![HirType {
                id: crate::TypeDefId::new(0),
                module: crate::ModuleId::new(0),
                name: "A".to_owned(),
                kind: TypeDeclKind::Class,
                is_abstract: false,
                is_final: false,
                is_public: false,
                type_parameters: Vec::new(),
                extends: Vec::new(),
                implements: Vec::new(),
                fields: Vec::new(),
                functions: Vec::new(),
                variants: Vec::new(),
                span: span(),
            }],
            functions: Vec::new(),
        };
        let dumped = unit(&hir);
        assert!(dumped.contains("module #0 package app\n"));
        assert!(dumped.contains("import app.Helper\n"));
        assert!(dumped.contains("class A #0\n"));
        assert_eq!(
            expression_text(
                &hir,
                &HirExpr {
                    ty: Type::primitive(PrimitiveType::Int),
                    kind: HirExprKind::Literal(Literal::Integer("1".to_owned())),
                    span: span(),
                }
            ),
            "int(1): int"
        );
    }
}
