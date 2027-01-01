//! Deterministic textual descriptions of AST nodes.
//!
//! The dump format is intended for golden tests and for tooling that needs a
//! compact structural view of a parsed file. It records spelling and tree
//! structure but deliberately omits source spans, so the output is stable
//! across formatting-only source changes.

use std::fmt::Write as _;

use crate::{
    Annotation, Block, CompilationUnit, ConstructorDecl, Expression, ExpressionKind, FieldDecl,
    Literal, Member, MethodDecl, Modifier, Statement, TypeDecl, TypeRef, TypeRefKind,
};

/// Returns a deterministic, span-free textual description of `unit`.
#[must_use]
pub fn unit(unit: &CompilationUnit) -> String {
    let mut out = String::from("unit\n");
    if let Some(package) = &unit.package {
        let _ = writeln!(out, "  package {}", qualified_name(&package.name));
    }
    for import in &unit.imports {
        let _ = writeln!(out, "  import {}", qualified_name(&import.name));
    }
    for declaration in &unit.declarations {
        write_type_decl(&mut out, 1, declaration);
    }
    out
}

fn write_type_decl(out: &mut String, depth: usize, declaration: &TypeDecl) {
    indent(out, depth);
    let _ = write!(
        out,
        "{} {}",
        declaration.kind.keyword(),
        declaration.name.name
    );
    append_attributes(out, &declaration.annotations, &declaration.modifiers);
    if !declaration.type_parameters.is_empty() {
        let names: Vec<_> = declaration
            .type_parameters
            .iter()
            .map(|parameter| parameter.name.name.as_str())
            .collect();
        let _ = write!(out, " type-params=[{}]", names.join(", "));
    }
    append_type_list(out, " extends", &declaration.extends);
    append_type_list(out, " implements", &declaration.implements);
    out.push('\n');

    for member in &declaration.members {
        write_member(out, depth + 1, member);
    }
    for variant in &declaration.variants {
        indent(out, depth + 1);
        let _ = writeln!(out, "variant {}", variant.name.name);
    }
}

fn write_member(out: &mut String, depth: usize, member: &Member) {
    match member {
        Member::Field(field) => write_field(out, depth, field),
        Member::Constructor(constructor) => write_constructor(out, depth, constructor),
        Member::Method(method) => write_method(out, depth, method),
    }
}

fn write_field(out: &mut String, depth: usize, field: &FieldDecl) {
    indent(out, depth);
    let _ = write!(out, "field {}: {}", field.name.name, type_text(&field.ty));
    append_attributes(out, &field.annotations, &field.modifiers);
    if let Some(initializer) = &field.initializer {
        let _ = write!(out, " = {}", expression_text(initializer));
    }
    out.push('\n');
}

fn write_constructor(out: &mut String, depth: usize, constructor: &ConstructorDecl) {
    indent(out, depth);
    let _ = write!(
        out,
        "constructor {}({})",
        constructor.name.name,
        parameter_text(&constructor.parameters)
    );
    append_attributes(out, &constructor.annotations, &constructor.modifiers);
    out.push('\n');
    write_optional_body(out, depth + 1, constructor.body.as_ref());
}

fn write_method(out: &mut String, depth: usize, method: &MethodDecl) {
    indent(out, depth);
    let _ = write!(
        out,
        "method {}({}): {}",
        method.name.name,
        parameter_text(&method.parameters),
        type_text(&method.return_type)
    );
    append_attributes(out, &method.annotations, &method.modifiers);
    out.push('\n');
    write_optional_body(out, depth + 1, method.body.as_ref());
}

fn parameter_text(parameters: &[crate::Parameter]) -> String {
    parameters
        .iter()
        .map(|parameter| format!("{} {}", type_text(&parameter.ty), parameter.name.name))
        .collect::<Vec<_>>()
        .join(", ")
}

fn write_optional_body(out: &mut String, depth: usize, body: Option<&Block>) {
    match body {
        Some(block) => write_block(out, depth, block),
        None => {
            indent(out, depth);
            out.push_str("no-body\n");
        }
    }
}

fn write_block(out: &mut String, depth: usize, block: &Block) {
    indent(out, depth);
    out.push_str("block\n");
    for statement in &block.statements {
        write_statement(out, depth + 1, statement);
    }
}

fn write_statement(out: &mut String, depth: usize, statement: &Statement) {
    indent(out, depth);
    match statement {
        Statement::Block(block) => {
            // Reuse the block writer without duplicating the indentation.
            out.push_str("block\n");
            for statement in &block.statements {
                write_statement(out, depth + 1, statement);
            }
        }
        Statement::LocalVar(local) => {
            out.push_str("local-var ");
            if let Some(storage) = local.storage {
                out.push_str(storage.keyword());
                out.push(' ');
            }
            if let Some(ownership) = local.ownership {
                out.push_str(ownership.keyword());
                out.push(' ');
            }
            if local.is_final {
                out.push_str("final ");
            }
            match &local.ty {
                Some(ty) => {
                    out.push_str(&type_text(ty));
                    out.push(' ');
                }
                None => out.push_str("var "),
            }
            out.push_str(&local.name.name);
            if let Some(initializer) = &local.initializer {
                out.push_str(" = ");
                out.push_str(&expression_text(initializer));
            }
            out.push('\n');
        }
        Statement::Borrow(borrow) => {
            out.push_str("borrow-local ");
            if borrow.is_mutable {
                out.push_str("mut ");
            }
            match &borrow.ty {
                Some(ty) => {
                    out.push_str(&type_text(ty));
                    out.push(' ');
                }
                None => out.push_str("var "),
            }
            out.push_str(&borrow.name.name);
            out.push_str(" = ");
            out.push_str(&expression_text(&borrow.initializer));
            out.push('\n');
        }
        Statement::Expression { expression, .. } => {
            let _ = writeln!(out, "expr-stmt {}", expression_text(expression));
        }
        Statement::Return { value, .. } => match value {
            Some(value) => {
                let _ = writeln!(out, "return {}", expression_text(value));
            }
            None => out.push_str("return\n"),
        },
        Statement::If {
            condition,
            then_branch,
            else_branch,
            ..
        } => {
            let _ = writeln!(out, "if {}", expression_text(condition));
            write_statement(out, depth + 1, then_branch);
            if let Some(else_branch) = else_branch {
                indent(out, depth);
                out.push_str("else\n");
                write_statement(out, depth + 1, else_branch);
            }
        }
        Statement::While {
            condition, body, ..
        } => {
            let _ = writeln!(out, "while {}", expression_text(condition));
            write_statement(out, depth + 1, body);
        }
        Statement::Unsafe { block, .. } => {
            out.push_str("unsafe\n");
            for statement in &block.statements {
                write_statement(out, depth + 1, statement);
            }
        }
        Statement::Break { .. } => out.push_str("break\n"),
        Statement::Continue { .. } => out.push_str("continue\n"),
        Statement::Empty { .. } => out.push_str("empty\n"),
    }
}

fn expression_text(expression: &Expression) -> String {
    match &expression.kind {
        ExpressionKind::Literal(literal) => match literal {
            Literal::Integer(value) => format!("int({value})"),
            Literal::Float(value) => format!("float({value})"),
            Literal::String(value) => format!("string({value:?})"),
            Literal::Char(value) => format!("char({value:?})"),
            Literal::Boolean(value) => format!("bool({value})"),
            Literal::Null => "null".to_owned(),
        },
        ExpressionKind::Identifier(identifier) => format!("ident({})", identifier.name),
        ExpressionKind::This => "this".to_owned(),
        ExpressionKind::Super => "super".to_owned(),
        ExpressionKind::Parenthesized(inner) => format!("paren({})", expression_text(inner)),
        ExpressionKind::FieldAccess { receiver, name } => {
            format!("field({}, {})", expression_text(receiver), name.name)
        }
        ExpressionKind::Call { callee, arguments } => format!(
            "call({}, [{}])",
            expression_text(callee),
            argument_list_text(arguments)
        ),
        ExpressionKind::New { ty, arguments } => format!(
            "new({}, [{}])",
            type_text(ty),
            argument_list_text(arguments)
        ),
        ExpressionKind::Unary { operator, operand } => {
            format!("unary({}, {})", operator.symbol(), expression_text(operand))
        }
        ExpressionKind::Binary {
            left,
            operator,
            right,
        } => format!(
            "binary({}, {}, {})",
            operator.symbol(),
            expression_text(left),
            expression_text(right)
        ),
        ExpressionKind::Assignment {
            target,
            operator,
            value,
        } => format!(
            "assign({}, {}, {})",
            operator.symbol(),
            expression_text(target),
            expression_text(value)
        ),
        ExpressionKind::Cast { expression, ty } => {
            format!("cast({}, {})", expression_text(expression), type_text(ty))
        }
        ExpressionKind::Index { target, index } => {
            format!(
                "index({}, {})",
                expression_text(target),
                expression_text(index)
            )
        }
        ExpressionKind::Move(inner) => format!("move({})", expression_text(inner)),
    }
}

fn argument_list_text(arguments: &[Expression]) -> String {
    arguments
        .iter()
        .map(expression_text)
        .collect::<Vec<_>>()
        .join(", ")
}

fn type_text(ty: &TypeRef) -> String {
    let mut text = match &ty.kind {
        TypeRefKind::Primitive(primitive) => primitive.keyword().to_owned(),
        TypeRefKind::Named(named) => {
            let mut name = qualified_name(&named.name);
            if !named.type_arguments.is_empty() {
                let arguments = named
                    .type_arguments
                    .iter()
                    .map(type_text)
                    .collect::<Vec<_>>()
                    .join(", ");
                name.push('<');
                name.push_str(&arguments);
                name.push('>');
            }
            name
        }
        TypeRefKind::Pointer { is_const, target } => {
            if *is_const {
                format!("ptr<const {}>", type_text(target))
            } else {
                format!("ptr<{}>", type_text(target))
            }
        }
    };
    if ty.nullable {
        text.push('?');
    }
    for _ in 0..ty.array_dimensions {
        text.push_str("[]");
    }
    text
}

fn qualified_name(name: &crate::QualifiedName) -> String {
    name.segments
        .iter()
        .map(|segment| segment.name.as_str())
        .collect::<Vec<_>>()
        .join(".")
}

fn append_attributes(out: &mut String, annotations: &[Annotation], modifiers: &[Modifier]) {
    if !annotations.is_empty() {
        let names: Vec<_> = annotations
            .iter()
            .map(|annotation| match &annotation.value {
                Some(value) => {
                    format!("@{}({value:?})", qualified_name(&annotation.name))
                }
                None => format!("@{}", qualified_name(&annotation.name)),
            })
            .collect();
        let _ = write!(out, " annotations=[{}]", names.join(", "));
    }
    if !modifiers.is_empty() {
        let names: Vec<_> = modifiers
            .iter()
            .map(|modifier| modifier.keyword())
            .collect();
        let _ = write!(out, " mods=[{}]", names.join(", "));
    }
}

fn append_type_list(out: &mut String, label: &str, types: &[TypeRef]) {
    if !types.is_empty() {
        let rendered: Vec<_> = types.iter().map(type_text).collect();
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
    use crate::{ExpressionKind, Ident, Literal, TypeDeclKind};
    use tegal_source::{FileId, SourceSpan};

    fn span() -> SourceSpan {
        SourceSpan::new(FileId::new(0), 0, 0).expect("valid empty span")
    }

    #[test]
    fn empty_unit_dumps_to_a_single_line() {
        let compilation_unit = CompilationUnit {
            package: None,
            imports: Vec::new(),
            declarations: Vec::new(),
            span: span(),
        };
        assert_eq!(unit(&compilation_unit), "unit\n");
    }

    #[test]
    fn dump_includes_structure_and_escapes_literals() {
        let statement = Statement::Expression {
            expression: Expression {
                kind: ExpressionKind::Literal(Literal::String("a\"b\n".to_owned())),
                span: span(),
            },
            span: span(),
        };
        let compilation_unit = CompilationUnit {
            package: None,
            imports: Vec::new(),
            declarations: vec![TypeDecl {
                annotations: Vec::new(),
                modifiers: vec![Modifier::Public],
                kind: TypeDeclKind::Class,
                name: Ident {
                    name: "Main".to_owned(),
                    span: span(),
                },
                type_parameters: Vec::new(),
                extends: Vec::new(),
                implements: Vec::new(),
                members: vec![Member::Method(MethodDecl {
                    annotations: Vec::new(),
                    modifiers: Vec::new(),
                    return_type: TypeRef {
                        kind: TypeRefKind::Primitive(crate::PrimitiveType::Void),
                        nullable: false,
                        array_dimensions: 0,
                        span: span(),
                    },
                    name: Ident {
                        name: "run".to_owned(),
                        span: span(),
                    },
                    parameters: Vec::new(),
                    body: Some(Block {
                        statements: vec![statement],
                        span: span(),
                    }),
                    span: span(),
                })],
                variants: Vec::new(),
                span: span(),
            }],
            span: span(),
        };

        let dumped = unit(&compilation_unit);
        assert!(dumped.contains("class Main mods=[public]\n"));
        assert!(dumped.contains("method run(): void\n"));
        assert!(dumped.contains("expr-stmt string(\"a\\\"b\\n\")\n"));
    }
}
