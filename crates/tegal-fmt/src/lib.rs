//! Canonical pretty-printer for the initial Tegal grammar subset.
//!
//! The formatter prints a parsed [`CompilationUnit`] with four-space
//! indentation, one declaration or statement per line, and single spaces
//! around binary operators. Output is deterministic and re-parses to the same
//! tree structure.
//!
//! Comments are not represented in the AST, so the formatter does not
//! preserve them. Callers that rewrite files should check the source for
//! comments first (the lexer exposes comment spans through
//! `LexResult::comments`).

use std::fmt::Write as _;

use tegal_ast::{
    Annotation, BinaryOperator, Block, CompilationUnit, Expression, ExpressionKind, FieldDecl,
    Literal, Member, Modifier, NamedType, Parameter, QualifiedName, Statement, TypeDecl,
    TypeDeclKind, TypeRef, TypeRefKind, UnaryOperator,
};
use tegal_diagnostics::Diagnostic;
use tegal_source::FileId;

const PREC_ASSIGNMENT: u8 = 1;
const PREC_LOGICAL_OR: u8 = 2;
const PREC_LOGICAL_AND: u8 = 3;
const PREC_BIT_OR: u8 = 4;
const PREC_BIT_XOR: u8 = 5;
const PREC_BIT_AND: u8 = 6;
const PREC_EQUALITY: u8 = 7;
const PREC_RELATIONAL: u8 = 8;
const PREC_ADDITIVE: u8 = 9;
const PREC_MULTIPLICATIVE: u8 = 10;
const PREC_CAST: u8 = 11;
const PREC_UNARY: u8 = 12;
const PREC_POSTFIX: u8 = 13;
const PREC_PRIMARY: u8 = 14;

/// Formats a parsed compilation unit into canonical Tegal source text.
///
/// The returned text ends with a newline unless the unit is empty, in which
/// case it is the empty string.
#[must_use]
pub fn format_unit(unit: &CompilationUnit) -> String {
    let mut printer = Printer::new();
    printer.compilation_unit(unit);
    printer.out
}

/// Parses and formats Tegal source text.
///
/// Returns the parse diagnostics instead of formatted text when the source
/// contains lexical or syntax errors.
///
/// # Errors
///
/// Returns every diagnostic produced while lexing and parsing `text`.
pub fn format_source(file: FileId, text: &str) -> Result<String, Vec<Diagnostic>> {
    let parsed = tegal_parser::parse(file, text);
    let (unit, diagnostics) = parsed.into_parts();
    if diagnostics.is_empty() {
        Ok(format_unit(&unit))
    } else {
        Err(diagnostics)
    }
}

struct Printer {
    out: String,
    indent: usize,
}

impl Printer {
    fn new() -> Self {
        Self {
            out: String::new(),
            indent: 0,
        }
    }

    fn push_indent(&mut self) {
        for _ in 0..self.indent {
            self.out.push_str("    ");
        }
    }

    fn blank_line(&mut self) {
        self.out.push('\n');
    }

    fn compilation_unit(&mut self, unit: &CompilationUnit) {
        let has_types = !unit.declarations.is_empty();
        if let Some(package) = &unit.package {
            let _ = writeln!(self.out, "package {};", qualified_name(&package.name));
            if !unit.imports.is_empty() || has_types {
                self.blank_line();
            }
        }
        for import in &unit.imports {
            let _ = writeln!(self.out, "import {};", qualified_name(&import.name));
        }
        if !unit.imports.is_empty() && has_types {
            self.blank_line();
        }
        for (index, declaration) in unit.declarations.iter().enumerate() {
            if index > 0 {
                self.blank_line();
            }
            self.type_decl(declaration);
        }
    }

    fn type_decl(&mut self, declaration: &TypeDecl) {
        self.annotation_lines(&declaration.annotations);
        self.push_indent();
        self.modifiers(&declaration.modifiers);
        let _ = write!(
            self.out,
            "{} {}",
            declaration.kind.keyword(),
            declaration.name.name
        );
        if !declaration.type_parameters.is_empty() {
            let names: Vec<_> = declaration
                .type_parameters
                .iter()
                .map(|parameter| parameter.name.name.as_str())
                .collect();
            let _ = write!(self.out, "<{}>", names.join(", "));
        }
        if !declaration.extends.is_empty() {
            self.out.push_str(" extends ");
            self.type_list(&declaration.extends);
        }
        if !declaration.implements.is_empty() {
            self.out.push_str(" implements ");
            self.type_list(&declaration.implements);
        }
        if declaration.kind == TypeDeclKind::Enum {
            if declaration.variants.is_empty() {
                self.out.push_str(" {}\n");
                return;
            }
            self.out.push_str(" {\n");
            self.indent += 1;
            for (index, variant) in declaration.variants.iter().enumerate() {
                self.push_indent();
                self.out.push_str(&variant.name.name);
                if index + 1 < declaration.variants.len() {
                    self.out.push(',');
                }
                self.out.push('\n');
            }
            self.indent -= 1;
            self.push_indent();
            self.out.push_str("}\n");
            return;
        }
        if declaration.members.is_empty() {
            self.out.push_str(" {}\n");
            return;
        }
        self.out.push_str(" {\n");
        self.indent += 1;
        for (index, member) in declaration.members.iter().enumerate() {
            if index > 0 {
                self.blank_line();
            }
            self.member(member);
        }
        self.indent -= 1;
        self.push_indent();
        self.out.push_str("}\n");
    }

    fn annotation_lines(&mut self, annotations: &[Annotation]) {
        for annotation in annotations {
            self.push_indent();
            let _ = write!(self.out, "@{}", qualified_name(&annotation.name));
            if let Some(value) = &annotation.value {
                self.out.push_str("(\"");
                for ch in value.chars() {
                    escape_char(&mut self.out, ch, '"');
                }
                self.out.push_str("\")");
            }
            self.out.push('\n');
        }
    }

    fn modifiers(&mut self, modifiers: &[Modifier]) {
        for modifier in modifiers {
            self.out.push_str(modifier.keyword());
            self.out.push(' ');
        }
    }

    fn type_list(&mut self, types: &[TypeRef]) {
        let rendered: Vec<_> = types.iter().map(type_text).collect();
        self.out.push_str(&rendered.join(", "));
    }

    fn member(&mut self, member: &Member) {
        match member {
            Member::Field(field) => self.field(field),
            Member::Constructor(constructor) => {
                self.member_header(
                    &constructor.annotations,
                    &constructor.modifiers,
                    None,
                    &constructor.name.name,
                    &constructor.parameters,
                );
                self.member_body(constructor.body.as_ref());
            }
            Member::Method(method) => {
                let return_type = type_text(&method.return_type);
                self.member_header(
                    &method.annotations,
                    &method.modifiers,
                    Some(&return_type),
                    &method.name.name,
                    &method.parameters,
                );
                self.member_body(method.body.as_ref());
            }
        }
    }

    fn field(&mut self, field: &FieldDecl) {
        self.annotation_lines(&field.annotations);
        self.push_indent();
        self.modifiers(&field.modifiers);
        let _ = write!(self.out, "{} {}", type_text(&field.ty), field.name.name);
        if let Some(initializer) = &field.initializer {
            self.out.push_str(" = ");
            self.write_expr(initializer, PREC_ASSIGNMENT);
        }
        self.out.push_str(";\n");
    }

    fn member_header(
        &mut self,
        annotations: &[Annotation],
        modifiers: &[Modifier],
        prefix: Option<&str>,
        name: &str,
        parameters: &[Parameter],
    ) {
        self.annotation_lines(annotations);
        self.push_indent();
        self.modifiers(modifiers);
        if let Some(prefix) = prefix {
            self.out.push_str(prefix);
            self.out.push(' ');
        }
        self.out.push_str(name);
        self.out.push('(');
        let rendered: Vec<_> = parameters
            .iter()
            .map(|parameter| format!("{} {}", type_text(&parameter.ty), parameter.name.name))
            .collect();
        self.out.push_str(&rendered.join(", "));
        self.out.push(')');
    }

    fn member_body(&mut self, body: Option<&Block>) {
        match body {
            Some(block) => {
                self.out.push(' ');
                self.block_text(block);
                self.out.push('\n');
            }
            None => self.out.push_str(";\n"),
        }
    }

    fn block_text(&mut self, block: &Block) {
        if block.statements.is_empty() {
            self.out.push_str("{}");
            return;
        }
        self.out.push_str("{\n");
        self.indent += 1;
        for statement in &block.statements {
            self.statement(statement);
        }
        self.indent -= 1;
        self.push_indent();
        self.out.push('}');
    }

    fn statement(&mut self, statement: &Statement) {
        match statement {
            Statement::Block(block) => {
                self.push_indent();
                self.block_text(block);
                self.out.push('\n');
            }
            Statement::Unsafe { block, .. } => {
                self.push_indent();
                self.out.push_str("unsafe ");
                self.block_text(block);
                self.out.push('\n');
            }
            Statement::LocalVar(local) => {
                self.push_indent();
                if let Some(storage) = local.storage {
                    self.out.push_str(storage.keyword());
                    self.out.push(' ');
                }
                if let Some(ownership) = local.ownership {
                    self.out.push_str(ownership.keyword());
                    self.out.push(' ');
                }
                if local.is_final {
                    self.out.push_str("final ");
                }
                match &local.ty {
                    Some(ty) => {
                        self.out.push_str(&type_text(ty));
                        self.out.push(' ');
                    }
                    None => self.out.push_str("var "),
                }
                self.out.push_str(&local.name.name);
                if let Some(initializer) = &local.initializer {
                    self.out.push_str(" = ");
                    self.write_expr(initializer, PREC_ASSIGNMENT);
                }
                self.out.push_str(";\n");
            }
            Statement::Borrow(borrow) => {
                self.push_indent();
                self.out.push_str("borrow ");
                if borrow.is_mutable {
                    self.out.push_str("mut ");
                }
                match &borrow.ty {
                    Some(ty) => {
                        self.out.push_str(&type_text(ty));
                        self.out.push(' ');
                    }
                    None => self.out.push_str("var "),
                }
                self.out.push_str(&borrow.name.name);
                self.out.push_str(" = ");
                self.write_expr(&borrow.initializer, PREC_ASSIGNMENT);
                self.out.push_str(";\n");
            }
            Statement::Expression { expression, .. } => {
                self.push_indent();
                self.write_expr(expression, PREC_ASSIGNMENT);
                self.out.push_str(";\n");
            }
            Statement::Return { value, .. } => {
                self.push_indent();
                self.out.push_str("return");
                if let Some(value) = value {
                    self.out.push(' ');
                    self.write_expr(value, PREC_ASSIGNMENT);
                }
                self.out.push_str(";\n");
            }
            Statement::If {
                condition,
                then_branch,
                else_branch,
                ..
            } => {
                self.push_indent();
                self.if_tail(condition, then_branch, else_branch.as_deref());
            }
            Statement::While {
                condition, body, ..
            } => {
                self.push_indent();
                self.out.push_str("while (");
                self.write_expr(condition, PREC_ASSIGNMENT);
                self.out.push(')');
                match body.as_ref() {
                    Statement::Block(block) => {
                        self.out.push(' ');
                        self.block_text(block);
                        self.out.push('\n');
                    }
                    other => {
                        self.out.push('\n');
                        self.indent += 1;
                        self.statement(other);
                        self.indent -= 1;
                    }
                }
            }
            Statement::Break { .. } => {
                self.push_indent();
                self.out.push_str("break;\n");
            }
            Statement::Continue { .. } => {
                self.push_indent();
                self.out.push_str("continue;\n");
            }
            Statement::Empty { .. } => {
                self.push_indent();
                self.out.push_str(";\n");
            }
        }
    }

    fn if_tail(
        &mut self,
        condition: &Expression,
        then_branch: &Statement,
        else_branch: Option<&Statement>,
    ) {
        self.out.push_str("if (");
        self.write_expr(condition, PREC_ASSIGNMENT);
        self.out.push(')');
        if let Statement::Block(block) = then_branch {
            self.out.push(' ');
            self.block_text(block);
            if let Some(else_branch) = else_branch {
                self.out.push_str(" else");
                self.else_tail(else_branch);
            } else {
                self.out.push('\n');
            }
        } else {
            self.out.push('\n');
            self.indent += 1;
            self.statement(then_branch);
            self.indent -= 1;
            if let Some(else_branch) = else_branch {
                self.push_indent();
                self.out.push_str("else");
                self.else_tail(else_branch);
            }
        }
    }

    fn else_tail(&mut self, else_branch: &Statement) {
        match else_branch {
            Statement::If {
                condition,
                then_branch,
                else_branch,
                ..
            } => {
                self.out.push(' ');
                self.if_tail(condition, then_branch, else_branch.as_deref());
            }
            Statement::Block(block) => {
                self.out.push(' ');
                self.block_text(block);
                self.out.push('\n');
            }
            other => {
                self.out.push('\n');
                self.indent += 1;
                self.statement(other);
                self.indent -= 1;
            }
        }
    }

    fn write_expr(&mut self, expression: &Expression, minimum: u8) {
        let precedence = expression_precedence(expression);
        let wrapped = precedence < minimum;
        if wrapped {
            self.out.push('(');
        }
        match &expression.kind {
            ExpressionKind::Literal(literal) => self.literal(literal),
            ExpressionKind::Identifier(identifier) => self.out.push_str(&identifier.name),
            ExpressionKind::This => self.out.push_str("this"),
            ExpressionKind::Super => self.out.push_str("super"),
            ExpressionKind::Parenthesized(inner) => {
                self.out.push('(');
                self.write_expr(inner, PREC_ASSIGNMENT);
                self.out.push(')');
            }
            ExpressionKind::FieldAccess { receiver, name } => {
                self.write_expr(receiver, PREC_POSTFIX);
                self.out.push('.');
                self.out.push_str(&name.name);
            }
            ExpressionKind::Call { callee, arguments } => {
                self.write_expr(callee, PREC_POSTFIX);
                self.arguments(arguments);
            }
            ExpressionKind::New { ty, arguments } => {
                self.out.push_str("new ");
                self.out.push_str(&type_text(ty));
                self.arguments(arguments);
            }
            ExpressionKind::Unary { operator, operand } => self.unary(*operator, operand),
            ExpressionKind::Binary {
                left,
                operator,
                right,
            } => {
                let precedence = binary_precedence(*operator);
                self.write_expr(left, precedence);
                let _ = write!(self.out, " {} ", operator.symbol());
                self.write_expr(right, precedence + 1);
            }
            ExpressionKind::Assignment {
                target,
                operator,
                value,
            } => {
                self.write_expr(target, PREC_ASSIGNMENT + 1);
                let _ = write!(self.out, " {} ", operator.symbol());
                self.write_expr(value, PREC_ASSIGNMENT);
            }
            ExpressionKind::Cast { expression, ty } => {
                self.write_expr(expression, PREC_CAST);
                self.out.push_str(" as ");
                self.out.push_str(&type_text(ty));
            }
            ExpressionKind::Index { target, index } => {
                self.write_expr(target, PREC_POSTFIX);
                self.out.push('[');
                self.write_expr(index, PREC_ASSIGNMENT);
                self.out.push(']');
            }
            ExpressionKind::Move(inner) => {
                self.out.push_str("move ");
                self.write_expr(inner, PREC_UNARY);
            }
        }
        if wrapped {
            self.out.push(')');
        }
    }

    fn unary(&mut self, operator: UnaryOperator, operand: &Expression) {
        self.out.push_str(operator.symbol());
        // `--` and `++` would lex as increment tokens; a space keeps two unary
        // signs separate without adding parentheses that would change the AST.
        let repeats_sign = matches!(
            (operator, &operand.kind),
            (
                UnaryOperator::Negate,
                ExpressionKind::Unary {
                    operator: UnaryOperator::Negate,
                    ..
                }
            ) | (
                UnaryOperator::Plus,
                ExpressionKind::Unary {
                    operator: UnaryOperator::Plus,
                    ..
                }
            )
        );
        if repeats_sign {
            self.out.push(' ');
        }
        self.write_expr(operand, PREC_UNARY);
    }

    fn arguments(&mut self, arguments: &[Expression]) {
        self.out.push('(');
        for (index, argument) in arguments.iter().enumerate() {
            if index > 0 {
                self.out.push_str(", ");
            }
            self.write_expr(argument, PREC_ASSIGNMENT);
        }
        self.out.push(')');
    }

    fn literal(&mut self, literal: &Literal) {
        match literal {
            Literal::Integer(value) | Literal::Float(value) => self.out.push_str(value),
            Literal::Boolean(true) => self.out.push_str("true"),
            Literal::Boolean(false) => self.out.push_str("false"),
            Literal::Null => self.out.push_str("null"),
            Literal::String(value) => {
                self.out.push('"');
                for ch in value.chars() {
                    escape_char(&mut self.out, ch, '"');
                }
                self.out.push('"');
            }
            Literal::Char(value) => {
                self.out.push('\'');
                escape_char(&mut self.out, *value, '\'');
                self.out.push('\'');
            }
        }
    }
}

fn expression_precedence(expression: &Expression) -> u8 {
    match &expression.kind {
        ExpressionKind::Assignment { .. } => PREC_ASSIGNMENT,
        ExpressionKind::Binary { operator, .. } => binary_precedence(*operator),
        ExpressionKind::Cast { .. } => PREC_CAST,
        ExpressionKind::Unary { .. } | ExpressionKind::Move(_) => PREC_UNARY,
        ExpressionKind::FieldAccess { .. }
        | ExpressionKind::Call { .. }
        | ExpressionKind::Index { .. } => PREC_POSTFIX,
        ExpressionKind::Literal(_)
        | ExpressionKind::Identifier(_)
        | ExpressionKind::This
        | ExpressionKind::Super
        | ExpressionKind::Parenthesized(_)
        | ExpressionKind::New { .. } => PREC_PRIMARY,
    }
}

fn binary_precedence(operator: BinaryOperator) -> u8 {
    match operator {
        BinaryOperator::LogicalOr => PREC_LOGICAL_OR,
        BinaryOperator::LogicalAnd => PREC_LOGICAL_AND,
        BinaryOperator::BitOr => PREC_BIT_OR,
        BinaryOperator::BitXor => PREC_BIT_XOR,
        BinaryOperator::BitAnd => PREC_BIT_AND,
        BinaryOperator::Equal | BinaryOperator::NotEqual => PREC_EQUALITY,
        BinaryOperator::Less
        | BinaryOperator::LessOrEqual
        | BinaryOperator::Greater
        | BinaryOperator::GreaterOrEqual => PREC_RELATIONAL,
        BinaryOperator::Add | BinaryOperator::Subtract => PREC_ADDITIVE,
        BinaryOperator::Multiply | BinaryOperator::Divide | BinaryOperator::Remainder => {
            PREC_MULTIPLICATIVE
        }
    }
}

fn type_text(ty: &TypeRef) -> String {
    let mut text = match &ty.kind {
        TypeRefKind::Primitive(primitive) => primitive.keyword().to_owned(),
        TypeRefKind::Named(named) => named_text(named),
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

fn named_text(named: &NamedType) -> String {
    let mut text = qualified_name(&named.name);
    if !named.type_arguments.is_empty() {
        let arguments: Vec<_> = named.type_arguments.iter().map(type_text).collect();
        text.push('<');
        text.push_str(&arguments.join(", "));
        text.push('>');
    }
    text
}

fn qualified_name(name: &QualifiedName) -> String {
    name.segments
        .iter()
        .map(|segment| segment.name.as_str())
        .collect::<Vec<_>>()
        .join(".")
}

fn escape_char(out: &mut String, ch: char, quote: char) {
    match ch {
        '\\' => out.push_str("\\\\"),
        '\n' => out.push_str("\\n"),
        '\r' => out.push_str("\\r"),
        '\t' => out.push_str("\\t"),
        '\u{0008}' => out.push_str("\\b"),
        '\u{000C}' => out.push_str("\\f"),
        '\0' => out.push_str("\\0"),
        ch if ch == quote => {
            out.push('\\');
            out.push(ch);
        }
        ch if ch.is_control() && (ch as u32) <= 0xFFFF => {
            let _ = write!(out, "\\u{:04X}", ch as u32);
        }
        ch => out.push(ch),
    }
}
