//! Integration tests for the Tegal parser.

use tegal_ast::{
    AssignmentOperator, BinaryOperator, CompilationUnit, ExpressionKind, Literal, Member, Modifier,
    OwnershipKind, PrimitiveType, Statement, StorageClass, TypeDeclKind, TypeRefKind,
    UnaryOperator,
};
use tegal_diagnostics::Diagnostic;
use tegal_parser::parse;
use tegal_source::{FileId, SourceSpan};

fn parse_result(source: &str) -> (CompilationUnit, Vec<Diagnostic>) {
    parse(FileId::new(0), source).into_parts()
}

fn parse_ok(source: &str) -> CompilationUnit {
    let (unit, diagnostics) = parse_result(source);
    assert!(
        diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        diagnostics
            .iter()
            .map(|diagnostic| (
                diagnostic.code().as_str(),
                diagnostic.message(),
                diagnostic.primary_span(),
            ))
            .collect::<Vec<_>>()
    );
    unit
}

fn text(source: &str, span: SourceSpan) -> &str {
    &source[span.start() as usize..span.end() as usize]
}

fn only_class(unit: &CompilationUnit) -> &tegal_ast::TypeDecl {
    assert_eq!(unit.declarations.len(), 1);
    &unit.declarations[0]
}

fn method_body(
    unit: &CompilationUnit,
    type_index: usize,
    member_index: usize,
) -> &tegal_ast::Block {
    let declaration = &unit.declarations[type_index];
    let Member::Method(method) = &declaration.members[member_index] else {
        panic!("expected method member");
    };
    method.body.as_ref().expect("expected method body")
}

#[test]
fn empty_file_parses_to_an_empty_unit() {
    let unit = parse_ok("");

    assert!(unit.package.is_none());
    assert!(unit.imports.is_empty());
    assert!(unit.declarations.is_empty());
    assert_eq!(unit.span.start(), 0);
    assert_eq!(unit.span.end(), 0);
}

#[test]
fn hello_world_matches_the_documented_snippet() {
    let source = r#"package com.example;

public class Main {
    public static void main(String[] args) {
        System.out.println("Hello, Tegal!");
    }
}
"#;
    let unit = parse_ok(source);

    let package = unit.package.as_ref().expect("package declaration");
    assert_eq!(
        package
            .name
            .segments
            .iter()
            .map(|segment| segment.name.as_str())
            .collect::<Vec<_>>(),
        ["com", "example"]
    );
    assert_eq!(unit.imports.len(), 0);
    assert_eq!(unit.span.start(), 0);
    assert_eq!(unit.span.end(), source.len() as u32);

    let main = only_class(&unit);
    assert_eq!(main.kind, TypeDeclKind::Class);
    assert_eq!(main.name.name, "Main");
    assert_eq!(main.modifiers, [Modifier::Public]);
    assert!(main.annotations.is_empty());
    assert!(main.type_parameters.is_empty());
    assert!(main.extends.is_empty());
    assert!(main.implements.is_empty());
    assert_eq!(main.members.len(), 1);

    let Member::Method(method) = &main.members[0] else {
        panic!("expected main method");
    };
    assert_eq!(method.name.name, "main");
    assert_eq!(method.modifiers, [Modifier::Public, Modifier::Static]);
    assert!(matches!(
        method.return_type.kind,
        TypeRefKind::Primitive(PrimitiveType::Void)
    ));
    assert_eq!(method.parameters.len(), 1);
    let parameter = &method.parameters[0];
    assert_eq!(parameter.name.name, "args");
    assert_eq!(parameter.ty.array_dimensions, 1);
    assert!(!parameter.ty.nullable);
    let TypeRefKind::Named(named) = &parameter.ty.kind else {
        panic!("expected named String type");
    };
    assert_eq!(named.name.segments[0].name, "String");
    assert!(named.type_arguments.is_empty());

    let body = method.body.as_ref().expect("main body");
    assert_eq!(body.statements.len(), 1);
    let Statement::Expression { expression, span } = &body.statements[0] else {
        panic!("expected expression statement");
    };
    assert_eq!(
        text(source, *span),
        "System.out.println(\"Hello, Tegal!\");"
    );

    let ExpressionKind::Call { callee, arguments } = &expression.kind else {
        panic!("expected call expression");
    };
    assert_eq!(arguments.len(), 1);
    assert_eq!(
        arguments[0].kind,
        ExpressionKind::Literal(Literal::String("Hello, Tegal!".to_owned()))
    );
    let ExpressionKind::FieldAccess {
        receiver,
        name: method_name,
    } = &callee.kind
    else {
        panic!("expected field access callee");
    };
    assert_eq!(method_name.name, "println");
    let ExpressionKind::FieldAccess {
        receiver: inner,
        name,
    } = &receiver.kind
    else {
        panic!("expected inner field access");
    };
    assert_eq!(name.name, "out");
    let ExpressionKind::Identifier(system) = &inner.kind else {
        panic!("expected identifier receiver");
    };
    assert_eq!(system.name, "System");
}

#[test]
fn imports_and_multiple_type_declarations_are_parsed() {
    let source = "package app;\nimport com.example.models.User;\nimport std.io;\nclass A {}\ninterface B {}\n";
    let unit = parse_ok(source);

    assert_eq!(
        unit.package
            .as_ref()
            .unwrap()
            .name
            .segments
            .iter()
            .map(|segment| segment.name.as_str())
            .collect::<Vec<_>>(),
        ["app"]
    );
    assert_eq!(unit.imports.len(), 2);
    assert_eq!(
        unit.imports[0]
            .name
            .segments
            .iter()
            .map(|segment| segment.name.as_str())
            .collect::<Vec<_>>(),
        ["com", "example", "models", "User"]
    );
    assert_eq!(
        text(source, unit.imports[0].span),
        "import com.example.models.User;"
    );
    assert_eq!(
        unit.imports[1]
            .name
            .segments
            .iter()
            .map(|segment| segment.name.as_str())
            .collect::<Vec<_>>(),
        ["std", "io"]
    );

    assert_eq!(unit.declarations.len(), 2);
    assert_eq!(unit.declarations[0].kind, TypeDeclKind::Class);
    assert_eq!(unit.declarations[0].name.name, "A");
    assert_eq!(unit.declarations[1].kind, TypeDeclKind::Interface);
    assert_eq!(unit.declarations[1].name.name, "B");
}

#[test]
fn classes_fields_constructors_and_methods_are_parsed() {
    let source = r#"public class User {
    private String name;

    public User(String name) {
        this.name = name;
    }

    public String name() {
        return name;
    }
}
"#;
    let unit = parse_ok(source);
    let class = only_class(&unit);
    assert_eq!(class.members.len(), 3);

    let Member::Field(field) = &class.members[0] else {
        panic!("expected field");
    };
    assert_eq!(field.name.name, "name");
    assert_eq!(field.modifiers, [Modifier::Private]);
    assert!(field.initializer.is_none());
    let TypeRefKind::Named(field_type) = &field.ty.kind else {
        panic!("expected named field type");
    };
    assert_eq!(field_type.name.segments[0].name, "String");
    assert_eq!(text(source, field.span), "private String name;");

    let Member::Constructor(constructor) = &class.members[1] else {
        panic!("expected constructor");
    };
    assert_eq!(constructor.name.name, "User");
    assert_eq!(constructor.modifiers, [Modifier::Public]);
    assert_eq!(constructor.parameters.len(), 1);
    let constructor_body = constructor.body.as_ref().expect("constructor body");
    assert_eq!(constructor_body.statements.len(), 1);
    let Statement::Expression { expression, span } = &constructor_body.statements[0] else {
        panic!("expected assignment statement");
    };
    assert_eq!(text(source, *span), "this.name = name;");
    let ExpressionKind::Assignment {
        target,
        operator,
        value,
    } = &expression.kind
    else {
        panic!("expected assignment");
    };
    assert_eq!(*operator, AssignmentOperator::Assign);
    let ExpressionKind::FieldAccess { receiver, name } = &target.kind else {
        panic!("expected field access target");
    };
    assert_eq!(receiver.kind, ExpressionKind::This);
    assert_eq!(name.name, "name");
    let ExpressionKind::Identifier(assigned) = &value.kind else {
        panic!("expected identifier value");
    };
    assert_eq!(assigned.name, "name");

    let Member::Method(method) = &class.members[2] else {
        panic!("expected method");
    };
    assert_eq!(method.name.name, "name");
    let TypeRefKind::Named(return_type) = &method.return_type.kind else {
        panic!("expected named return type");
    };
    assert_eq!(return_type.name.segments[0].name, "String");
    assert!(method.parameters.is_empty());
    let method_body = method.body.as_ref().expect("method body");
    let Statement::Return { value, .. } = &method_body.statements[0] else {
        panic!("expected return statement");
    };
    let ExpressionKind::Identifier(returned) = &value.as_ref().unwrap().kind else {
        panic!("expected returned identifier");
    };
    assert_eq!(returned.name, "name");
}

#[test]
fn interfaces_annotations_and_override_are_parsed() {
    let source = r#"interface Printable {
    void print();
}

class Document implements Printable {
    @Override
    public void print() {
        System.out.println("Document");
    }
}
"#;
    let unit = parse_ok(source);
    assert_eq!(unit.declarations.len(), 2);

    let interface = &unit.declarations[0];
    assert_eq!(interface.kind, TypeDeclKind::Interface);
    assert_eq!(interface.name.name, "Printable");
    let Member::Method(interface_method) = &interface.members[0] else {
        panic!("expected interface method");
    };
    assert_eq!(interface_method.name.name, "print");
    assert!(interface_method.body.is_none());
    assert!(matches!(
        interface_method.return_type.kind,
        TypeRefKind::Primitive(PrimitiveType::Void)
    ));
    assert_eq!(text(source, interface_method.span), "void print();");

    let document = &unit.declarations[1];
    assert_eq!(document.kind, TypeDeclKind::Class);
    assert_eq!(document.implements.len(), 1);
    let TypeRefKind::Named(implemented) = &document.implements[0].kind else {
        panic!("expected named implemented interface");
    };
    assert_eq!(implemented.name.segments[0].name, "Printable");

    let Member::Method(method) = &document.members[0] else {
        panic!("expected method");
    };
    assert_eq!(method.annotations.len(), 1);
    assert_eq!(method.annotations[0].name.segments[0].name, "Override");
    assert_eq!(method.modifiers, [Modifier::Public]);
    assert!(text(source, method.span).starts_with("@Override"));
    assert!(method.body.is_some());
}

#[test]
fn generics_are_parsed_on_declarations_and_types() {
    let source = r#"class Box<T> {
    private T value;
    public Box(T value) { this.value = value; }
    public T get() { return value; }
}

class Holder {
    Box<String> box;
    Map<String, List<int>> nested;
}
"#;
    let unit = parse_ok(source);
    assert_eq!(unit.declarations.len(), 2);

    let box_decl = &unit.declarations[0];
    assert_eq!(box_decl.type_parameters.len(), 1);
    assert_eq!(box_decl.type_parameters[0].name.name, "T");
    assert_eq!(box_decl.members.len(), 3);

    let Member::Field(value) = &box_decl.members[0] else {
        panic!("expected field");
    };
    let TypeRefKind::Named(value_type) = &value.ty.kind else {
        panic!("expected named field type");
    };
    assert_eq!(value_type.name.segments[0].name, "T");
    assert!(value_type.type_arguments.is_empty());

    let Member::Constructor(constructor) = &box_decl.members[1] else {
        panic!("expected constructor");
    };
    assert_eq!(constructor.parameters.len(), 1);
    assert!(matches!(
        &constructor.parameters[0].ty.kind,
        TypeRefKind::Named(named) if named.name.segments[0].name == "T"
    ));

    let Member::Method(get) = &box_decl.members[2] else {
        panic!("expected method");
    };
    assert!(matches!(
        &get.return_type.kind,
        TypeRefKind::Named(named) if named.name.segments[0].name == "T"
    ));

    let holder = &unit.declarations[1];
    let Member::Field(box_field) = &holder.members[0] else {
        panic!("expected field");
    };
    let TypeRefKind::Named(box_type) = &box_field.ty.kind else {
        panic!("expected named field type");
    };
    assert_eq!(box_type.name.segments[0].name, "Box");
    assert_eq!(box_type.type_arguments.len(), 1);
    assert!(matches!(
        &box_type.type_arguments[0].kind,
        TypeRefKind::Named(named) if named.name.segments[0].name == "String"
    ));

    let Member::Field(nested_field) = &holder.members[1] else {
        panic!("expected field");
    };
    let TypeRefKind::Named(map_type) = &nested_field.ty.kind else {
        panic!("expected named field type");
    };
    assert_eq!(map_type.name.segments[0].name, "Map");
    assert_eq!(map_type.type_arguments.len(), 2);
    assert!(matches!(
        &map_type.type_arguments[0].kind,
        TypeRefKind::Named(named) if named.name.segments[0].name == "String"
    ));
    let TypeRefKind::Named(list_type) = &map_type.type_arguments[1].kind else {
        panic!("expected List type argument");
    };
    assert_eq!(list_type.name.segments[0].name, "List");
    assert_eq!(list_type.type_arguments.len(), 1);
    assert_eq!(
        list_type.type_arguments[0].kind,
        TypeRefKind::Primitive(PrimitiveType::Int)
    );
}

#[test]
fn nullable_and_array_types_are_parsed() {
    let source = r#"class Demo {
    User? maybe;
    String[] names;
    int[][] grid;
    final User?[] optionalUsers = null;
}
"#;
    let unit = parse_ok(source);
    let class = only_class(&unit);

    let Member::Field(maybe) = &class.members[0] else {
        panic!("expected field");
    };
    assert!(maybe.ty.nullable);
    assert_eq!(maybe.ty.array_dimensions, 0);

    let Member::Field(names) = &class.members[1] else {
        panic!("expected field");
    };
    assert!(!names.ty.nullable);
    assert_eq!(names.ty.array_dimensions, 1);

    let Member::Field(grid) = &class.members[2] else {
        panic!("expected field");
    };
    assert_eq!(grid.ty.array_dimensions, 2);
    assert!(matches!(
        grid.ty.kind,
        TypeRefKind::Primitive(PrimitiveType::Int)
    ));

    let Member::Field(optional_users) = &class.members[3] else {
        panic!("expected field");
    };
    assert!(optional_users.ty.nullable);
    assert_eq!(optional_users.ty.array_dimensions, 1);
    assert!(optional_users.initializer.is_some());
}

#[test]
fn statements_and_control_flow_parse() {
    let source = r#"class Statements {
    void run() {
        int x = 1;
        var y = 2 + 3 * 4;
        final int limit = 100;
        if (x < y) {
            y += 1;
        } else {
            y -= 1;
        }
        while (x != 0) {
            x = x - 1;
            if (x == 2) {
                break;
            }
            continue;
        }
        return;
    }
}
"#;
    let unit = parse_ok(source);
    let body = method_body(&unit, 0, 0);
    assert_eq!(body.statements.len(), 6);

    let Statement::LocalVar(x) = &body.statements[0] else {
        panic!("expected x declaration");
    };
    assert!(!x.is_final);
    assert_eq!(x.name.name, "x");
    assert!(matches!(
        x.ty.as_ref().unwrap().kind,
        TypeRefKind::Primitive(PrimitiveType::Int)
    ));
    assert_eq!(
        x.initializer.as_ref().unwrap().kind,
        ExpressionKind::Literal(Literal::Integer("1".to_owned()))
    );

    let Statement::LocalVar(y) = &body.statements[1] else {
        panic!("expected y declaration");
    };
    assert!(y.ty.is_none());
    let ExpressionKind::Binary {
        left,
        operator,
        right,
    } = &y.initializer.as_ref().unwrap().kind
    else {
        panic!("expected additive binary expression");
    };
    assert_eq!(*operator, BinaryOperator::Add);
    assert_eq!(
        left.kind,
        ExpressionKind::Literal(Literal::Integer("2".to_owned()))
    );
    let ExpressionKind::Binary {
        operator: multiply_operator,
        left: multiply_left,
        right: multiply_right,
    } = &right.kind
    else {
        panic!("expected multiplicative binary expression");
    };
    assert_eq!(*multiply_operator, BinaryOperator::Multiply);
    assert_eq!(
        multiply_left.kind,
        ExpressionKind::Literal(Literal::Integer("3".to_owned()))
    );
    assert_eq!(
        multiply_right.kind,
        ExpressionKind::Literal(Literal::Integer("4".to_owned()))
    );

    let Statement::LocalVar(limit) = &body.statements[2] else {
        panic!("expected limit declaration");
    };
    assert!(limit.is_final);
    assert_eq!(
        limit.initializer.as_ref().unwrap().kind,
        ExpressionKind::Literal(Literal::Integer("100".to_owned()))
    );

    let Statement::If {
        condition,
        then_branch,
        else_branch,
        ..
    } = &body.statements[3]
    else {
        panic!("expected if statement");
    };
    let ExpressionKind::Binary {
        left,
        operator,
        right,
    } = &condition.kind
    else {
        panic!("expected less-than condition");
    };
    assert_eq!(*operator, BinaryOperator::Less);
    assert!(matches!(
        &left.kind,
        ExpressionKind::Identifier(ident) if ident.name == "x"
    ));
    assert!(matches!(
        &right.kind,
        ExpressionKind::Identifier(ident) if ident.name == "y"
    ));
    let Statement::Block(then_block) = then_branch.as_ref() else {
        panic!("expected block then branch");
    };
    let Statement::Expression { expression, .. } = &then_block.statements[0] else {
        panic!("expected += expression statement");
    };
    assert!(matches!(
        expression.kind,
        ExpressionKind::Assignment {
            operator: AssignmentOperator::AddAssign,
            ..
        }
    ));
    let Statement::Block(else_block) = else_branch.as_ref().unwrap().as_ref() else {
        panic!("expected block else branch");
    };
    let Statement::Expression { expression, .. } = &else_block.statements[0] else {
        panic!("expected -= expression statement");
    };
    assert!(matches!(
        expression.kind,
        ExpressionKind::Assignment {
            operator: AssignmentOperator::SubtractAssign,
            ..
        }
    ));

    let Statement::While {
        condition,
        body: loop_body,
        ..
    } = &body.statements[4]
    else {
        panic!("expected while statement");
    };
    assert!(matches!(
        condition.kind,
        ExpressionKind::Binary {
            operator: BinaryOperator::NotEqual,
            ..
        }
    ));
    let Statement::Block(loop_block) = loop_body.as_ref() else {
        panic!("expected block loop body");
    };
    assert_eq!(loop_block.statements.len(), 3);
    let Statement::Expression {
        expression: decrement,
        span: decrement_span,
    } = &loop_block.statements[0]
    else {
        panic!("expected assignment statement");
    };
    assert_eq!(text(source, *decrement_span), "x = x - 1;");
    assert!(matches!(
        decrement.kind,
        ExpressionKind::Assignment {
            operator: AssignmentOperator::Assign,
            ..
        }
    ));
    let Statement::If {
        then_branch: inner_then,
        ..
    } = &loop_block.statements[1]
    else {
        panic!("expected inner if");
    };
    let Statement::Block(inner_block) = inner_then.as_ref() else {
        panic!("expected block");
    };
    assert!(matches!(inner_block.statements[0], Statement::Break { .. }));
    assert!(matches!(
        loop_block.statements[2],
        Statement::Continue { .. }
    ));

    let Statement::Return { value, .. } = &body.statements[5] else {
        panic!("expected return statement");
    };
    assert!(value.is_none());
}

#[test]
fn literal_and_assignment_expressions_parse() {
    let source = r#"class Exprs {
    void run() {
        boolean ok = true;
        char c = '\n';
        String s = "hi\n";
        User? u = null;
        int a = 1_000;
        double d = 1.5e2;
        a = b;
        a += 1;
        b = move c;
        x = -a + !flag;
        p = (a + b) * c;
    }
}
"#;
    let unit = parse_ok(source);
    let body = method_body(&unit, 0, 0);
    assert_eq!(body.statements.len(), 11);

    let Statement::LocalVar(ok) = &body.statements[0] else {
        panic!("expected boolean declaration");
    };
    assert_eq!(
        ok.initializer.as_ref().unwrap().kind,
        ExpressionKind::Literal(Literal::Boolean(true))
    );

    let Statement::LocalVar(c) = &body.statements[1] else {
        panic!("expected char declaration");
    };
    assert_eq!(
        c.initializer.as_ref().unwrap().kind,
        ExpressionKind::Literal(Literal::Char('\n'))
    );

    let Statement::LocalVar(s) = &body.statements[2] else {
        panic!("expected string declaration");
    };
    assert_eq!(
        s.initializer.as_ref().unwrap().kind,
        ExpressionKind::Literal(Literal::String("hi\n".to_owned()))
    );

    let Statement::LocalVar(u) = &body.statements[3] else {
        panic!("expected nullable declaration");
    };
    assert!(u.ty.as_ref().unwrap().nullable);
    assert_eq!(
        u.initializer.as_ref().unwrap().kind,
        ExpressionKind::Literal(Literal::Null)
    );

    let Statement::LocalVar(a) = &body.statements[4] else {
        panic!("expected integer declaration");
    };
    assert_eq!(
        a.initializer.as_ref().unwrap().kind,
        ExpressionKind::Literal(Literal::Integer("1000".to_owned()))
    );

    let Statement::LocalVar(d) = &body.statements[5] else {
        panic!("expected float declaration");
    };
    assert_eq!(
        d.initializer.as_ref().unwrap().kind,
        ExpressionKind::Literal(Literal::Float("1.5e2".to_owned()))
    );

    let Statement::Expression { expression, .. } = &body.statements[6] else {
        panic!("expected assignment");
    };
    assert!(matches!(
        expression.kind,
        ExpressionKind::Assignment {
            operator: AssignmentOperator::Assign,
            ..
        }
    ));

    let Statement::Expression { expression, .. } = &body.statements[7] else {
        panic!("expected += statement");
    };
    assert!(matches!(
        expression.kind,
        ExpressionKind::Assignment {
            operator: AssignmentOperator::AddAssign,
            ..
        }
    ));

    let Statement::Expression { expression, .. } = &body.statements[8] else {
        panic!("expected move assignment");
    };
    let ExpressionKind::Assignment { value, .. } = &expression.kind else {
        panic!("expected assignment");
    };
    assert!(matches!(value.kind, ExpressionKind::Move(_)));

    let Statement::Expression { expression, .. } = &body.statements[9] else {
        panic!("expected unary expression statement");
    };
    let ExpressionKind::Assignment { value, .. } = &expression.kind else {
        panic!("expected assignment");
    };
    let ExpressionKind::Binary {
        left,
        operator,
        right,
    } = &value.kind
    else {
        panic!("expected additive expression");
    };
    assert_eq!(*operator, BinaryOperator::Add);
    assert!(matches!(
        left.kind,
        ExpressionKind::Unary {
            operator: UnaryOperator::Negate,
            ..
        }
    ));
    assert!(matches!(
        right.kind,
        ExpressionKind::Unary {
            operator: UnaryOperator::Not,
            ..
        }
    ));

    let Statement::Expression { expression, .. } = &body.statements[10] else {
        panic!("expected parenthesized expression statement");
    };
    let ExpressionKind::Assignment { value, .. } = &expression.kind else {
        panic!("expected assignment");
    };
    let ExpressionKind::Binary { operator, left, .. } = &value.kind else {
        panic!("expected multiplication expression");
    };
    assert_eq!(*operator, BinaryOperator::Multiply);
    assert!(matches!(left.kind, ExpressionKind::Parenthesized(_)));
}

#[test]
fn operator_precedence_matches_java_style_rules() {
    let source = r#"class P {
    boolean f() {
        return a || b && c == d + e * f;
    }
}
"#;
    let unit = parse_ok(source);
    let body = method_body(&unit, 0, 0);
    let Statement::Return { value, .. } = &body.statements[0] else {
        panic!("expected return");
    };
    let ExpressionKind::Binary {
        left: or_left,
        operator: or_operator,
        right: or_right,
    } = &value.as_ref().unwrap().kind
    else {
        panic!("expected logical or");
    };
    assert_eq!(*or_operator, BinaryOperator::LogicalOr);
    let ExpressionKind::Identifier(a) = &or_left.kind else {
        panic!("expected identifier a");
    };
    assert_eq!(a.name, "a");

    let ExpressionKind::Binary {
        left: and_left,
        operator: and_operator,
        right: and_right,
    } = &or_right.kind
    else {
        panic!("expected logical and");
    };
    assert_eq!(*and_operator, BinaryOperator::LogicalAnd);
    let ExpressionKind::Identifier(b) = &and_left.kind else {
        panic!("expected identifier b");
    };
    assert_eq!(b.name, "b");

    let ExpressionKind::Binary {
        left: equal_left,
        operator: equal_operator,
        right: equal_right,
    } = &and_right.kind
    else {
        panic!("expected equality");
    };
    assert_eq!(*equal_operator, BinaryOperator::Equal);
    let ExpressionKind::Identifier(c) = &equal_left.kind else {
        panic!("expected identifier c");
    };
    assert_eq!(c.name, "c");

    let ExpressionKind::Binary {
        left: add_left,
        operator: add_operator,
        right: add_right,
    } = &equal_right.kind
    else {
        panic!("expected addition");
    };
    assert_eq!(*add_operator, BinaryOperator::Add);
    let ExpressionKind::Identifier(d) = &add_left.kind else {
        panic!("expected identifier d");
    };
    assert_eq!(d.name, "d");

    let ExpressionKind::Binary {
        left: multiply_left,
        operator: multiply_operator,
        right: multiply_right,
    } = &add_right.kind
    else {
        panic!("expected multiplication");
    };
    assert_eq!(*multiply_operator, BinaryOperator::Multiply);
    let ExpressionKind::Identifier(e) = &multiply_left.kind else {
        panic!("expected identifier e");
    };
    assert_eq!(e.name, "e");
    let ExpressionKind::Identifier(f) = &multiply_right.kind else {
        panic!("expected identifier f");
    };
    assert_eq!(f.name, "f");
}

#[test]
fn missing_semicolon_recovers_and_keeps_both_variables() {
    let source = "class A { void f() { int x = 1 int y = 2; } }";
    let (unit, diagnostics) = parse_result(source);

    assert_eq!(diagnostics.len(), 1);
    assert_eq!(diagnostics[0].code().as_str(), "TGL-E1000");
    assert!(diagnostics[0].message().contains("expected ';'"));
    assert_eq!(text(source, diagnostics[0].primary_span().unwrap()), "int");

    let body = method_body(&unit, 0, 0);
    assert_eq!(body.statements.len(), 2);
    let Statement::LocalVar(x) = &body.statements[0] else {
        panic!("expected x declaration");
    };
    let Statement::LocalVar(y) = &body.statements[1] else {
        panic!("expected y declaration");
    };
    assert_eq!(x.name.name, "x");
    assert_eq!(y.name.name, "y");
}

#[test]
fn unexpected_top_level_tokens_are_skipped() {
    let source = "class A {}\n???\nclass B {}\n";
    let (unit, diagnostics) = parse_result(source);

    assert_eq!(diagnostics.len(), 1);
    assert_eq!(diagnostics[0].code().as_str(), "TGL-E1000");
    assert!(
        diagnostics[0]
            .message()
            .contains("expected type declaration")
    );
    assert_eq!(text(source, diagnostics[0].primary_span().unwrap()), "?");

    assert_eq!(unit.declarations.len(), 2);
    assert_eq!(unit.declarations[0].name.name, "A");
    assert_eq!(unit.declarations[1].name.name, "B");
}

#[test]
fn missing_type_name_reports_and_recovers() {
    let source = "public class { } class B {}";
    let (unit, diagnostics) = parse_result(source);

    assert_eq!(diagnostics.len(), 1);
    assert_eq!(diagnostics[0].code().as_str(), "TGL-E1000");
    assert!(diagnostics[0].message().contains("expected type name"));
    assert_eq!(text(source, diagnostics[0].primary_span().unwrap()), "{");
    assert_eq!(unit.declarations.len(), 1);
    assert_eq!(unit.declarations[0].name.name, "B");
}

#[test]
fn malformed_member_recovers_to_next_member() {
    let source = "class A { int ; void ok() {} }";
    let (unit, diagnostics) = parse_result(source);

    assert_eq!(diagnostics.len(), 1);
    assert_eq!(diagnostics[0].code().as_str(), "TGL-E1000");
    assert!(diagnostics[0].message().contains("expected member name"));
    assert_eq!(text(source, diagnostics[0].primary_span().unwrap()), ";");

    let class = only_class(&unit);
    assert_eq!(class.members.len(), 1);
    let Member::Method(method) = &class.members[0] else {
        panic!("expected recovered method");
    };
    assert_eq!(method.name.name, "ok");
}

#[test]
fn missing_closing_braces_are_reported() {
    let source = "class A { void f() {";
    let (unit, diagnostics) = parse_result(source);

    assert_eq!(diagnostics.len(), 2);
    for diagnostic in &diagnostics {
        assert_eq!(diagnostic.code().as_str(), "TGL-E1000");
        assert!(diagnostic.message().contains("expected '}'"));
    }
    assert_eq!(unit.declarations.len(), 1);
    assert_eq!(unit.declarations[0].name.name, "A");
}

#[test]
fn lexical_and_parser_diagnostics_are_combined_in_order() {
    let source = "class A { int β = 1; }";
    let (unit, diagnostics) = parse_result(source);

    assert_eq!(
        diagnostics
            .iter()
            .map(|diagnostic| diagnostic.code().as_str())
            .collect::<Vec<_>>(),
        ["TGL-E0001", "TGL-E1000"]
    );
    assert_eq!(diagnostics[0].message(), "unexpected character 'β'");
    assert_eq!(unit.declarations.len(), 1);
    assert!(unit.declarations[0].members.is_empty());
}

#[test]
fn duplicate_modifiers_are_reported_but_declaration_is_kept() {
    let source = "public public class A {}";
    let (unit, diagnostics) = parse_result(source);

    assert_eq!(diagnostics.len(), 1);
    assert_eq!(diagnostics[0].code().as_str(), "TGL-E1000");
    assert_eq!(diagnostics[0].message(), "duplicate modifier 'public'");
    assert_eq!(
        text(source, diagnostics[0].primary_span().unwrap()),
        "public"
    );
    let declaration = only_class(&unit);
    assert_eq!(declaration.modifiers, [Modifier::Public]);
}

#[test]
fn comments_do_not_change_the_parsed_tree() {
    let source = r#"// file header
package demo; /* package */

class A {
    // field
    int value; /* trailing */

    /** doc */
    void f() {
        // body
        value = 1;
    }
}
"#;
    let unit = parse_ok(source);
    let class = only_class(&unit);
    assert_eq!(class.members.len(), 2);
    assert_eq!(
        class.members[0].span().start(),
        source.find("int value").unwrap() as u32
    );
    let method_text = text(source, class.members[1].span());
    assert!(method_text.starts_with("void f()"));
    assert!(method_text.contains("value = 1;"));
    assert_eq!(
        method_text.trim_end(),
        "void f() {\n        // body\n        value = 1;\n    }"
    );
}

#[test]
fn struct_and_enum_declarations_are_parsed() {
    let source = r#"public struct Point {
    int x;
    int y;
}

enum Color {
    RED,
    GREEN,
    BLUE
}
"#;
    let unit = parse_ok(source);
    assert_eq!(unit.declarations.len(), 2);

    let point = &unit.declarations[0];
    assert_eq!(point.kind, TypeDeclKind::Struct);
    assert_eq!(point.name.name, "Point");
    assert_eq!(point.modifiers, [Modifier::Public]);
    assert_eq!(point.members.len(), 2);
    let Member::Field(x) = &point.members[0] else {
        panic!("expected struct field");
    };
    assert_eq!(x.name.name, "x");
    assert_eq!(text(source, x.span), "int x;");
    assert!(point.variants.is_empty());

    let color = &unit.declarations[1];
    assert_eq!(color.kind, TypeDeclKind::Enum);
    assert_eq!(color.name.name, "Color");
    assert!(color.members.is_empty());
    assert_eq!(
        color
            .variants
            .iter()
            .map(|variant| variant.name.name.as_str())
            .collect::<Vec<_>>(),
        ["RED", "GREEN", "BLUE"]
    );
    assert_eq!(text(source, color.variants[2].span), "BLUE");
}

#[test]
fn enum_constants_may_end_with_a_comma_or_semicolon() {
    let source = "enum Flag { ON, OFF, }\nenum Mode { FAST; }\n";
    let unit = parse_ok(source);
    assert_eq!(unit.declarations.len(), 2);
    assert_eq!(unit.declarations[0].variants.len(), 2);
    assert_eq!(unit.declarations[1].variants.len(), 1);
    assert_eq!(unit.declarations[1].variants[0].name.name, "FAST");
}

#[test]
fn struct_methods_are_rejected_as_syntax_errors() {
    let source = "struct Point {\n    int x;\n    void reset() {}\n}\n";
    let (unit, diagnostics) = parse_result(source);
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(diagnostics[0].code().as_str(), "TGL-E1000");
    assert_eq!(
        diagnostics[0].message(),
        "struct members must be field declarations"
    );
    assert_eq!(unit.declarations.len(), 1);
    assert_eq!(unit.declarations[0].members.len(), 1);
}

#[test]
fn borrow_declarations_parse() {
    let source = r#"class A {
    void f(Box b) {
        borrow Box view = b;
        borrow mut Box edit = b;
        borrow var inferred = b;
        borrow mut var mutable = b;
    }
}
"#;
    let unit = parse_ok(source);
    let body = method_body(&unit, 0, 0);
    assert_eq!(body.statements.len(), 4);

    let Statement::Borrow(borrow) = &body.statements[0] else {
        panic!("expected borrow declaration");
    };
    assert!(!borrow.is_mutable);
    assert!(borrow.ty.is_some());
    assert_eq!(borrow.name.name, "view");
    assert!(matches!(
        borrow.initializer.kind,
        ExpressionKind::Identifier(_)
    ));

    let Statement::Borrow(borrow) = &body.statements[1] else {
        panic!("expected borrow declaration");
    };
    assert!(borrow.is_mutable);
    assert!(borrow.ty.is_some());
    assert_eq!(borrow.name.name, "edit");

    let Statement::Borrow(borrow) = &body.statements[2] else {
        panic!("expected borrow declaration");
    };
    assert!(!borrow.is_mutable);
    assert!(borrow.ty.is_none());
    assert_eq!(borrow.name.name, "inferred");

    let Statement::Borrow(borrow) = &body.statements[3] else {
        panic!("expected borrow declaration");
    };
    assert!(borrow.is_mutable);
    assert!(borrow.ty.is_none());
    assert_eq!(borrow.name.name, "mutable");
}

#[test]
fn malformed_borrow_declaration_reports_and_recovers() {
    let source = r#"class A {
    void f(Box b) {
        borrow Box view = b;
        borrow Box ;
        borrow Box other = b;
    }
}
"#;
    let (unit, diagnostics) = parse_result(source);
    assert!(
        diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code().as_str() == "TGL-E1000")
    );
    let body = method_body(&unit, 0, 0);
    assert!(body.statements.len() >= 2);
}

#[test]
fn unsafe_blocks_and_annotations_parse() {
    let source = r#"class A {
    @Unsafe
    int raw() {
        unsafe {
            int value = 1;
            return value;
        }
    }
}
"#;
    let unit = parse_ok(source);
    let Member::Method(method) = &unit.declarations[0].members[0] else {
        panic!("expected method");
    };
    assert_eq!(method.annotations.len(), 1);
    assert_eq!(method.annotations[0].name.segments[0].name, "Unsafe");
    let body = method.body.as_ref().unwrap();
    assert_eq!(body.statements.len(), 1);
    let Statement::Unsafe { block, .. } = &body.statements[0] else {
        panic!("expected unsafe block");
    };
    assert_eq!(block.statements.len(), 2);
    assert!(matches!(block.statements[0], Statement::LocalVar(_)));
    assert!(matches!(block.statements[1], Statement::Return { .. }));
}

#[test]
fn malformed_unsafe_statement_reports_and_recovers() {
    let source = r#"class A {
    void f() {
        unsafe;
        int x = 1;
    }
}
"#;
    let (unit, diagnostics) = parse_result(source);
    assert!(
        diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code().as_str() == "TGL-E1000")
    );
    let body = method_body(&unit, 0, 0);
    assert!(body.statements.iter().any(|statement| matches!(
        statement,
        Statement::LocalVar(local) if local.name.name == "x"
    )));
}

#[test]
fn uninitialized_local_declarations_parse() {
    let source = r#"class A {
    void f() {
        int value;
        value = 1;
    }
}
"#;
    let unit = parse_ok(source);
    let body = method_body(&unit, 0, 0);
    assert_eq!(body.statements.len(), 2);
    let Statement::LocalVar(local) = &body.statements[0] else {
        panic!("expected local declaration");
    };
    assert!(local.ty.is_some());
    assert!(local.initializer.is_none());
    assert!(!local.is_final);
}

#[test]
fn duplicate_enum_constants_are_reported() {
    let source = "enum Color { RED, RED }\n";
    let (unit, diagnostics) = parse_result(source);
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(diagnostics[0].code().as_str(), "TGL-E1000");
    assert_eq!(diagnostics[0].message(), "duplicate enum constant 'RED'");
    assert_eq!(unit.declarations.len(), 1);
    assert_eq!(unit.declarations[0].variants.len(), 1);
}

#[test]
fn explicit_storage_modifiers_parse() {
    let source = r#"class A {
    void f() {
        stack Box a = new Box();
        heap final Box b = new Box();
        inline var c = new Box();
    }
}
"#;
    let unit = parse_ok(source);
    let body = method_body(&unit, 0, 0);
    assert_eq!(body.statements.len(), 3);
    let Statement::LocalVar(first) = &body.statements[0] else {
        panic!("expected local declaration");
    };
    assert_eq!(first.storage, Some(StorageClass::Stack));
    assert!(first.ty.is_some());
    assert!(!first.is_final);
    let Statement::LocalVar(second) = &body.statements[1] else {
        panic!("expected local declaration");
    };
    assert_eq!(second.storage, Some(StorageClass::Heap));
    assert!(second.ty.is_some());
    assert!(second.is_final);
    let Statement::LocalVar(third) = &body.statements[2] else {
        panic!("expected local declaration");
    };
    assert_eq!(third.storage, Some(StorageClass::Inline));
    assert!(third.ty.is_none());
    assert!(!third.is_final);
}

#[test]
fn shared_and_weak_declarations_parse() {
    let source = r#"class A {
    void f(Box b) {
        shared Box first = new Box();
        shared var second = first;
        weak Box observer = first;
    }
}
"#;
    let unit = parse_ok(source);
    let body = method_body(&unit, 0, 0);
    assert_eq!(body.statements.len(), 3);
    let Statement::LocalVar(first) = &body.statements[0] else {
        panic!("expected local declaration");
    };
    assert_eq!(first.ownership, Some(OwnershipKind::Shared));
    assert!(first.ty.is_some());
    let Statement::LocalVar(second) = &body.statements[1] else {
        panic!("expected local declaration");
    };
    assert_eq!(second.ownership, Some(OwnershipKind::Shared));
    assert!(second.ty.is_none());
    let Statement::LocalVar(observer) = &body.statements[2] else {
        panic!("expected local declaration");
    };
    assert_eq!(observer.ownership, Some(OwnershipKind::Weak));
    assert!(observer.ty.is_some());
}

#[test]
fn pointer_types_and_operations_parse() {
    let source = r#"class Native {
    @Extern("tegal_add")
    static int add(int left, int right);

    static int bump(int value) {
        ptr<int> writable = &mut value;
        ptr<const int> readonly = &value;
        *writable = *readonly + 1;
        return *writable;
    }
}
"#;
    let unit = parse_ok(source);
    let declaration = only_class(&unit);
    let Member::Method(add) = &declaration.members[0] else {
        panic!("expected extern method");
    };
    assert_eq!(add.annotations.len(), 1);
    assert_eq!(add.annotations[0].name.segments[0].name, "Extern");
    assert_eq!(add.annotations[0].value.as_deref(), Some("tegal_add"));
    assert!(add.modifiers.contains(&Modifier::Static));
    assert!(add.body.is_none());

    let body = method_body(&unit, 0, 1);
    assert_eq!(body.statements.len(), 4);
    let Statement::LocalVar(writable) = &body.statements[0] else {
        panic!("expected local declaration");
    };
    let writable_type = writable.ty.as_ref().expect("pointer type");
    let TypeRefKind::Pointer {
        is_const: false,
        target,
    } = &writable_type.kind
    else {
        panic!("expected ptr<int>");
    };
    assert!(matches!(
        target.kind,
        TypeRefKind::Primitive(PrimitiveType::Int)
    ));
    assert!(matches!(
        writable.initializer.as_ref().expect("initializer").kind,
        ExpressionKind::Unary {
            operator: UnaryOperator::AddressOfMut,
            ..
        }
    ));

    let Statement::LocalVar(readonly) = &body.statements[1] else {
        panic!("expected local declaration");
    };
    let readonly_type = readonly.ty.as_ref().expect("pointer type");
    let TypeRefKind::Pointer {
        is_const: true,
        target,
    } = &readonly_type.kind
    else {
        panic!("expected ptr<const int>");
    };
    assert!(matches!(
        target.kind,
        TypeRefKind::Primitive(PrimitiveType::Int)
    ));
    assert!(matches!(
        readonly.initializer.as_ref().expect("initializer").kind,
        ExpressionKind::Unary {
            operator: UnaryOperator::AddressOf,
            ..
        }
    ));

    let Statement::Expression { expression, .. } = &body.statements[2] else {
        panic!("expected assignment statement");
    };
    let ExpressionKind::Assignment { target, value, .. } = &expression.kind else {
        panic!("expected assignment");
    };
    assert!(matches!(
        target.kind,
        ExpressionKind::Unary {
            operator: UnaryOperator::Dereference,
            ..
        }
    ));
    let ExpressionKind::Binary { left, .. } = &value.kind else {
        panic!("expected additive expression");
    };
    assert!(matches!(
        left.kind,
        ExpressionKind::Unary {
            operator: UnaryOperator::Dereference,
            ..
        }
    ));

    let Statement::Return {
        value: Some(returned),
        ..
    } = &body.statements[3]
    else {
        panic!("expected return");
    };
    assert!(matches!(
        returned.kind,
        ExpressionKind::Unary {
            operator: UnaryOperator::Dereference,
            ..
        }
    ));
}

#[test]
fn malformed_pointer_type_reports_an_error() {
    let source = r#"class A {
    int f() {
        ptr<int value = 1;
        return 0;
    }
}
"#;
    let (unit, diagnostics) = parse_result(source);
    assert!(
        diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code().as_str() == "TGL-E1000"),
        "expected a syntax diagnostic: {diagnostics:?}"
    );
    assert_eq!(unit.declarations.len(), 1);
}

#[test]
fn cast_expressions_bind_tighter_than_multiplicative_operators() {
    let source = r#"class P {
    long f(int a, int b) {
        return -a as long + b as u8 as long * 2;
    }
}
"#;
    let unit = parse_ok(source);
    let body = method_body(&unit, 0, 0);
    let Statement::Return {
        value: Some(returned),
        ..
    } = &body.statements[0]
    else {
        panic!("expected return");
    };
    let ExpressionKind::Binary {
        left: add_left,
        operator: add_operator,
        right: add_right,
    } = &returned.kind
    else {
        panic!("expected additive expression");
    };
    assert_eq!(*add_operator, BinaryOperator::Add);

    let ExpressionKind::Cast {
        expression: negated,
        ty: long_type,
    } = &add_left.kind
    else {
        panic!("expected cast of unary negation");
    };
    assert!(matches!(
        long_type.kind,
        TypeRefKind::Primitive(PrimitiveType::Long)
    ));
    let ExpressionKind::Unary {
        operator: UnaryOperator::Negate,
        operand,
    } = &negated.kind
    else {
        panic!("expected unary negation");
    };
    assert!(matches!(
        operand.kind,
        ExpressionKind::Identifier(ref ident) if ident.name == "a"
    ));

    let ExpressionKind::Binary {
        left: multiply_left,
        operator: multiply_operator,
        right: multiply_right,
    } = &add_right.kind
    else {
        panic!("expected multiplicative expression");
    };
    assert_eq!(*multiply_operator, BinaryOperator::Multiply);
    assert!(matches!(
        multiply_right.kind,
        ExpressionKind::Literal(Literal::Integer(ref text)) if text == "2"
    ));
    let ExpressionKind::Cast {
        expression: inner_cast,
        ty: outer_type,
    } = &multiply_left.kind
    else {
        panic!("expected chained casts");
    };
    assert!(matches!(
        outer_type.kind,
        TypeRefKind::Primitive(PrimitiveType::Long)
    ));
    let ExpressionKind::Cast { ty: inner_type, .. } = &inner_cast.kind else {
        panic!("expected inner cast");
    };
    assert!(matches!(
        inner_type.kind,
        TypeRefKind::Primitive(PrimitiveType::U8)
    ));
}

#[test]
fn pointer_index_expressions_are_postfix_operators() {
    let source = r#"class P {
    int f(ptr<int> values, int index) {
        int first = values[index];
        values[index] = first;
        values[index] += 2;
        int negated = -values[index];
        long widened = values[index] as long;
        ptr<int> slot = &mut values[index];
        ptr<const int> peek = &values[index];
        return values[values[0]];
    }
}
"#;
    let unit = parse_ok(source);
    let body = method_body(&unit, 0, 0);
    assert_eq!(body.statements.len(), 8);

    let Statement::LocalVar(first) = &body.statements[0] else {
        panic!("expected first declaration");
    };
    let ExpressionKind::Index { target, index } = &first.initializer.as_ref().unwrap().kind else {
        panic!("expected index expression");
    };
    assert!(matches!(
        target.kind,
        ExpressionKind::Identifier(ref ident) if ident.name == "values"
    ));
    assert!(matches!(
        index.kind,
        ExpressionKind::Identifier(ref ident) if ident.name == "index"
    ));

    let Statement::Expression { expression, .. } = &body.statements[1] else {
        panic!("expected assignment statement");
    };
    let ExpressionKind::Assignment {
        target,
        operator,
        value,
    } = &expression.kind
    else {
        panic!("expected assignment");
    };
    assert_eq!(*operator, AssignmentOperator::Assign);
    assert!(matches!(target.kind, ExpressionKind::Index { .. }));
    assert!(matches!(
        value.kind,
        ExpressionKind::Identifier(ref ident) if ident.name == "first"
    ));

    let Statement::Expression { expression, .. } = &body.statements[2] else {
        panic!("expected compound assignment statement");
    };
    let ExpressionKind::Assignment {
        target, operator, ..
    } = &expression.kind
    else {
        panic!("expected compound assignment");
    };
    assert_eq!(*operator, AssignmentOperator::AddAssign);
    assert!(matches!(target.kind, ExpressionKind::Index { .. }));

    let Statement::LocalVar(negated) = &body.statements[3] else {
        panic!("expected negated declaration");
    };
    let ExpressionKind::Unary { operator, operand } = &negated.initializer.as_ref().unwrap().kind
    else {
        panic!("expected unary negation of an index");
    };
    assert_eq!(*operator, UnaryOperator::Negate);
    assert!(matches!(operand.kind, ExpressionKind::Index { .. }));

    let Statement::LocalVar(widened) = &body.statements[4] else {
        panic!("expected widened declaration");
    };
    let ExpressionKind::Cast {
        expression: cast_operand,
        ty,
    } = &widened.initializer.as_ref().unwrap().kind
    else {
        panic!("expected cast of an index");
    };
    assert!(matches!(
        ty.kind,
        TypeRefKind::Primitive(PrimitiveType::Long)
    ));
    assert!(matches!(cast_operand.kind, ExpressionKind::Index { .. }));

    let Statement::LocalVar(slot) = &body.statements[5] else {
        panic!("expected slot declaration");
    };
    let ExpressionKind::Unary { operator, operand } = &slot.initializer.as_ref().unwrap().kind
    else {
        panic!("expected address-of a pointer index");
    };
    assert_eq!(*operator, UnaryOperator::AddressOfMut);
    assert!(matches!(operand.kind, ExpressionKind::Index { .. }));

    let Statement::LocalVar(peek) = &body.statements[6] else {
        panic!("expected peek declaration");
    };
    let ExpressionKind::Unary { operator, operand } = &peek.initializer.as_ref().unwrap().kind
    else {
        panic!("expected address-of a pointer index");
    };
    assert_eq!(*operator, UnaryOperator::AddressOf);
    assert!(matches!(operand.kind, ExpressionKind::Index { .. }));

    let Statement::Return {
        value: Some(returned),
        ..
    } = &body.statements[7]
    else {
        panic!("expected return");
    };
    let ExpressionKind::Index { index: nested, .. } = &returned.kind else {
        panic!("expected nested index");
    };
    let ExpressionKind::Index {
        target: inner_target,
        ..
    } = &nested.kind
    else {
        panic!("expected inner index as the outer index expression");
    };
    assert!(matches!(
        inner_target.kind,
        ExpressionKind::Identifier(ref ident) if ident.name == "values"
    ));
}
