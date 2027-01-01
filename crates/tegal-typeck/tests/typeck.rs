//! Integration tests for name resolution, type checking, and HIR lowering.

use tegal_ast::{BinaryOperator, OwnershipKind, PrimitiveType, StorageClass, UnaryOperator};
use tegal_diagnostics::Diagnostic;
use tegal_hir::{
    BorrowKind, BuiltinFunction, CallTarget, HirExprKind, HirStatement, HirUnit, MemberVisibility,
    ModuleId, Type, TypeKind,
};
use tegal_parser::parse;
use tegal_source::FileId;
use tegal_typeck::{check, check_program};

fn check_source(source: &str) -> (HirUnit, Vec<Diagnostic>) {
    let (ast, parse_diagnostics) = parse(FileId::new(0), source).into_parts();
    assert!(
        parse_diagnostics.is_empty(),
        "unexpected parse diagnostics: {:?}",
        parse_diagnostics
            .iter()
            .map(|diagnostic| (diagnostic.code().as_str(), diagnostic.message()))
            .collect::<Vec<_>>()
    );
    check(&ast).into_parts()
}

fn check_ok(source: &str) -> HirUnit {
    let (unit, diagnostics) = check_source(source);
    assert!(
        diagnostics.is_empty(),
        "unexpected semantic diagnostics: {:?}",
        diagnostics
            .iter()
            .map(|diagnostic| (diagnostic.code().as_str(), diagnostic.message()))
            .collect::<Vec<_>>()
    );
    unit
}

fn diagnostic_codes(diagnostics: &[Diagnostic]) -> Vec<String> {
    diagnostics
        .iter()
        .map(|diagnostic| diagnostic.code().as_str().to_owned())
        .collect()
}

fn error_codes(source: &str) -> Vec<String> {
    let (_, diagnostics) = check_source(source);
    diagnostic_codes(&diagnostics)
}

fn assert_has_code(source: &str, expected: &str) {
    let codes = error_codes(source);
    assert!(
        codes.iter().any(|code| code == expected),
        "expected {expected} in {codes:?}"
    );
}

fn method<'a>(unit: &'a HirUnit, type_index: usize, name: &str) -> &'a tegal_hir::HirFunction {
    let type_decl = &unit.types[type_index];
    type_decl
        .functions
        .iter()
        .filter_map(|id| unit.function(*id))
        .find(|function| function.name == name)
        .unwrap_or_else(|| panic!("missing method {name}"))
}

#[test]
fn hello_world_type_checks_and_lowers_builtin_call() {
    let unit = check_ok(
        r#"package com.example;

public class Main {
    public static void main(String[] args) {
        System.out.println("Hello, Tegal!");
    }
}
"#,
    );

    assert_eq!(unit.modules.len(), 1);
    assert_eq!(unit.modules[0].package.as_deref(), Some("com.example"));
    assert_eq!(unit.types.len(), 1);
    assert_eq!(unit.types[0].name, "Main");

    let main = method(&unit, 0, "main");
    assert!(main.is_static);
    assert_eq!(main.parameters.len(), 1);
    assert_eq!(main.parameters[0].ty.to_string(), "String[]");
    assert_eq!(main.return_type, Type::primitive(PrimitiveType::Void));

    let body = main.body.as_ref().expect("main body");
    let HirStatement::Expression { expression, .. } = &body.statements[0] else {
        panic!("expected expression statement");
    };
    let HirExprKind::Call {
        target,
        arguments,
        receiver,
    } = &expression.kind
    else {
        panic!("expected call");
    };
    assert_eq!(*target, CallTarget::Builtin(BuiltinFunction::Println));
    assert!(receiver.is_none());
    assert_eq!(arguments.len(), 1);
    assert_eq!(arguments[0].ty, Type::external("String"));
}

#[test]
fn local_variable_type_inference_and_usage() {
    let unit = check_ok(
        r#"class A {
    int run() {
        var a = 1;
        var b = 2.5;
        var c = "text";
        var d = true;
        long e = a;
        double f = b;
        final var g = a + e;
        return a;
    }
}
"#,
    );

    let run = method(&unit, 0, "run");
    let body = run.body.as_ref().unwrap();
    let declared: Vec<(String, Type)> = body
        .statements
        .iter()
        .filter_map(|statement| match statement {
            HirStatement::Local { local, .. } => Some((local.name.clone(), local.ty.clone())),
            _ => None,
        })
        .collect();
    assert_eq!(
        declared,
        vec![
            ("a".to_owned(), Type::primitive(PrimitiveType::Int)),
            ("b".to_owned(), Type::primitive(PrimitiveType::Double)),
            ("c".to_owned(), Type::external("String")),
            ("d".to_owned(), Type::primitive(PrimitiveType::Boolean)),
            ("e".to_owned(), Type::primitive(PrimitiveType::Long)),
            ("f".to_owned(), Type::primitive(PrimitiveType::Double)),
            ("g".to_owned(), Type::primitive(PrimitiveType::Long)),
        ]
    );
}

#[test]
fn arithmetic_promotion_and_comparisons() {
    let unit = check_ok(
        r#"class A {
    int calc(int a, long b, float c, double d) {
        long sum = a + b;
        float mixed = a + c;
        double wide = a + d;
        int bit = (a & 1) | (a ^ 2);
        boolean less = a < b;
        boolean equal = a == b;
        boolean logic = less && equal || !less;
        a += 1;
        a *= 2;
        a &= 3;
        return a;
    }
}
"#,
    );

    let calc = method(&unit, 0, "calc");
    assert_eq!(calc.return_type, Type::primitive(PrimitiveType::Int));
    assert!(calc.body.is_some());
}

#[test]
fn classes_fields_constructors_and_method_calls() {
    let unit = check_ok(
        r#"class User {
    private String name;
    private int age;
    static int count;

    User(String name, int age) {
        this.name = name;
        this.age = age;
    }

    void setAge(int age) {
        this.age = age;
    }

    String getName() {
        return name;
    }

    void rename(String next) {
        this.name = next;
    }

    static int count() {
        return count;
    }
}

class App {
    void run() {
        User u = new User("Alex", 2);
        String n = u.getName();
        u.rename(n);
        int c = User.count();
        u.setAge(3);
    }
}
"#,
    );

    assert_eq!(unit.types.len(), 2);
    let user = &unit.types[0];
    assert_eq!(user.fields.len(), 3);
    assert_eq!(user.fields[0].ty, Type::external("String"));
    assert_eq!(user.fields[2].ty, Type::primitive(PrimitiveType::Int));

    let run = method(&unit, 1, "run");
    let body = run.body.as_ref().unwrap();
    assert_eq!(body.statements.len(), 5);
    let HirStatement::Local { initializer, .. } = &body.statements[0] else {
        panic!("expected local");
    };
    let new = initializer.as_ref().expect("initializer");
    assert!(matches!(new.kind, HirExprKind::New { .. }));
    let HirStatement::Local { initializer, .. } = &body.statements[1] else {
        panic!("expected local");
    };
    assert!(matches!(
        initializer.as_ref().expect("init").kind,
        HirExprKind::Call {
            receiver: Some(_),
            ..
        }
    ));
}

#[test]
fn interfaces_and_abstract_classes_are_accepted() {
    let unit = check_ok(
        r#"interface Printable {
    void print();
}

abstract class Shape {
    abstract double area();

    public abstract void print();
}
"#,
    );

    assert_eq!(unit.types.len(), 2);
    assert!(unit.types[1].is_abstract);
    let area = method(&unit, 1, "area");
    assert!(area.is_abstract);
    assert!(area.body.is_none());
    let print = method(&unit, 1, "print");
    assert!(print.is_abstract);
    assert!(unit.types[0].functions.iter().all(|id| {
        unit.function(*id)
            .is_some_and(|function| function.is_abstract)
    }));
}

#[test]
fn control_flow_is_checked() {
    let unit = check_ok(
        r#"class Flow {
    int run(int n) {
        int total = 0;
        while (total < n) {
            total += 1;
            if (total == 5) {
                continue;
            } else if (total > 8) {
                break;
            }
        }
        if (n > 0) {
            return total;
        } else {
            return -1;
        }
    }
}
"#,
    );

    let run = method(&unit, 0, "run");
    let body = run.body.as_ref().unwrap();
    assert!(matches!(body.statements[1], HirStatement::While { .. }));
    assert!(matches!(body.statements[2], HirStatement::If { .. }));
}

#[test]
fn nullable_types_only_accept_null_when_marked() {
    let unit = check_ok(
        r#"class A {
    String? maybe;
    String name;

    void f() {
        String? local = null;
        String? text = "x";
        text = null;
    }

    void g() {
        String? x = null;
        x = "s";
        boolean eq = x == null;
    }
}
"#,
    );

    let decl = &unit.types[0];
    assert_eq!(decl.fields[0].ty.to_string(), "String?");
    assert_eq!(decl.fields[1].ty.to_string(), "String");
}

#[test]
fn nullable_does_not_accept_null_and_reports_e2012() {
    assert_has_code(
        r#"class A {
    void f() {
        String name = null;
    }
}
"#,
        "TGL-E2012",
    );
    assert_has_code(
        r#"class A {
    void f() {
        String name = "x";
        name = null;
    }
}
"#,
        "TGL-E2012",
    );
}

#[test]
fn nullable_member_access_is_rejected() {
    assert_has_code(
        r#"class User {
    int age;
}

class A {
    void f(User? u) {
        int x = u.age;
    }
}
"#,
        "TGL-E2012",
    );
}

#[test]
fn array_assignments_require_matching_element_types() {
    let unit = check_ok(
        r#"class A {
    int[] numbers;

    void f() {
        int[] local = numbers;
        numbers = local;
        String?[] names = null;
    }
}
"#,
    );
    assert_eq!(unit.types[0].fields[0].ty.to_string(), "int[]");

    assert_has_code(
        r#"class A {
    void f() {
        int[] numbers = null;
    }
}
"#,
        "TGL-E2012",
    );

    assert_has_code(
        r#"class A {
    int[] a;
    String[] b;

    void f() {
        a = b;
    }
}
"#,
        "TGL-E2006",
    );
}

#[test]
fn literal_types_and_overflow_are_checked() {
    let unit = check_ok(
        r#"class A {
    void f() {
        var i = 2147483647;
        var l = 2147483648;
        var d = 1.5;
        var c = 'a';
        var b = false;
    }
}
"#,
    );
    let body = method(&unit, 0, "f").body.as_ref().unwrap();
    let types: Vec<Type> = body
        .statements
        .iter()
        .filter_map(|statement| match statement {
            HirStatement::Local { local, .. } => Some(local.ty.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(
        types,
        vec![
            Type::primitive(PrimitiveType::Int),
            Type::primitive(PrimitiveType::Long),
            Type::primitive(PrimitiveType::Double),
            Type::primitive(PrimitiveType::Char),
            Type::primitive(PrimitiveType::Boolean),
        ]
    );

    assert_has_code(
        r#"class A {
    void f() {
        var tooBig = 9223372036854775808;
    }
}
"#,
        "TGL-E2013",
    );
}

#[test]
fn operators_require_compatible_operands() {
    assert_has_code(
        r#"class A {
    void f() {
        boolean bad = 1 + true;
    }
}
"#,
        "TGL-E2006",
    );
    assert_has_code(
        r#"class A {
    void f() {
        boolean bad = !1;
    }
}
"#,
        "TGL-E2006",
    );
    assert_has_code(
        r#"class A {
    void f() {
        int bad = ~1.5;
    }
}
"#,
        "TGL-E2006",
    );
    assert_has_code(
        r#"class A {
    void f() {
        boolean bad = 1 && 2;
    }
}
"#,
        "TGL-E2006",
    );
    assert_has_code(
        r#"class A {
    void f() {
        boolean bad = "a" == 1;
    }
}
"#,
        "TGL-E2006",
    );
    assert_has_code(
        r#"class A {
    void f() {
        var x = 1 / true;
    }
}
"#,
        "TGL-E2006",
    );
}

#[test]
fn unresolved_names_and_members_are_reported() {
    assert_has_code(
        r#"class A {
    void f() {
        int x = missing;
    }
}
"#,
        "TGL-E2007",
    );
    assert_has_code(
        r#"class A {
    void f() {
        missing();
    }
}
"#,
        "TGL-E2007",
    );
    assert_has_code(
        r#"class A {
    void f() {
        int x = this.missing;
    }
}
"#,
        "TGL-E2007",
    );
    assert_has_code(
        r#"class A {
    void f() {
        this.missing();
    }
}
"#,
        "TGL-E2007",
    );
    assert_has_code(
        r#"class A {
    void f(A a) {
        a.missing();
    }
}
"#,
        "TGL-E2007",
    );
}

#[test]
fn unresolved_types_are_reported() {
    assert_has_code(
        r#"class A {
    Missing value;
}
"#,
        "TGL-E2001",
    );
    assert_has_code(
        r#"class A {
    java.util.List<String> names;
}
"#,
        "TGL-E2001",
    );
}

#[test]
fn call_arity_and_argument_types_are_checked() {
    assert_has_code(
        r#"class A {
    int f(int a) {
        return a;
    }

    void g() {
        f();
    }
}
"#,
        "TGL-E2010",
    );
    assert_has_code(
        r#"class A {
    int f(int a) {
        return a;
    }

    void g() {
        f(1, 2);
    }
}
"#,
        "TGL-E2010",
    );
    assert_has_code(
        r#"class A {
    int f(int a) {
        return a;
    }

    void g() {
        f("text");
    }
}
"#,
        "TGL-E2006",
    );
    assert_has_code(
        r#"class A {
    void g() {
        System.out.println(1, 2);
    }
}
"#,
        "TGL-E2010",
    );
    assert_has_code(
        r#"class A {
    void g(A a) {
        System.out.println(a);
    }
}
"#,
        "TGL-E2006",
    );
}

#[test]
fn assignment_rules_are_checked() {
    assert_has_code(
        r#"class A {
    void f() {
        final int x = 1;
        x = 2;
    }
}
"#,
        "TGL-E2008",
    );
    assert_has_code(
        r#"class A {
    final int x = 1;

    A() {
        x = 2;
    }
}
"#,
        "TGL-E2008",
    );
    assert_has_code(
        r#"class A {
    void f() {
        1 = 2;
    }
}
"#,
        "TGL-E2008",
    );
    assert_has_code(
        r#"class A {
    int x;

    void f() {
        var y = 1;
        y = "text";
    }
}
"#,
        "TGL-E2006",
    );
    assert_has_code(
        r#"class A {
    void f() {
        int x = 1;
        x = 2;
    }

    void g() {
        int x = true;
    }
}
"#,
        "TGL-E2006",
    );
}

#[test]
fn invalid_declaration_shapes_are_reported() {
    assert_has_code(
        r#"class A {
    abstract int x;
}
"#,
        "TGL-E2004",
    );
    assert_has_code(
        r#"class A {
    A() {
    }

    A(int x) {
    }
}
"#,
        "TGL-E2003",
    );
    assert_has_code(
        r#"class A {
    static int f(int a) {
        return a;
    }

    static long f(long a) {
        return a;
    }
}
"#,
        "TGL-E2003",
    );
    assert_has_code(
        r#"class A {
    void f(int a, int a) {
    }
}
"#,
        "TGL-E2003",
    );
    assert_has_code(
        r#"class A {
    void f() {
    }

    void f() {
    }
}
"#,
        "TGL-E2003",
    );
    assert_has_code(
        r#"class A {
    void f() {
    }
}

class A {
}
"#,
        "TGL-E2003",
    );
    assert_has_code(
        r#"class A {
    int x;
    int x;
}
"#,
        "TGL-E2003",
    );
    assert_has_code(
        r#"class A {
    void f() {
        int x = 1;
        int x = 2;
    }
}
"#,
        "TGL-E2003",
    );
}

#[test]
fn missing_return_and_invalid_returns_are_reported() {
    assert_has_code(
        r#"class A {
    int f() {
        int x = 1;
    }
}
"#,
        "TGL-E2011",
    );
    assert_has_code(
        r#"class A {
    void f() {
        return 1;
    }
}
"#,
        "TGL-E2011",
    );
    assert_has_code(
        r#"class A {
    int f() {
        return;
    }
}
"#,
        "TGL-E2011",
    );
    assert_has_code(
        r#"class A {
    int f() {
        return "text";
    }
}
"#,
        "TGL-E2006",
    );
}

#[test]
fn loop_control_outside_loops_is_reported() {
    assert_has_code(
        r#"class A {
    void f() {
        break;
    }
}
"#,
        "TGL-E2011",
    );
    assert_has_code(
        r#"class A {
    void f() {
        continue;
    }
}
"#,
        "TGL-E2011",
    );
}

#[test]
fn static_context_rules_are_enforced() {
    assert_has_code(
        r#"class A {
    int x;

    static void f() {
        int y = x;
    }
}
"#,
        "TGL-E2015",
    );
    assert_has_code(
        r#"class A {
    static void f() {
        int y = this.x;
    }
}
"#,
        "TGL-E2015",
    );
    assert_has_code(
        r#"class A {
    void instance() {
    }

    static void f() {
        instance();
    }
}
"#,
        "TGL-E2015",
    );
    assert_has_code(
        r#"class A {
    int f(int a) {
        return a;
    }

    static void g(int a) {
        f(a);
    }
}
"#,
        "TGL-E2015",
    );
    assert_has_code(
        r#"class A {
    int x;

    static void f() {
        int y = A.x;
    }
}
"#,
        "TGL-E2015",
    );
}

#[test]
fn generic_inheritance_and_annotation_constructs_outside_subset_are_reported() {
    assert_has_code("class Box<T> {}\n", "TGL-E2002");
    assert_has_code("class A extends B {}\n", "TGL-E2001");
    assert_has_code("class A implements B {}\n", "TGL-E2001");
    assert_has_code(
        r#"class A {
    java.util.List<String> names;
}
"#,
        "TGL-E2002",
    );
    assert_has_code(
        r#"@NoHeap
class A {
}
"#,
        "TGL-E2002",
    );
    assert_has_code(
        r#"interface A {
    void f() {
    }
}
"#,
        "TGL-E2004",
    );
    assert_has_code(
        r#"class A {
    abstract void f() {
    }
}
"#,
        "TGL-E2004",
    );
    assert_has_code(
        r#"class A {
    abstract void f();
}
"#,
        "TGL-E2004",
    );
}

#[test]
fn invalid_types_are_reported() {
    assert_has_code(
        r#"class A {
    void x;
}
"#,
        "TGL-E2005",
    );
    assert_has_code(
        r#"class A {
    void f(int? x) {
    }
}
"#,
        "TGL-E2005",
    );
    assert_has_code(
        r#"class A {
    void[] values;
}
"#,
        "TGL-E2005",
    );
    assert_has_code(
        r#"class A {
    void f() {
        void x = 1;
    }
}
"#,
        "TGL-E2005",
    );
}

#[test]
fn instantiation_rules_are_checked() {
    let unit = check_ok(
        r#"class User {
    int age;

    User(int age) {
        this.age = age;
    }
}

class A {
    void f() {
        User u = new User(1);
    }
}
"#,
    );
    assert_eq!(unit.types.len(), 2);

    assert_has_code(
        r#"interface I {
    void f();
}

class A {
    void g() {
        I i = new I();
    }
}
"#,
        "TGL-E2009",
    );
    assert_has_code(
        r#"abstract class B {
    abstract void f();
}

class A {
    void g() {
        B b = new B();
    }
}
"#,
        "TGL-E2009",
    );
    assert_has_code(
        r#"class User {
    User(int age) {
    }
}

class A {
    void g() {
        User u = new User();
    }
}
"#,
        "TGL-E2010",
    );
    assert_has_code(
        r#"class A {
    void g() {
        var x = new Missing();
    }
}
"#,
        "TGL-E2001",
    );
}

#[test]
fn move_expression_preserves_type() {
    let unit = check_ok(
        r#"class A {
    void f() {
        String s = "x";
        var moved = move s;
    }
}
"#,
    );
    let body = method(&unit, 0, "f").body.as_ref().unwrap();
    let HirStatement::Local { initializer, .. } = &body.statements[1] else {
        panic!("expected local");
    };
    let init = initializer.as_ref().unwrap();
    assert_eq!(init.ty, Type::external("String"));
    assert!(matches!(init.kind, HirExprKind::Move(_)));
}

#[test]
fn nullability_of_inferred_locals_and_void_expressions() {
    assert_has_code(
        r#"class A {
    void f() {
        var x = null;
    }
}
"#,
        "TGL-E2009",
    );
    assert_has_code(
        r#"class A {
    void f() {
        var x;
    }
}
"#,
        "TGL-E2009",
    );
    assert_has_code(
        r#"class A {
    void f() {
        final int x;
    }
}
"#,
        "TGL-E2009",
    );
    assert_has_code(
        r#"class A {
    void g() {
    }

    void f() {
        int x = g();
    }
}
"#,
        "TGL-E2006",
    );
}

#[test]
fn diagnostics_are_sorted_by_source_position() {
    let (_, diagnostics) = check_source(
        r#"class A {
    Missing a;
    int x;

    void f() {
        int y = nope;
        boolean b = 1;
    }
}
"#,
    );
    let starts: Vec<u32> = diagnostics
        .iter()
        .map(|diagnostic| diagnostic.primary_span().unwrap().start())
        .collect();
    let mut sorted = starts.clone();
    sorted.sort_unstable();
    assert_eq!(starts, sorted);
    assert!(diagnostics.len() >= 3);
}

#[test]
fn error_types_suppress_cascading_diagnostics() {
    let (unit, diagnostics) = check_source(
        r#"class A {
    Missing value;

    int f() {
        return value;
    }
}
"#,
    );
    assert_eq!(error_codes_for(&diagnostics), vec!["TGL-E2001"]);
    assert_eq!(unit.types.len(), 1);
}

fn error_codes_for(diagnostics: &[Diagnostic]) -> Vec<String> {
    diagnostic_codes(diagnostics)
}

fn check_program_sources(sources: &[&str]) -> (HirUnit, Vec<Diagnostic>) {
    let mut units = Vec::with_capacity(sources.len());
    let mut parse_diagnostics = Vec::new();
    for (index, source) in sources.iter().enumerate() {
        let (ast, diagnostics) = parse(FileId::new(index as u32), source).into_parts();
        parse_diagnostics.extend(diagnostics);
        units.push(ast);
    }
    assert!(
        parse_diagnostics.is_empty(),
        "unexpected parse diagnostics: {:?}",
        parse_diagnostics
            .iter()
            .map(|diagnostic| (diagnostic.code().as_str(), diagnostic.message()))
            .collect::<Vec<_>>()
    );
    check_program(&units).into_parts()
}

fn program_error_codes(sources: &[&str]) -> Vec<String> {
    let (_, diagnostics) = check_program_sources(sources);
    diagnostic_codes(&diagnostics)
}

fn check_program_ok(sources: &[&str]) -> HirUnit {
    let (unit, diagnostics) = check_program_sources(sources);
    assert!(
        diagnostics.is_empty(),
        "unexpected semantic diagnostics: {:?}",
        diagnostics
            .iter()
            .map(|diagnostic| (diagnostic.code().as_str(), diagnostic.message()))
            .collect::<Vec<_>>()
    );
    unit
}

#[test]
fn hir_dump_is_deterministic_and_contains_resolved_types() {
    let source = r#"package app;

class User {
    String name;

    User(String name) {
        this.name = name;
    }

    String getName() {
        return name;
    }
}

class App {
    void run() {
        User u = new User("Alex");
        String n = u.getName();
        System.out.println(n);
        int total = 1 + 2;
    }
}
"#;
    let unit = check_ok(source);
    let first = tegal_hir::dump::unit(&unit);
    let second = tegal_hir::dump::unit(&check_ok(source));
    assert_eq!(first, second);
    assert!(first.contains("field #0 name: String"));
    assert!(first.contains("function #0 User.User constructor(name local#0: String): void"));
    assert!(first.contains("call(fn#1 getName receiver="));
    assert!(first.contains("new(User #0, ["));
    assert!(first.contains("builtin println"));
    assert!(first.contains("binary(+, "));
    assert!(first.contains(": int"));
}

#[test]
fn type_display_formats_nullable_arrays_and_named_types() {
    let unit = check_ok(
        r#"class A {
    String?[] names;
    int[][] grid;
}
"#,
    );
    assert_eq!(unit.types[0].fields[0].ty.to_string(), "String?[]");
    assert_eq!(unit.types[0].fields[1].ty.to_string(), "int[][]");
    let named = Type::declared(tegal_hir::TypeDefId::new(0), "A");
    assert_eq!(named.with_nullable(true).to_string(), "A?");
    assert_eq!(Type::null().to_string(), "null");
    assert_eq!(Type::error().to_string(), "{error}");
    assert!(matches!(
        Type::external("String").kind,
        TypeKind::Named { .. }
    ));
}

#[test]
fn cross_module_imports_resolve_types_and_static_calls() {
    const MATH: &str = r#"package app;

public class Math {
    public static int add(int left, int right) {
        return left + right;
    }
}
"#;
    const MAIN: &str = r#"package app;

import app.Math;

public class Main {
    public static void main(String[] args) {
        int sum = Math.add(1, 2);
        System.out.println(sum);
    }
}
"#;
    let unit = check_program_ok(&[MATH, MAIN]);

    assert_eq!(unit.modules.len(), 2);
    assert_eq!(unit.modules[0].package.as_deref(), Some("app"));
    assert!(unit.modules[0].imports.is_empty());
    assert_eq!(unit.modules[1].package.as_deref(), Some("app"));
    assert_eq!(unit.modules[1].imports, vec!["app.Math".to_owned()]);
    assert_eq!(unit.types.len(), 2);
    assert_eq!(unit.types[0].module, ModuleId::new(0));
    assert_eq!(unit.types[1].module, ModuleId::new(1));
    assert!(unit.types[0].is_public);
    assert!(unit.types[1].is_public);

    let main = method(&unit, 1, "main");
    let body = main.body.as_ref().expect("main body");
    let HirStatement::Local { initializer, .. } = &body.statements[0] else {
        panic!("expected local");
    };
    let initializer = initializer.as_ref().expect("initializer");
    let HirExprKind::Call { target, .. } = &initializer.kind else {
        panic!("expected call");
    };
    let CallTarget::Function(callee_id) = target else {
        panic!("expected function call");
    };
    let callee = unit.function(*callee_id).expect("callee");
    assert_eq!(callee.name, "add");
    assert_eq!(callee.owner, unit.types[0].id);

    let dumped = tegal_hir::dump::unit(&unit);
    assert!(dumped.contains("module #0 package app\n"));
    assert!(dumped.contains("module #1 package app\n"));
    assert!(dumped.contains("  import app.Math\n"));
    assert!(dumped.contains("class Math #0 public\n"));
    assert!(dumped.contains("class Main #1 public\n"));
}

#[test]
fn same_package_and_qualified_type_names_resolve_across_modules() {
    const HELPER: &str = r#"package app;

public class Helper {
    public static int answer() {
        return 42;
    }
}
"#;
    const SAME_PACKAGE: &str = r#"package app;

class Caller {
    int run() {
        return Helper.answer();
    }
}
"#;
    const QUALIFIED: &str = r#"package client;

class Client {
    app.Helper helper;
}
"#;
    let unit = check_program_ok(&[HELPER, SAME_PACKAGE, QUALIFIED]);

    assert_eq!(unit.types.len(), 3);
    let client = &unit.types[2];
    assert_eq!(client.module, ModuleId::new(2));
    let field = &client.fields[0];
    assert_eq!(field.name, "helper");
    assert_eq!(field.ty.definition(), Some(unit.types[0].id));
    assert_eq!(field.ty.to_string(), "Helper");

    let run = method(&unit, 1, "run");
    let body = run.body.as_ref().expect("run body");
    let HirStatement::Return {
        value: Some(value), ..
    } = &body.statements[0]
    else {
        panic!("expected return");
    };
    let HirExprKind::Call { target, .. } = &value.kind else {
        panic!("expected call");
    };
    assert!(
        matches!(target, CallTarget::Function(id) if unit.function(*id).is_some_and(|function| function.name == "answer"))
    );
}

#[test]
fn non_public_types_are_rejected_across_modules() {
    const HIDDEN: &str = r#"package app;

class Hidden {
    static int secret() {
        return 7;
    }
}
"#;
    assert_eq!(
        program_error_codes(&[
            HIDDEN,
            r#"package app;

class Main {
    int run() {
        return Hidden.secret();
    }
}
"#,
        ]),
        vec!["TGL-E2018".to_owned()]
    );
    assert_eq!(
        program_error_codes(&[
            HIDDEN,
            r#"package client;

class Main {
    app.Hidden hidden;
}
"#,
        ]),
        vec!["TGL-E2018".to_owned()]
    );
    assert_eq!(
        program_error_codes(&[
            HIDDEN,
            r#"package client;

import app.Hidden;

class Main {
    Hidden hidden;
}
"#,
        ]),
        vec!["TGL-E2018".to_owned()]
    );
}

#[test]
fn member_visibility_is_recorded_in_hir_and_allows_legal_access() {
    let unit = check_ok(
        r#"class A {
    private int secret;
    protected static int guarded;
    int value;

    private A(int secret) {
        this.secret = secret;
    }

    private static int hidden() {
        return 2;
    }

    static A create() {
        A a = new A(1);
        return a;
    }

    int read() {
        return secret + value + hidden() + A.guarded;
    }
}
"#,
    );
    assert_eq!(
        unit.types[0].fields[0].visibility,
        MemberVisibility::Private
    );
    assert_eq!(
        unit.types[0].fields[1].visibility,
        MemberVisibility::Protected
    );
    assert_eq!(unit.types[0].fields[2].visibility, MemberVisibility::Module);
    assert_eq!(method(&unit, 0, "A").visibility, MemberVisibility::Private);
    assert_eq!(
        method(&unit, 0, "hidden").visibility,
        MemberVisibility::Private
    );
    assert_eq!(
        method(&unit, 0, "create").visibility,
        MemberVisibility::Module
    );
    assert_eq!(
        method(&unit, 0, "read").visibility,
        MemberVisibility::Module
    );

    check_ok(
        r#"class A {
    int value;
    protected int guarded;

    A(int value) {
        this.value = value;
    }

    int get() {
        return value;
    }
}

class B {
    int read(A a) {
        A other = new A(2);
        return a.value + a.guarded + a.get() + other.value;
    }
}
"#,
    );
}

#[test]
fn public_members_are_accessible_across_modules() {
    const BOX: &str = r#"package app;

public class Box {
    public int value;

    public Box(int value) {
        this.value = value;
    }

    public int get() {
        return value;
    }

    public static int next() {
        return 1;
    }
}
"#;
    const MAIN: &str = r#"package app;

import app.Box;

class Main {
    int run() {
        Box box = new Box(2);
        return box.value + box.get() + Box.next();
    }
}
"#;
    check_program_ok(&[BOX, MAIN]);
}

#[test]
fn private_members_are_rejected_outside_the_declaring_type() {
    assert_eq!(
        error_codes(
            r#"class A {
    private int secret;
}

class B {
    int run(A a) {
        return a.secret;
    }
}
"#
        ),
        vec!["TGL-E2019".to_owned()]
    );
    assert_eq!(
        error_codes(
            r#"class A {
    private int secret;
}

class B {
    void run(A a) {
        a.secret = 2;
    }
}
"#
        ),
        vec!["TGL-E2019".to_owned()]
    );
    assert_eq!(
        error_codes(
            r#"class A {
    private static int hidden() {
        return 1;
    }
}

class B {
    int run() {
        return A.hidden();
    }
}
"#
        ),
        vec!["TGL-E2019".to_owned()]
    );
    assert_eq!(
        error_codes(
            r#"class A {
    private int hidden() {
        return 1;
    }
}

class B {
    int run(A a) {
        return a.hidden();
    }
}
"#
        ),
        vec!["TGL-E2019".to_owned()]
    );
    assert_eq!(
        error_codes(
            r#"class A {
    private A() {
    }
}

class B {
    A make() {
        return new A();
    }
}
"#
        ),
        vec!["TGL-E2019".to_owned()]
    );
    assert_eq!(
        error_codes(
            r#"class A {
    private static int secret = 1;
}

class B {
    int value = A.secret;
}
"#
        ),
        vec!["TGL-E2019".to_owned()]
    );
}

#[test]
fn module_and_protected_members_are_rejected_across_modules() {
    assert_eq!(
        program_error_codes(&[
            "package app;\n\npublic class A {\n    int value;\n}\n",
            "package app;\n\nclass Main {\n    int run(A a) {\n        return a.value;\n    }\n}\n",
        ]),
        vec!["TGL-E2019".to_owned()]
    );
    assert_eq!(
        program_error_codes(&[
            "package app;\n\npublic class A {\n    static int secret() {\n        return 1;\n    }\n}\n",
            "package app;\n\nclass Main {\n    int run() {\n        return A.secret();\n    }\n}\n",
        ]),
        vec!["TGL-E2019".to_owned()]
    );
    assert_eq!(
        program_error_codes(&[
            "package app;\n\npublic class A {\n    protected static int guarded() {\n        return 1;\n    }\n}\n",
            "package app;\n\nclass Main {\n    int run() {\n        return A.guarded();\n    }\n}\n",
        ]),
        vec!["TGL-E2019".to_owned()]
    );
}

#[test]
fn conflicting_or_invalid_access_modifiers_are_reported() {
    assert_eq!(
        error_codes(
            r#"class A {
    public private int x;
}
"#
        ),
        vec!["TGL-E2004".to_owned()]
    );
    assert_eq!(
        error_codes(
            r#"class A {
    public protected int f() {
        return 1;
    }
}
"#
        ),
        vec!["TGL-E2004".to_owned()]
    );
    assert_eq!(
        error_codes(
            r#"class A {
    private public A() {
    }
}
"#
        ),
        vec!["TGL-E2004".to_owned()]
    );
    assert_eq!(
        error_codes("private class A {}\n"),
        vec!["TGL-E2004".to_owned()]
    );
    assert_eq!(
        error_codes("public private class A {}\n"),
        vec!["TGL-E2004".to_owned()]
    );
}

#[test]
fn hir_dump_records_member_visibility() {
    let unit = check_ok(
        r#"class A {
    private int secret;
    protected static int guarded;
    public static int open() {
        return 1;
    }
    int defaulted() {
        return 0;
    }
}
"#,
    );
    let dumped = tegal_hir::dump::unit(&unit);
    assert!(dumped.contains("field #0 secret: int private"), "{dumped}");
    assert!(
        dumped.contains("field #1 guarded: int protected static"),
        "{dumped}"
    );
    assert!(
        dumped.contains("function #0 A.open public static(): int"),
        "{dumped}"
    );
    assert!(
        dumped.contains("function #1 A.defaulted(): int"),
        "{dumped}"
    );
}

#[test]
fn import_errors_are_reported() {
    assert_eq!(
        program_error_codes(&[
            r#"package app;

class Main {
}
"#,
            r#"package app;

import app.Missing;

class Other {
}
"#,
        ]),
        vec!["TGL-E2016".to_owned()]
    );

    const MATH: &str = r#"package app;

public class Math {
}
"#;
    assert_eq!(
        program_error_codes(&[
            MATH,
            r#"package app;

import app.Math;
import app.Math;

class Main {
}
"#,
        ]),
        vec!["TGL-E2017".to_owned()]
    );

    assert_eq!(
        program_error_codes(&[
            r#"package a;

public class User {
}
"#,
            r#"package b;

public class User {
}
"#,
            r#"package client;

import a.User;
import b.User;

class Main {
    User user;
}
"#,
        ]),
        vec!["TGL-E2017".to_owned()]
    );

    assert_eq!(
        program_error_codes(&[
            r#"package a;

public class User {
}
"#,
            r#"package app;

import a.User;

class User {
}
"#,
        ]),
        vec!["TGL-E2017".to_owned()]
    );
}

#[test]
fn duplicate_qualified_types_are_rejected_across_modules() {
    assert_eq!(
        program_error_codes(&[
            r#"package a;

public class User {
}
"#,
            r#"package a;

public class User {
}
"#,
        ]),
        vec!["TGL-E2003".to_owned()]
    );
    let unit = check_program_ok(&[
        r#"package a;

class User {
}
"#,
        r#"package b;

class User {
}
"#,
    ]);
    assert_eq!(unit.types.len(), 2);
    assert_eq!(unit.types[0].module, ModuleId::new(0));
    assert_eq!(unit.types[1].module, ModuleId::new(1));
}

#[test]
fn unimported_types_from_other_packages_are_unresolved() {
    assert_eq!(
        program_error_codes(&[
            r#"package a;

public class User {
}
"#,
            r#"package b;

class Main {
    User user;
}
"#,
        ]),
        vec!["TGL-E2001".to_owned()]
    );
}

#[test]
fn struct_declarations_resolve_fields_and_reject_instantiation() {
    let unit = check_ok(
        r#"public struct Point {
    int x;
    int y;
}

class Main {
    int read(Point point) {
        return point.x;
    }
}
"#,
    );
    assert_eq!(unit.types[0].kind, tegal_ast::TypeDeclKind::Struct);
    assert_eq!(unit.types[0].fields.len(), 2);
    assert_eq!(unit.types[0].fields[0].name, "x");
    let read = method(&unit, 1, "read");
    assert_eq!(read.parameters[0].ty.name(), Some("Point"));

    assert_eq!(
        error_codes(
            r#"struct Point {
    int x;
}

class Main {
    static void f() {
        Point p = new Point();
    }
}
"#
        ),
        vec!["TGL-E2009".to_owned()]
    );
}

#[test]
fn struct_field_and_modifier_rules_are_enforced() {
    assert_eq!(
        error_codes(
            r#"struct Point {
    static int x;
}
"#
        ),
        vec!["TGL-E2004".to_owned()]
    );
    assert_eq!(
        error_codes(
            r#"abstract struct Point {
    int x;
}
"#
        ),
        vec!["TGL-E2004".to_owned()]
    );
}

#[test]
fn enum_constants_resolve_through_the_enum_type() {
    let unit = check_ok(
        r#"enum Color {
    RED,
    GREEN,
    BLUE
}

class Main {
    Color pick() {
        Color color = Color.RED;
        boolean same = color == Color.BLUE;
        Color chosen = color;
        return Color.GREEN;
    }
}
"#,
    );
    assert_eq!(unit.types[0].kind, tegal_ast::TypeDeclKind::Enum);
    assert_eq!(
        unit.types[0]
            .variants
            .iter()
            .map(|variant| variant.name.as_str())
            .collect::<Vec<_>>(),
        ["RED", "GREEN", "BLUE"]
    );
    let pick = method(&unit, 1, "pick");
    let body = pick.body.as_ref().expect("pick body");
    let HirStatement::Local { initializer, .. } = &body.statements[0] else {
        panic!("expected local");
    };
    let HirExprKind::EnumConstant { type_def, variant } = &initializer.as_ref().unwrap().kind
    else {
        panic!("expected enum constant");
    };
    assert_eq!(type_def.raw(), 0);
    assert_eq!(variant, "RED");
}

#[test]
fn enum_misuse_is_reported() {
    assert_eq!(
        error_codes(
            r#"enum Color {
    RED
}

class Main {
    Color f() {
        return Color.PURPLE;
    }
}
"#
        ),
        vec!["TGL-E2007".to_owned()]
    );
    assert_eq!(
        error_codes(
            r#"enum Color {
    RED
}

class Main {
    static void f() {
        Color c = new Color();
    }
}
"#
        ),
        vec!["TGL-E2009".to_owned()]
    );
    assert_eq!(
        error_codes(
            r#"enum Color {
    RED
}

class Main {
    static void f(Color c) {
        int x = c.RED;
    }
}
"#
        ),
        vec!["TGL-E2009".to_owned()]
    );
}

#[test]
fn enum_constants_cross_module_boundaries() {
    let unit = check_program_ok(&[
        r#"package app;

public enum Color {
    RED,
    GREEN
}
"#,
        r#"package app;

import app.Color;

class Main {
    Color pick() {
        return Color.GREEN;
    }
}
"#,
    ]);
    assert_eq!(unit.types.len(), 2);
    assert_eq!(unit.types[0].variants.len(), 2);
}

#[test]
fn invalid_inheritance_and_override_rules_report_e2020() {
    let cases: [&str; 22] = [
        r#"class Base {}
struct S extends Base {
    int x;
}
"#,
        r#"interface I {}
interface J implements I {}
"#,
        r#"class A {}
class B extends A, A {}
"#,
        r#"interface I {}
class C extends I {}
"#,
        r#"class A {}
class C implements A {}
"#,
        r#"class A {}
interface I extends A {}
"#,
        r#"class A extends B {}
class B extends A {}
"#,
        r#"interface A extends B {}
interface B extends A {}
"#,
        r#"final class A {}
class B extends A {}
"#,
        r#"class A {
    final int f() {
        return 1;
    }
}
class B extends A {
    int f() {
        return 2;
    }
}
"#,
        r#"class A {
    int f() {
        return 1;
    }
}
class B extends A {
    int f(int x) {
        return 2;
    }
}
"#,
        r#"class A {
    int f() {
        return 1;
    }
}
class B extends A {
    boolean f() {
        return true;
    }
}
"#,
        r#"class A {
    int f() {
        return 1;
    }
}
class B extends A {
    static int f() {
        return 2;
    }
}
"#,
        r#"class A {
    static int f() {
        return 1;
    }
}
class B extends A {
    int f() {
        return 2;
    }
}
"#,
        r#"class A {
    public int f() {
        return 1;
    }
}
class B extends A {
    int f() {
        return 2;
    }
}
"#,
        r#"interface I {
    int f();
}
class C implements I {
    int f() {
        return 1;
    }
}
"#,
        r#"interface I {
    boolean f();
}
class A {
    public int f() {
        return 1;
    }
}
class B extends A implements I {}
"#,
        r#"interface I {
    int f();
}
interface J extends I {
    boolean f();
}
"#,
        r#"interface I {
    int f();
}
interface J {
    boolean f();
}
interface K extends I, J {}
"#,
        r#"class A {
    A() {}
}
class B extends A {
    B() {
        int x = 1;
        super();
    }
}
"#,
        r#"class A {
    A() {}
}
class B extends A {
    B() {}
    void f() {
        super();
    }
}
"#,
        r#"class A {
    A() {
        super();
    }
}
"#,
    ];
    for source in cases {
        assert_has_code(source, "TGL-E2020");
    }
}

#[test]
fn invalid_super_and_constructor_rules_report_e2020_or_e2019() {
    check_ok(
        r#"class A {
    int f() {
        return 1;
    }
}
class B extends A {
    int g() {
        return super.f();
    }
}
"#,
    );
    assert_has_code(
        r#"class A {
    int f() {
        return super.hash();
    }
}
"#,
        "TGL-E2020",
    );
    assert_has_code(
        r#"class A {
    static int f() {
        return super.hash();
    }
}
"#,
        "TGL-E2020",
    );
    assert_has_code(
        r#"class A {
    A(int value) {}
}
class B extends A {}
"#,
        "TGL-E2020",
    );
    assert_has_code(
        r#"class A {
    private A() {}
}
class B extends A {
    B() {
        super();
    }
}
"#,
        "TGL-E2019",
    );
    assert_has_code(
        r#"abstract class A {
    abstract int f();
}
class B extends A {
    int f() {
        return 1;
    }
    int g() {
        return super.f();
    }
}
"#,
        "TGL-E2020",
    );
    assert_eq!(
        program_error_codes(&[
            "package app;\n\npublic class A {\n    A() {}\n}\n",
            "package other;\n\nimport app.A;\n\npublic class B extends A {}\n",
        ]),
        vec!["TGL-E2019".to_owned()]
    );
}

#[test]
fn abstract_and_interface_completeness_reports_e2021() {
    check_ok(
        r#"abstract class A {
    abstract int f();
}
"#,
    );
    check_ok(
        r#"abstract class A {
    abstract int f();
}
abstract class B extends A {}
class C extends B {
    int f() {
        return 1;
    }
}
"#,
    );
    check_ok(
        r#"interface I {
    int f();
}
class A {
    public int f() {
        return 1;
    }
}
class B extends A implements I {}
"#,
    );
    assert_has_code(
        r#"abstract class A {
    abstract int f();
}
class B extends A {}
"#,
        "TGL-E2021",
    );
    assert_has_code(
        r#"interface I {
    int f();
}
class C implements I {}
"#,
        "TGL-E2021",
    );
    assert_has_code(
        r#"interface I {
    int f();
}
interface J extends I {
    int g();
}
class C implements J {
    public int g() {
        return 1;
    }
}
"#,
        "TGL-E2021",
    );
    assert_has_code(
        r#"abstract class A {
    abstract int f();
}
class B extends A {
    int f() {
        return 1;
    }
}
class C extends A {}
"#,
        "TGL-E2021",
    );
    assert_has_code(
        r#"interface I {
    int f();
}
class A {
    int f() {
        return 1;
    }
}
class B extends A implements I {}
"#,
        "TGL-E2020",
    );
}

#[test]
fn interface_member_restrictions_report_e2004() {
    let cases: [&str; 9] = [
        r#"interface I {
    int field;
}
"#,
        r#"interface I {
    private int f();
}
"#,
        r#"interface I {
    protected int f();
}
"#,
        r#"interface I {
    int f() {
        return 1;
    }
}
"#,
        r#"interface I {
    final int f();
}
"#,
        r#"abstract class A {
    abstract int f() {
        return 1;
    }
}
"#,
        r#"abstract class A {
    abstract static int f();
}
"#,
        r#"abstract class A {
    final abstract int f();
}
"#,
        r#"class A {
    abstract int f();
}
"#,
    ];
    for source in cases {
        assert_has_code(source, "TGL-E2004");
    }
}

#[test]
fn protected_members_are_accessible_to_subclasses_across_modules() {
    let unit = check_program_ok(&[
        r#"package app;

public class Base {
    protected int value;

    protected Base(int value) {
        this.value = value;
    }

    protected int helper() {
        return this.value;
    }
}
"#,
        r#"package other;

import app.Base;

public class Derived extends Base {
    public Derived(int value) {
        super(value);
    }

    public int read() {
        return this.value + super.helper();
    }
}
"#,
    ]);
    assert_eq!(unit.types.len(), 2);
    assert_eq!(
        program_error_codes(&[
            "package app;\n\npublic class Base {\n    protected int value;\n    protected Base(int value) {}\n    protected int helper() { return 1; }\n}\n",
            "package other;\n\nimport app.Base;\n\npublic class Other {\n    int read(Base base) {\n        return base.value;\n    }\n}\n",
        ]),
        vec!["TGL-E2019".to_owned()]
    );
    assert_has_code(
        r#"class Base {
    private int secret;
}
class Derived extends Base {
    int read() {
        return this.secret;
    }
}
"#,
        "TGL-E2019",
    );
}

#[test]
fn definite_assignment_accepts_assignment_before_use() {
    let unit = check_ok(
        r#"class A {
    int f() {
        int x;
        x = 5;
        return x;
    }
}
"#,
    );
    assert!(method(&unit, 0, "f").body.is_some());
}

#[test]
fn definite_assignment_joins_branches() {
    check_ok(
        r#"class A {
    int f(boolean c) {
        int x;
        if (c) {
            x = 1;
        } else {
            x = 2;
        }
        return x;
    }
}
"#,
    );
    assert_has_code(
        r#"class A {
    int f(boolean c) {
        int x;
        if (c) {
            x = 1;
        }
        return x;
    }
}
"#,
        "TGL-E2022",
    );
}

#[test]
fn definite_assignment_reports_read_before_initialization() {
    assert_has_code(
        r#"class A {
    int f() {
        int x;
        return x;
    }
}
"#,
        "TGL-E2022",
    );
    assert_has_code(
        r#"class A {
    void f() {
        int x;
        int y = x;
    }
}
"#,
        "TGL-E2022",
    );
}

#[test]
fn move_invalidates_source_until_reinitialization() {
    check_ok(
        r#"class A {
    String f() {
        String s = "x";
        String moved = move s;
        s = "y";
        return s;
    }
}
"#,
    );
    assert_has_code(
        r#"class A {
    String f() {
        String s = "x";
        String moved = move s;
        return s;
    }
}
"#,
        "TGL-E2024",
    );
    assert_has_code(
        r#"class A {
    int f() {
        int x = 1;
        int y = move (x + 1);
    }
}
"#,
        "TGL-E2023",
    );
}

#[test]
fn borrow_declarations_lower_to_alias_locals() {
    let unit = check_ok(
        r#"class Box {
    int value;

    Box(int value) {
        this.value = value;
    }
}

class A {
    int f(Box b) {
        borrow Box view = b;
        return view.value;
    }

    int g(Box b) {
        borrow mut Box edit = b;
        edit.value = 1;
        return edit.value;
    }
}
"#,
    );
    let body = method(&unit, 1, "f").body.as_ref().unwrap();
    let HirStatement::Local {
        local, initializer, ..
    } = &body.statements[0]
    else {
        panic!("expected borrow local");
    };
    assert_eq!(local.borrow, Some(BorrowKind::Shared));
    assert!(matches!(
        initializer.as_ref().unwrap().kind,
        HirExprKind::Local(_)
    ));
    let body = method(&unit, 1, "g").body.as_ref().unwrap();
    let HirStatement::Local { local, .. } = &body.statements[0] else {
        panic!("expected borrow local");
    };
    assert_eq!(local.borrow, Some(BorrowKind::Exclusive));
}

#[test]
fn shared_borrows_allow_multiple_borrows_and_field_reads() {
    check_ok(
        r#"class Box {
    int value;

    Box(int value) {
        this.value = value;
    }
}

class A {
    int f(Box b) {
        int total;
        {
            borrow Box first = b;
            borrow Box second = b;
            total = first.value + second.value;
        }
        b.value = 3;
        return total;
    }
}
"#,
    );
}

#[test]
fn overlapping_borrows_are_rejected() {
    assert_has_code(
        r#"class Box {
    int value;
}

class A {
    void f(Box b) {
        borrow Box view = b;
        borrow mut Box edit = b;
        int read = view.value;
    }
}
"#,
        "TGL-E2025",
    );
    assert_has_code(
        r#"class Box {
    int value;
}

class A {
    void f(Box b) {
        borrow mut Box edit = b;
        borrow Box view = b;
        edit.value = 1;
    }
}
"#,
        "TGL-E2025",
    );
    assert_has_code(
        r#"class Box {
    int value;
}

class A {
    void f(Box b) {
        borrow mut Box first = b;
        borrow mut Box second = b;
        first.value = 1;
    }
}
"#,
        "TGL-E2025",
    );
}

#[test]
fn exclusive_borrows_allow_mutation_and_release_at_scope_end() {
    check_ok(
        r#"class Box {
    int value;

    Box(int value) {
        this.value = value;
    }

    void set(int value) {
        this.value = value;
    }
}

class A {
    int f(Box b) {
        int result;
        {
            borrow mut Box edit = b;
            edit.value = 7;
            edit.set(8);
            result = edit.value;
        }
        {
            borrow Box view = b;
            result = result + view.value;
        }
        b.value = 9;
        return result;
    }
}
"#,
    );
}

#[test]
fn borrow_owner_cannot_be_moved_assigned_or_used_as_value_while_borrowed() {
    assert_has_code(
        r#"class Box {
    int value;
}

class A {
    void f(Box b) {
        borrow Box view = b;
        var moved = move b;
        int read = view.value;
    }
}
"#,
        "TGL-E2025",
    );
    assert_has_code(
        r#"class Box {
    int value;
}

class A {
    void f(Box b) {
        borrow Box view = b;
        b = new Box();
        int read = view.value;
    }
}
"#,
        "TGL-E2025",
    );
    assert_has_code(
        r#"class Box {
    int value;

    void set(int value) {
        this.value = value;
    }
}

class A {
    void f(Box b) {
        borrow Box view = b;
        view.set(1);
    }
}
"#,
        "TGL-E2025",
    );
    assert_has_code(
        r#"class Box {
    int value;
}

class A {
    void f(Box b) {
        borrow Box view = b;
        view.value = 1;
    }
}
"#,
        "TGL-E2025",
    );
}

#[test]
fn invalid_borrow_declarations_and_uses_are_rejected() {
    assert_has_code(
        r#"class Box {
    int value;
}

class A {
    void f(Box b) {
        borrow Box view = b;
        Box copy = view;
    }
}
"#,
        "TGL-E2026",
    );
    assert_has_code(
        r#"class Box {
    int value;
}

class A {
    void f(Box b) {
        borrow Box view = b;
        view = b;
    }
}
"#,
        "TGL-E2026",
    );
    assert_has_code(
        r#"class Box {
    int value;
}

class A {
    void f(Box b) {
        borrow Box view = b;
        borrow Box again = view;
    }
}
"#,
        "TGL-E2026",
    );
    assert_has_code(
        r#"class A {
    void f() {
        int x = 1;
        borrow var view = x;
    }
}
"#,
        "TGL-E2026",
    );
    assert_has_code(
        r#"class Box {
    int value;
}

class A {
    Box make() {
        return new Box();
    }

    void f() {
        borrow Box view = make();
    }
}
"#,
        "TGL-E2026",
    );
}

#[test]
fn borrow_regions_end_at_last_use() {
    check_ok(
        r#"class Box {
    int value;

    Box(int value) {
        this.value = value;
    }

    void set(int value) {
        this.value = value;
    }
}

class A {
    int f(Box b, boolean flag) {
        borrow mut Box edit = b;
        edit.value = 1;
        edit.set(2);
        b.value = 3;
        borrow Box view = b;
        int total = 0;
        while (flag) {
            total = total + view.value;
        }
        b.value = 4;
        return total;
    }
}
"#,
    );
    check_ok(
        r#"class Box {
    int value;
}

class A {
    void f(Box b) {
        borrow Box unused = b;
        b.value = 1;
    }
}
"#,
    );
    check_ok(
        r#"class Box {
    int value;
}

class A {
    void f(Box b, boolean flag) {
        borrow Box view = b;
        while (flag) {
            boolean keep = view.value > 0;
        }
        borrow mut Box edit = b;
        edit.value = 1;
    }
}
"#,
    );
}

#[test]
fn borrows_used_in_loops_stay_live_across_the_loop() {
    assert_has_code(
        r#"class Box {
    int value;
}

class A {
    void f(Box b, boolean flag) {
        borrow mut Box edit = b;
        while (flag) {
            edit.value = 1;
            b.value = 2;
        }
    }
}
"#,
        "TGL-E2025",
    );
}

#[test]
fn no_heap_methods_are_verified_transitively() {
    let unit = check_ok(
        r#"class Box {
    int value;

    Box(int value) {
        this.value = value;
    }
}

class A {
    @NoHeap
    static int read(Box b) {
        borrow Box view = b;
        return view.value;
    }

    @NoHeap
    int readField() {
        return this.value;
    }

    int value;
}
"#,
    );
    assert!(method(&unit, 1, "read").is_no_heap);
    assert!(method(&unit, 1, "readField").is_no_heap);
}

#[test]
fn no_heap_methods_reject_allocation_and_unproven_calls() {
    assert_has_code(
        r#"class Box {
    int value;
}

class A {
    @NoHeap
    static void bad() {
        Box b = new Box();
    }
}
"#,
        "TGL-E2027",
    );
    assert_has_code(
        r#"class Box {
}

class A {
    static void allocates() {
        Box b = new Box();
    }

    @NoHeap
    static void bad() {
        allocates();
    }
}
"#,
        "TGL-E2027",
    );
    assert_has_code(
        r#"class A {
    @NoHeap
    static void bad() {
        System.out.println("x");
    }
}
"#,
        "TGL-E2027",
    );
    check_ok(
        r#"class A {
    @NoHeap
    static void good() {
    }

    static void caller() {
        good();
    }
}
"#,
    );
}

#[test]
fn no_heap_inference_accepts_unannotated_allocation_free_helpers() {
    let unit = check_ok(
        r#"class A {
    int value;

    static int helper(int x) {
        return x + 1;
    }

    static int recursive(int x) {
        if (x <= 0) {
            return 0;
        }
        return recursive(x - 1);
    }

    int instanceHelper() {
        return this.value;
    }

    @NoHeap
    static int use(int x) {
        int a = helper(x);
        return recursive(a);
    }

    @NoHeap
    int useInstance() {
        return instanceHelper();
    }
}
"#,
    );
    assert!(!method(&unit, 0, "helper").is_no_heap);
    assert!(!method(&unit, 0, "recursive").is_no_heap);
    assert!(!method(&unit, 0, "instanceHelper").is_no_heap);
    assert!(method(&unit, 0, "use").is_no_heap);
    assert!(method(&unit, 0, "useInstance").is_no_heap);
}

#[test]
fn no_heap_inference_rejects_transitive_and_virtual_allocations() {
    assert_has_code(
        r#"class Box {
}

class A {
    static void allocates() {
        Box b = new Box();
    }

    static void helper() {
        allocates();
    }

    @NoHeap
    static void bad() {
        helper();
    }
}
"#,
        "TGL-E2027",
    );
    assert_has_code(
        r#"class Box {
}

class Base {
    int value() {
        return 1;
    }
}

class Derived extends Base {
    int value() {
        Box b = new Box();
        return 2;
    }
}

class User {
    @NoHeap
    static int call(Base b) {
        return b.value();
    }
}
"#,
        "TGL-E2027",
    );
    check_ok(
        r#"class Base {
    int value() {
        return 1;
    }
}

class Derived extends Base {
    int value() {
        return 2;
    }
}

class User {
    @NoHeap
    static int call(Base b) {
        return b.value();
    }
}
"#,
    );
    let unit = check_ok(
        r#"interface I {
    int value();
}

class Impl implements I {
    public int value() {
        return 1;
    }
}

class User {
    @NoHeap
    static int call(I i) {
        return i.value();
    }
}
"#,
    );
    assert!(!method(&unit, 0, "value").is_no_heap);
    assert!(!method(&unit, 1, "value").is_no_heap);
    assert!(method(&unit, 2, "call").is_no_heap);
    check_ok(
        r#"class Box {
}

class Base {
    int value() {
        return 1;
    }
}

class Derived extends Base {
    int value() {
        Box b = new Box();
        return 2;
    }
}

class User {
    static int ordinary(Base b) {
        return b.value();
    }
}
"#,
    );
}

#[test]
fn no_heap_inference_accepts_multiple_abstract_and_interface_implementations() {
    let unit = check_ok(
        r#"interface I {
    int value();
}

class A implements I {
    public int value() {
        return 1;
    }
}

class B implements I {
    public int value() {
        return 2;
    }
}

class User {
    @NoHeap
    static int call(I i) {
        return i.value();
    }
}
"#,
    );
    assert!(!method(&unit, 0, "value").is_no_heap);
    assert!(!method(&unit, 1, "value").is_no_heap);
    assert!(!method(&unit, 2, "value").is_no_heap);
    assert!(method(&unit, 3, "call").is_no_heap);

    let unit = check_ok(
        r#"abstract class Base {
    abstract int size();
}

class A extends Base {
    int size() {
        return 1;
    }
}

class B extends A {
    int size() {
        return 2;
    }
}

class User {
    @NoHeap
    static int call(Base b) {
        return b.size();
    }
}
"#,
    );
    assert!(!method(&unit, 0, "size").is_no_heap);
    assert!(!method(&unit, 1, "size").is_no_heap);
    assert!(!method(&unit, 2, "size").is_no_heap);
    assert!(method(&unit, 3, "call").is_no_heap);
}

#[test]
fn no_heap_inference_handles_interface_extension_and_inherited_implementations() {
    let unit = check_ok(
        r#"interface I {
    int value();
}

interface J extends I {
    int value();
}

class A implements J {
    public int value() {
        return 1;
    }
}

class User {
    @NoHeap
    static int callI(I i) {
        return i.value();
    }

    @NoHeap
    static int callJ(J j) {
        return j.value();
    }
}
"#,
    );
    assert!(!method(&unit, 0, "value").is_no_heap);
    assert!(!method(&unit, 1, "value").is_no_heap);
    assert!(!method(&unit, 2, "value").is_no_heap);
    assert!(method(&unit, 3, "callI").is_no_heap);
    assert!(method(&unit, 3, "callJ").is_no_heap);

    let unit = check_ok(
        r#"interface I {
    int value();
}

class Base {
    public int value() {
        return 1;
    }
}

class A extends Base implements I {
}

class User {
    @NoHeap
    static int call(I i) {
        return i.value();
    }
}
"#,
    );
    assert!(!method(&unit, 0, "value").is_no_heap);
    assert!(!method(&unit, 1, "value").is_no_heap);
    assert!(method(&unit, 3, "call").is_no_heap);

    let unit = check_ok(
        r#"abstract class Base {
    abstract int size();
}

class Mid extends Base {
    int size() {
        return 1;
    }
}

class Leaf extends Mid {
}

class User {
    @NoHeap
    static int call(Base b) {
        return b.size();
    }
}
"#,
    );
    assert!(!method(&unit, 0, "size").is_no_heap);
    assert!(!method(&unit, 1, "size").is_no_heap);
    assert!(method(&unit, 3, "call").is_no_heap);
}

#[test]
fn no_heap_inference_rejects_allocating_abstract_and_interface_implementations() {
    assert_has_code(
        r#"class Box {
}

interface I {
    int value();
}

class A implements I {
    public int value() {
        Box b = new Box();
        return 1;
    }
}

class User {
    @NoHeap
    static int call(I i) {
        return i.value();
    }
}
"#,
        "TGL-E2027",
    );
    assert_has_code(
        r#"class Box {
}

interface I {
    int value();
}

class A implements I {
    public int value() {
        return 1;
    }
}

class B implements I {
    public int value() {
        Box b = new Box();
        return 2;
    }
}

class User {
    @NoHeap
    static int call(I i) {
        return i.value();
    }
}
"#,
        "TGL-E2027",
    );
    assert_has_code(
        r#"class Box {
}

interface I {
    int value();
}

class Base {
    public int value() {
        Box b = new Box();
        return 1;
    }
}

class A extends Base implements I {
}

class User {
    @NoHeap
    static int call(I i) {
        return i.value();
    }
}
"#,
        "TGL-E2027",
    );
    assert_has_code(
        r#"class Box {
}

abstract class Base {
    abstract int size();
}

class Mid extends Base {
    int size() {
        Box b = new Box();
        return 1;
    }
}

class Leaf extends Mid {
}

class User {
    @NoHeap
    static int call(Base b) {
        return b.size();
    }
}
"#,
        "TGL-E2027",
    );
}

#[test]
fn no_heap_inference_accepts_pure_abstract_and_interface_recursion_cycles() {
    let unit = check_ok(
        r#"interface I {
    int value();
}

class A implements I {
    public int value() {
        return recurse(this);
    }

    int recurse(I i) {
        return i.value();
    }
}

class User {
    @NoHeap
    static int call(I i) {
        return i.value();
    }
}
"#,
    );
    assert!(!method(&unit, 0, "value").is_no_heap);
    assert!(!method(&unit, 1, "value").is_no_heap);
    assert!(!method(&unit, 1, "recurse").is_no_heap);
    assert!(method(&unit, 2, "call").is_no_heap);

    let unit = check_ok(
        r#"abstract class Base {
    abstract int size();
}

class A extends Base {
    int size() {
        return recurse(this);
    }

    int recurse(Base b) {
        return b.size();
    }
}

class User {
    @NoHeap
    static int call(Base b) {
        return b.size();
    }
}
"#,
    );
    assert!(!method(&unit, 0, "size").is_no_heap);
    assert!(!method(&unit, 1, "size").is_no_heap);
    assert!(!method(&unit, 1, "recurse").is_no_heap);
    assert!(method(&unit, 2, "call").is_no_heap);
}

#[test]
fn no_heap_inference_leaves_declarations_without_concrete_implementations_unproven() {
    let unit = check_ok(
        r#"interface I {
    int value();
}

abstract class Base {
    abstract int size();
}
"#,
    );
    assert!(!method(&unit, 0, "value").is_no_heap);
    assert!(!method(&unit, 1, "size").is_no_heap);
    assert_has_code(
        r#"interface I {
    int value();
}

class User {
    @NoHeap
    static int call(I i) {
        return i.value();
    }
}
"#,
        "TGL-E2027",
    );
    assert_has_code(
        r#"abstract class Base {
    abstract int size();
}

class User {
    @NoHeap
    static int call(Base b) {
        return b.size();
    }
}
"#,
        "TGL-E2027",
    );
    let unit = check_ok(
        r#"interface I {
    @NoHeap
    int value();
}

abstract class Base {
    @NoHeap
    abstract int size();
}

class User {
    @NoHeap
    static int callI(I i) {
        return i.value();
    }

    @NoHeap
    static int callBase(Base b) {
        return b.size();
    }
}
"#,
    );
    assert!(method(&unit, 0, "value").is_no_heap);
    assert!(method(&unit, 1, "size").is_no_heap);
    assert!(method(&unit, 2, "callI").is_no_heap);
    assert!(method(&unit, 2, "callBase").is_no_heap);
}

#[test]
fn no_heap_contract_is_preserved_by_overrides() {
    check_ok(
        r#"class Base {
    @NoHeap
    int value() {
        return 1;
    }
}

class Derived extends Base {
    @NoHeap
    int value() {
        return 2;
    }
}
"#,
    );
    assert_has_code(
        r#"class Base {
    @NoHeap
    int value() {
        return 1;
    }
}

class Derived extends Base {
    int value() {
        return 2;
    }
}
"#,
        "TGL-E2027",
    );
}

#[test]
fn no_heap_contracts_are_accepted_on_abstract_and_interface_methods() {
    let unit = check_ok(
        r#"interface I {
    @NoHeap
    int value();
}

abstract class Base {
    @NoHeap
    abstract int size();
}
"#,
    );
    assert!(method(&unit, 0, "value").is_no_heap);
    assert!(method(&unit, 1, "size").is_no_heap);
}

#[test]
fn no_heap_contracts_must_be_preserved_by_implementations() {
    check_ok(
        r#"interface I {
    @NoHeap
    int value();
}

class A implements I {
    @NoHeap
    public int value() {
        return 1;
    }
}
"#,
    );
    assert_has_code(
        r#"interface I {
    @NoHeap
    int value();
}

class A implements I {
    public int value() {
        return 1;
    }
}
"#,
        "TGL-E2027",
    );
    check_ok(
        r#"abstract class Base {
    @NoHeap
    abstract int size();
}

class A extends Base {
    @NoHeap
    int size() {
        return 2;
    }
}
"#,
    );
    assert_has_code(
        r#"abstract class Base {
    @NoHeap
    abstract int size();
}

class A extends Base {
    int size() {
        return 2;
    }
}
"#,
        "TGL-E2027",
    );
    assert_has_code(
        r#"interface I {
    @NoHeap
    int value();
}

class Base {
    public int value() {
        return 1;
    }
}

class A extends Base implements I {
}
"#,
        "TGL-E2027",
    );
    check_ok(
        r#"interface I {
    @NoHeap
    int value();
}

class Base {
    @NoHeap
    public int value() {
        return 1;
    }
}

class A extends Base implements I {
}
"#,
    );
}

#[test]
fn no_heap_contracts_are_preserved_across_interface_extension() {
    check_ok(
        r#"interface I {
    @NoHeap
    int value();
}

interface J extends I {
    @NoHeap
    int value();
}
"#,
    );
    assert_has_code(
        r#"interface I {
    @NoHeap
    int value();
}

interface J extends I {
    int value();
}
"#,
        "TGL-E2027",
    );
}

#[test]
fn no_heap_contracts_govern_calls_through_abstract_and_interface_types() {
    check_ok(
        r#"interface I {
    @NoHeap
    int value();
}

abstract class Base {
    @NoHeap
    abstract int size();
}

class A {
    @NoHeap
    static int useInterface(I i) {
        return i.value();
    }

    @NoHeap
    static int useAbstract(Base b) {
        return b.size();
    }
}
"#,
    );
    assert_has_code(
        r#"interface I {
    int value();
}

class A {
    @NoHeap
    static int useInterface(I i) {
        return i.value();
    }
}
"#,
        "TGL-E2027",
    );
}

#[test]
fn unknown_annotations_remain_rejected() {
    assert_has_code(
        r#"class A {
    @Override
    void f() {
    }
}
"#,
        "TGL-E2002",
    );
}

#[test]
fn unsafe_blocks_and_calls_require_a_boundary() {
    check_ok(
        r#"class A {
    @Unsafe
    static int raw() {
        return 1;
    }

    int safeCaller() {
        unsafe {
            return A.raw();
        }
    }

    @Unsafe
    int unsafeCaller() {
        return A.raw();
    }
}
"#,
    );
    assert_has_code(
        r#"class A {
    @Unsafe
    static int raw() {
        return 1;
    }

    int caller() {
        return A.raw();
    }
}
"#,
        "TGL-E2028",
    );
}

#[test]
fn unsafe_blocks_in_safe_methods_are_accepted_without_special_ops() {
    check_ok(
        r#"class A {
    int f() {
        unsafe {
            int x = 1;
            return x;
        }
    }
}
"#,
    );
}

#[test]
fn unsafe_annotation_is_lowered_to_hir() {
    let unit = check_ok(
        r#"class A {
    @Unsafe
    int raw() {
        unsafe {
            return 1;
        }
    }

    @NoHeap
    int fast() {
        return 1;
    }
}
"#,
    );
    let raw = method(&unit, 0, "raw");
    assert!(raw.is_unsafe);
    assert!(!raw.is_no_heap);
    let body = raw.body.as_ref().unwrap();
    assert!(matches!(
        body.statements.as_slice(),
        [HirStatement::Unsafe { .. }]
    ));
    let fast = method(&unit, 0, "fast");
    assert!(!fast.is_unsafe);
    assert!(fast.is_no_heap);
}

#[test]
fn unsafe_contract_is_preserved_across_overrides() {
    check_ok(
        r#"class Base {
    @Unsafe
    int read() {
        return 1;
    }
}

class Sub extends Base {
    @Unsafe
    int read() {
        return 2;
    }
}
"#,
    );
    assert_has_code(
        r#"class Base {
    @Unsafe
    int read() {
        return 1;
    }
}

class Sub extends Base {
    int read() {
        return 2;
    }
}
"#,
        "TGL-E2028",
    );
    assert_has_code(
        r#"class Base {
    int read() {
        return 1;
    }
}

class Sub extends Base {
    @Unsafe
    int read() {
        return 2;
    }
}
"#,
        "TGL-E2028",
    );
}

#[test]
fn unsafe_contract_is_preserved_on_interface_implementations_and_extension() {
    check_ok(
        r#"interface I {
    @Unsafe
    int read();
}

interface J extends I {
    @Unsafe
    int read();
}

class A implements I {
    @Unsafe
    public int read() {
        return 1;
    }
}
"#,
    );
    assert_has_code(
        r#"interface I {
    @Unsafe
    int read();
}

class A implements I {
    public int read() {
        return 1;
    }
}
"#,
        "TGL-E2028",
    );
    assert_has_code(
        r#"interface I {
    @Unsafe
    int read();
}

interface J extends I {
    int read();
}
"#,
        "TGL-E2028",
    );
}

#[test]
fn unsafe_contract_governs_calls_through_interface_types() {
    check_ok(
        r#"interface I {
    @Unsafe
    int read();
}

class A {
    int g(I i) {
        unsafe {
            return i.read();
        }
    }
}
"#,
    );
    assert_has_code(
        r#"interface I {
    @Unsafe
    int read();
}

class A {
    int g(I i) {
        return i.read();
    }
}
"#,
        "TGL-E2028",
    );
}

#[test]
fn invalid_unsafe_annotations_are_reported() {
    assert_has_code(
        r#"class A {
    @NoHeap
    @Unsafe
    static int f() {
        return 1;
    }
}
"#,
        "TGL-E2028",
    );
    assert_has_code(
        r#"class A {
    @Unsafe
    @Unsafe
    int f() {
        return 1;
    }
}
"#,
        "TGL-E2003",
    );
    assert_has_code(
        r#"@Unsafe
class A {
}
"#,
        "TGL-E2002",
    );
    assert_has_code(
        r#"class A {
    @Unsafe
    A() {
    }
}
"#,
        "TGL-E2002",
    );
}

#[test]
fn unsafe_contract_governs_abstract_declarations() {
    check_ok(
        r#"abstract class Base {
    @Unsafe
    abstract int read();
}

class Sub extends Base {
    @Unsafe
    int read() {
        return 1;
    }
}

class A {
    int g(Base b) {
        unsafe {
            return b.read();
        }
    }
}
"#,
    );
    assert_has_code(
        r#"abstract class Base {
    @Unsafe
    abstract int read();
}

class A {
    int g(Base b) {
        return b.read();
    }
}
"#,
        "TGL-E2028",
    );
    assert_has_code(
        r#"abstract class Base {
    @Unsafe
    abstract int read();
}

class Sub extends Base {
    int read() {
        return 1;
    }
}
"#,
        "TGL-E2028",
    );
}

#[test]
fn explicit_storage_modifiers_are_recorded_in_hir() {
    let unit = check_ok(
        r#"class Box {
    int value;

    Box(int value) {
        this.value = value;
    }
}

class Main {
    public static void main(String[] args) {
        stack Box a = new Box(1);
        heap final Box b = new Box(2);
        inline var c = new Box(3);
        System.out.println(a.value + b.value + c.value);
    }
}
"#,
    );
    let main = method(&unit, 1, "main");
    let body = main.body.as_ref().expect("main body");
    let locals: Vec<_> = body
        .statements
        .iter()
        .filter_map(|statement| match statement {
            HirStatement::Local { local, .. } => Some(local),
            _ => None,
        })
        .collect();
    assert_eq!(locals.len(), 3);
    assert_eq!(locals[0].storage, Some(StorageClass::Stack));
    assert!(!locals[0].is_final);
    assert_eq!(locals[1].storage, Some(StorageClass::Heap));
    assert!(locals[1].is_final);
    assert_eq!(locals[2].storage, Some(StorageClass::Inline));
}

#[test]
fn invalid_storage_declarations_are_reported() {
    assert_has_code(
        r#"class A {
    void f() {
        stack int x = 1;
    }
}
"#,
        "TGL-E2029",
    );
    assert_has_code(
        r#"class Box {
    Box() {
    }
}

class A {
    void f() {
        heap Box b = null;
    }
}
"#,
        "TGL-E2029",
    );
    assert_has_code(
        r#"class Box {
    Box() {
    }
}

class A {
    void f() {
        inline Box b;
    }
}
"#,
        "TGL-E2029",
    );
}

#[test]
fn destructor_declarations_are_lowered_to_hir() {
    let unit = check_ok(
        r#"class Resource {
    void drop() {
        int x = 1;
    }
}
"#,
    );
    let drop = method(&unit, 0, "drop");
    assert!(drop.is_destructor);
    assert!(!drop.is_static);
    assert!(drop.body.is_some());
}

#[test]
fn invalid_destructor_declarations_are_reported() {
    assert_has_code(
        r#"class A {
    static void drop() {
    }
}
"#,
        "TGL-E2031",
    );
    assert_has_code(
        r#"class A {
    void drop(int x) {
    }
}
"#,
        "TGL-E2031",
    );
    assert_has_code(
        r#"class A {
    int drop() {
        return 1;
    }
}
"#,
        "TGL-E2031",
    );
    assert_has_code(
        r#"interface I {
    void drop();
}
"#,
        "TGL-E2031",
    );
    assert_has_code(
        r#"abstract class A {
    abstract void drop();
}
"#,
        "TGL-E2031",
    );
    assert_has_code(
        r#"class A {
    @Unsafe
    void drop() {
    }
}
"#,
        "TGL-E2031",
    );
}

#[test]
fn destructors_cannot_be_called_directly() {
    assert_has_code(
        r#"class A {
    void drop() {
    }

    void f() {
        A a = new A();
        a.drop();
    }
}
"#,
        "TGL-E2031",
    );
}

#[test]
fn shared_and_weak_bindings_are_recorded_in_hir() {
    let unit = check_ok(
        r#"class Box {
    int value;

    Box(int value) {
        this.value = value;
    }
}

class Main {
    public static void main(String[] args) {
        shared Box first = new Box(1);
        shared Box second = first;
        weak Box observer = first;
        first.value = 5;
        boolean alive = observer.upgrade() != null;
        first = new Box(2);
        System.out.println(first.value + second.value);
    }
}
"#,
    );
    let main = method(&unit, 1, "main");
    let body = main.body.as_ref().expect("main body");
    let ownerships: Vec<_> = body
        .statements
        .iter()
        .filter_map(|statement| match statement {
            HirStatement::Local { local, .. } => Some(local.ownership),
            _ => None,
        })
        .collect();
    assert_eq!(
        ownerships,
        vec![
            Some(OwnershipKind::Shared),
            Some(OwnershipKind::Shared),
            Some(OwnershipKind::Weak),
            None,
        ]
    );
}

#[test]
fn invalid_shared_and_weak_declarations_are_reported() {
    assert_has_code(
        r#"class A {
    void f() {
        shared int x = 1;
    }
}
"#,
        "TGL-E2032",
    );
    assert_has_code(
        r#"class Box {
    Box() {
    }
}

class A {
    void f() {
        shared Box b;
    }
}
"#,
        "TGL-E2032",
    );
    assert_has_code(
        r#"class Box {
    Box() {
    }
}

class A {
    void f() {
        shared Box? b = new Box();
    }
}
"#,
        "TGL-E2032",
    );
    assert_has_code(
        r#"class Box {
    Box() {
    }
}

class A {
    void f() {
        Box plain = new Box();
        shared Box b = plain;
    }
}
"#,
        "TGL-E2032",
    );
    assert_has_code(
        r#"class Resource {
    void drop() {
    }
}

class A {
    void f() {
        shared Resource r = new Resource();
    }
}
"#,
        "TGL-E2032",
    );
    assert_has_code(
        r#"class Box {
    Box() {
    }
}

class A {
    void f() {
        shared stack Box b = new Box();
    }
}
"#,
        "TGL-E2032",
    );
    assert_has_code(
        r#"class Box {
    Box() {
    }
}

class A {
    void f() {
        Box plain = new Box();
        weak Box w = plain;
    }
}
"#,
        "TGL-E2032",
    );
    assert_has_code(
        r#"class Box {
    Box() {
    }
}

class A {
    void f() {
        weak Box w = new Box();
    }
}
"#,
        "TGL-E2032",
    );
    assert_has_code(
        r#"interface Shape {
}

class A {
    void f() {
        shared Shape s = new Shape();
    }
}
"#,
        "TGL-E2032",
    );
}

#[test]
fn shared_and_weak_bindings_reject_unsupported_use() {
    assert_has_code(
        r#"class Box {
    Box() {
    }
}

class A {
    void f() {
        shared Box b = new Box();
        Box copy = b;
    }
}
"#,
        "TGL-E2033",
    );
    assert_has_code(
        r#"class Box {
    Box() {
    }

    int get() {
        return 1;
    }
}

class A {
    void f() {
        shared Box b = new Box();
        int x = b.get();
    }
}
"#,
        "TGL-E2033",
    );
    assert_has_code(
        r#"class Box {
    Box() {
    }
}

class A {
    void f() {
        shared Box b = new Box();
        borrow Box view = b;
    }
}
"#,
        "TGL-E2033",
    );
    assert_has_code(
        r#"class Box {
    int value;

    Box() {
    }
}

class A {
    void f() {
        shared Box b = new Box();
        weak Box w = b;
        int x = w.value;
    }
}
"#,
        "TGL-E2033",
    );
    assert_has_code(
        r#"class Box {
    Box() {
    }
}

class A {
    void f() {
        shared Box b = new Box();
        weak Box w = b;
        w = b;
    }
}
"#,
        "TGL-E2033",
    );
    assert_has_code(
        r#"class Box {
    Box() {
    }
}

class A {
    void f() {
        shared Box b = new Box();
        Box plain = new Box();
        b = plain;
    }
}
"#,
        "TGL-E2032",
    );
    assert_has_code(
        r#"class Box {
    Box() {
    }
}

class A {
    void f() {
        shared Box b = new Box();
        weak Box w = b;
        Box copy = w.upgrade();
    }
}
"#,
        "TGL-E2033",
    );
    assert_has_code(
        r#"class Box {
    Box() {
    }
}

class A {
    static void consume(Box b) {
    }

    void f() {
        shared Box b = new Box();
        weak Box w = b;
        A.consume(w.upgrade());
    }
}
"#,
        "TGL-E2033",
    );
}

const POINTER_AND_EXTERN_PROGRAM: &str = r#"class Native {
    @Extern("tegal_add")
    static int add(int left, int right);

    @Extern("tegal_read")
    static ptr<const int> read(ptr<const int> input);

    @Unsafe
    static int helper(int value) {
        return Native.add(value, 1);
    }
}

class Main {
    static int bump(int value) {
        int result = value;
        unsafe {
            ptr<int> writable = &mut result;
            ptr<const int> readonly = &result;
            *writable = *readonly + 1;
            ptr<int> null_pointer = null;
            if (readonly != null && writable == writable) {
                null_pointer = &mut result;
            }
            int sum = Native.add(*writable, 1);
            ptr<const int> fetched = Native.read(readonly);
            if (fetched != null) {
                System.out.println(*fetched + sum);
            }
        }
        return result;
    }
}
"#;

#[test]
fn pointer_program_type_checks_and_records_extern_declarations() {
    let unit = check_ok(POINTER_AND_EXTERN_PROGRAM);
    let add = method(&unit, 0, "add");
    assert!(add.is_static);
    assert!(add.is_unsafe);
    assert_eq!(add.extern_symbol.as_deref(), Some("tegal_add"));
    assert!(add.body.is_none());
    assert_eq!(add.return_type.to_string(), "int");
    let read = method(&unit, 0, "read");
    assert_eq!(read.return_type.to_string(), "ptr<const int>");
    assert_eq!(read.parameters[0].ty.to_string(), "ptr<const int>");
    let helper = method(&unit, 0, "helper");
    assert!(helper.is_unsafe);
    assert_eq!(helper.extern_symbol, None);

    let bump = method(&unit, 1, "bump");
    let body = bump.body.as_ref().expect("bump body");
    let HirStatement::Unsafe {
        block: unsafe_block,
        ..
    } = &body.statements[1]
    else {
        panic!("expected unsafe block");
    };
    let HirStatement::Local { initializer, .. } = &unsafe_block.statements[1] else {
        panic!("expected pointer local declaration");
    };
    let initializer = initializer.as_ref().expect("pointer initializer");
    assert_eq!(initializer.ty.to_string(), "ptr<const int>");
}

#[test]
fn pointer_operations_require_unsafe_and_respect_constness() {
    assert_has_code(
        r#"class A {
    int f() {
        int x = 1;
        ptr<int> p = &mut x;
        return *p;
    }
}
"#,
        "TGL-E2028",
    );
    assert_has_code(
        r#"class A {
    int f(ptr<int> p) {
        return *p;
    }
}
"#,
        "TGL-E2028",
    );
    check_ok(
        r#"class A {
    void f(ptr<int> p) {
        unsafe {
            *p = 1;
        }
    }
}
"#,
    );
    assert_has_code(
        r#"class A {
    void f(ptr<int> p) {
        unsafe {
            p;
        }
        int x = *p;
    }
}
"#,
        "TGL-E2028",
    );
    assert_has_code(
        r#"class A {
    int f(ptr<const int> p) {
        unsafe {
            *p = 1;
            return *p;
        }
    }
}
"#,
        "TGL-E2034",
    );
    assert_has_code(
        r#"class A {
    int f() {
        int x = 1;
        unsafe {
            ptr<int> p = &(x + 1);
            return *p;
        }
    }
}
"#,
        "TGL-E2034",
    );
    assert_has_code(
        r#"class A {
    int field;

    int f() {
        unsafe {
            ptr<int> p = &field;
            return *p;
        }
    }
}
"#,
        "TGL-E2034",
    );
    assert_has_code(
        r#"class A {
    int f() {
        int x = 1;
        unsafe {
            int y = *x;
            return y;
        }
    }
}
"#,
        "TGL-E2034",
    );
    assert_has_code(
        r#"class A {
    int f() {
        final int x = 1;
        unsafe {
            ptr<int> p = &mut x;
            return *p;
        }
    }
}
"#,
        "TGL-E2008",
    );
}

#[test]
fn pointer_type_rules_are_enforced() {
    for source in [
        r#"class A {
    void f() {
        ptr<int>? p;
    }
}
"#,
        r#"class A {
    void f() {
        ptr<int?> p;
    }
}
"#,
        r#"class A {
    void f() {
        ptr<int>[] p;
    }
}
"#,
    ] {
        assert_has_code(source, "TGL-E2005");
    }
    assert_has_code(
        r#"class A {
    void f() {
        int x = 1;
        unsafe {
            ptr<int> writable = &mut x;
            ptr<const int> readonly = writable;
            ptr<int> restored = readonly;
        }
    }
}
"#,
        "TGL-E2006",
    );
    assert_has_code(
        r#"class A {
    void f() {
        int x = 1;
        unsafe {
            ptr<int> p = &mut x;
            System.out.println(p);
        }
    }
}
"#,
        "TGL-E2006",
    );
    assert_has_code(
        r#"class A {
    void f() {
        int x = 1;
        unsafe {
            ptr<int> p = &mut x;
            int y = p;
        }
    }
}
"#,
        "TGL-E2006",
    );
}

#[test]
fn void_pointer_rules_are_enforced() {
    check_ok(
        r#"class Native {
    @Extern("tegal_void_identity")
    static ptr<void> identity(ptr<void> handle);

    @Extern("tegal_void_size")
    static usize size(ptr<const void> handle);

    @Extern("tegal_void_global")
    static ptr<void> global;
}

class Main {
    static ptr<void> passthrough(ptr<void> handle) {
        if (handle == null) {
            return null;
        }
        return handle;
    }

    static usize roundtrip(ptr<int> typed) {
        unsafe {
            ptr<void> opaque = typed as ptr<void>;
            ptr<const void> readonly = opaque;
            ptr<int> restored = opaque as ptr<int>;
            *restored = 7;
            ptr<void> fromInteger = opaque as usize as ptr<void>;
            usize raw = fromInteger as usize;
            if (opaque < fromInteger && opaque != fromInteger) {
                return raw + Native.size(readonly);
            }
            ptr<void> copy = Native.identity(opaque);
            Native.global = copy;
            ptr<void> loaded = Native.global;
            return loaded as usize;
        }
    }
}
"#,
    );
    for source in [
        r#"class Main {
    static int f(ptr<void> p) {
        unsafe {
            return *p;
        }
    }
}
"#,
        r#"class Main {
    static void f(ptr<void> p) {
        unsafe {
            *p = 1;
        }
    }
}
"#,
        r#"class Main {
    static ptr<const void> f(ptr<void> p) {
        unsafe {
            return &*p;
        }
    }
}
"#,
        r#"class Main {
    static ptr<void> f(ptr<void> p) {
        unsafe {
            return &mut *p;
        }
    }
}
"#,
        r#"class Main {
    static int f(ptr<void> p) {
        unsafe {
            return p[0];
        }
    }
}
"#,
        r#"class Main {
    static void f(ptr<void> p) {
        unsafe {
            p[0] = 1;
        }
    }
}
"#,
        r#"class Main {
    static ptr<const int> f(ptr<void> p) {
        unsafe {
            return &p[0];
        }
    }
}
"#,
        r#"class Main {
    static ptr<int> f(ptr<void> p) {
        unsafe {
            return &mut p[0];
        }
    }
}
"#,
        r#"class Main {
    static ptr<void> f(ptr<void> p) {
        unsafe {
            return p + 1;
        }
    }
}
"#,
        r#"class Main {
    static ptr<void> f(ptr<void> p) {
        unsafe {
            return 1 + p;
        }
    }
}
"#,
        r#"class Main {
    static ptr<void> f(ptr<void> p) {
        unsafe {
            return p - 1;
        }
    }
}
"#,
        r#"class Main {
    static isize f(ptr<void> p, ptr<void> q) {
        unsafe {
            return p - q;
        }
    }
}
"#,
        r#"class Main {
    static ptr<void> f(ptr<void> p) {
        unsafe {
            p += 1;
            return p;
        }
    }
}
"#,
        r#"class Main {
    static ptr<void> f(ptr<void> p) {
        unsafe {
            p -= 1;
            return p;
        }
    }
}
"#,
    ] {
        assert_has_code(source, "TGL-E2034");
    }
    for source in [
        r#"class Main {
    static ptr<void> f(ptr<int> p) {
        return p;
    }
}
"#,
        r#"class Main {
    static ptr<int> f(ptr<void> p) {
        return p;
    }
}
"#,
        r#"class Main {
    static void f() {
        int value = 1;
        unsafe {
            ptr<int> typed = &mut value;
            ptr<void> opaque = typed;
        }
    }
}
"#,
        r#"class Main {
    static void f() {
        int value = 1;
        unsafe {
            ptr<int> typed = &mut value;
            ptr<void> opaque = typed as ptr<void>;
            ptr<int> restored = opaque;
        }
    }
}
"#,
    ] {
        assert_has_code(source, "TGL-E2006");
    }
    assert_has_code(
        r#"class Main {
    static usize f(ptr<void> p) {
        return p as usize;
    }
}
"#,
        "TGL-E2028",
    );
}

#[test]
fn extern_declarations_are_validated() {
    assert_has_code(
        r#"class Native {
    @Extern
    static int add(int left, int right);
}
"#,
        "TGL-E2034",
    );
    assert_has_code(
        r#"class Native {
    @Extern("9bad")
    static int add(int left, int right);
}
"#,
        "TGL-E2034",
    );
    assert_has_code(
        r#"class Native {
    @Extern("tegal_add")
    static int add(int left, int right) {
        return left + right;
    }
}
"#,
        "TGL-E2034",
    );
    assert_has_code(
        r#"class Native {
    @Extern("tegal_add")
    int add(int value);
}
"#,
        "TGL-E2034",
    );
    assert_has_code(
        r#"interface Native {
    @Extern("tegal_add")
    int add(int value);
}
"#,
        "TGL-E2034",
    );
    assert_has_code(
        r#"class Native {
    @Extern("tegal_flag")
    static boolean flag();
}
"#,
        "TGL-E2034",
    );
    assert_has_code(
        r#"class Native {
    @Extern("tegal_len")
    static int len(String text);
}
"#,
        "TGL-E2034",
    );
    assert_has_code(
        r#"class Native {
    @Extern("tegal_char")
    static int code(char value);
}
"#,
        "TGL-E2034",
    );
    assert_has_code(
        r#"class Native {
    @NoHeap
    @Extern("tegal_add")
    static int add(int left, int right);
}
"#,
        "TGL-E2028",
    );
    assert_has_code(
        r#"class Native {
    @Extern("tegal_add")
    @Extern("tegal_add_two")
    static int add(int left, int right);
}
"#,
        "TGL-E2003",
    );
    assert_has_code(
        r#"class Native {
    @Unsafe("bad")
    static int raw() {
        return 0;
    }
}
"#,
        "TGL-E2034",
    );
}

#[test]
fn extern_calls_require_an_unsafe_context() {
    assert_has_code(
        r#"class Native {
    @Extern("tegal_add")
    static int add(int left, int right);
}

class Main {
    static int f() {
        return Native.add(1, 2);
    }
}
"#,
        "TGL-E2028",
    );
    assert_has_code(
        r#"class Native {
    @Extern("tegal_add")
    static int add(int left, int right);
}

class Main {
    @NoHeap
    static int f() {
        return Native.add(1, 2);
    }
}
"#,
        "TGL-E2028",
    );
}

#[test]
fn no_heap_methods_cannot_call_extern_methods_directly_or_indirectly() {
    let direct = error_codes(
        r#"class Native {
    @Extern("tegal_add")
    static int add(int left, int right);
}

class Main {
    @NoHeap
    static int f() {
        return Native.add(1, 2);
    }
}
"#,
    );
    assert!(
        direct.iter().any(|code| code == "TGL-E2027"),
        "expected @NoHeap rejection for a direct @Extern call in {direct:?}"
    );
    assert!(
        direct.iter().any(|code| code == "TGL-E2028"),
        "expected an unsafe-boundary rejection for a direct @Extern call in {direct:?}"
    );
    assert_has_code(
        r#"class Native {
    @Extern("tegal_add")
    static int add(int left, int right);
}

class Main {
    @NoHeap
    static int f() {
        unsafe {
            return Native.add(1, 2);
        }
    }
}
"#,
        "TGL-E2027",
    );

    let indirect = error_codes(
        r#"class Native {
    @Extern("tegal_add")
    static int add(int left, int right);
}

class Main {
    static int bridge() {
        unsafe {
            return Native.add(1, 2);
        }
    }

    @NoHeap
    static int f() {
        return bridge();
    }
}
"#,
    );
    assert!(
        indirect.iter().any(|code| code == "TGL-E2027"),
        "expected @NoHeap rejection for an indirect @Extern call in {indirect:?}"
    );
    assert!(
        !indirect.iter().any(|code| code == "TGL-E2028"),
        "indirect path should be rejected by @NoHeap proof, not the outer call boundary: {indirect:?}"
    );
    assert_has_code(
        r#"class Native {
    @Extern("tegal_add")
    static int add(int left, int right);
}

class Main {
    @Unsafe
    static int bridge() {
        return Native.add(1, 2);
    }

    @NoHeap
    static int f() {
        return bridge();
    }
}
"#,
        "TGL-E2027",
    );
}

#[test]
fn address_of_local_respects_definite_assignment_move_and_borrow_rules() {
    for source in [
        r#"class A {
    void f() {
        int x;
        unsafe {
            ptr<const int> p = &x;
        }
    }
}
"#,
        r#"class A {
    void f() {
        int x;
        unsafe {
            ptr<int> p = &mut x;
        }
    }
}
"#,
    ] {
        assert_has_code(source, "TGL-E2022");
    }
    for source in [
        r#"class A {
    void f() {
        int x = 1;
        int y = move x;
        unsafe {
            ptr<const int> p = &x;
        }
    }
}
"#,
        r#"class A {
    void f() {
        int x = 1;
        int y = move x;
        unsafe {
            ptr<int> p = &mut x;
        }
    }
}
"#,
    ] {
        assert_has_code(source, "TGL-E2024");
    }
    for source in [
        r#"class Box {
    int value;

    Box() {
        this.value = 1;
    }
}

class A {
    void f() {
        Box owner = new Box();
        borrow Box view = owner;
        unsafe {
            ptr<const Box> p = &owner;
            int v = view.value;
        }
    }
}
"#,
        r#"class Box {
    int value;

    Box() {
        this.value = 1;
    }
}

class A {
    void f() {
        Box owner = new Box();
        borrow Box view = owner;
        unsafe {
            ptr<Box> p = &mut owner;
            int v = view.value;
        }
    }
}
"#,
        r#"class Box {
    int value;

    Box() {
        this.value = 1;
    }
}

class A {
    void f() {
        Box owner = new Box();
        borrow mut Box edit = owner;
        unsafe {
            ptr<const Box> p = &owner;
            int v = edit.value;
        }
    }
}
"#,
        r#"class Box {
    int value;

    Box() {
        this.value = 1;
    }
}

class A {
    void f() {
        Box owner = new Box();
        borrow mut Box edit = owner;
        unsafe {
            ptr<Box> p = &mut owner;
            int v = edit.value;
        }
    }
}
"#,
    ] {
        assert_has_code(source, "TGL-E2025");
    }
    for source in [
        r#"class Box {
    int value;

    Box() {
        this.value = 1;
    }
}

class A {
    void f() {
        Box owner = new Box();
        borrow Box view = owner;
        unsafe {
            ptr<const Box> p = &view;
        }
    }
}
"#,
        r#"class Box {
    int value;

    Box() {
        this.value = 1;
    }
}

class A {
    void f() {
        Box owner = new Box();
        borrow Box view = owner;
        unsafe {
            ptr<Box> p = &mut view;
        }
    }
}
"#,
    ] {
        assert_has_code(source, "TGL-E2034");
    }
    check_ok(
        r#"class A {
    static int f() {
        int x = 1;
        int y = move x;
        x = 2;
        unsafe {
            ptr<int> p = &mut x;
            return *p;
        }
    }
}
"#,
    );
}

#[test]
fn integer_and_pointer_casts_lower_to_hir_and_validate_operand_types() {
    let unit = check_ok(
        r#"class A {
    long widen(int value) {
        return value as long;
    }

    int narrow(long value) {
        return value as int;
    }

    int chain(int value) {
        return (value as u8) as int;
    }

    ptr<u8> bytes(ptr<int> pointer) {
        unsafe {
            return pointer as ptr<u8>;
        }
    }

    ptr<int> restore(ptr<const int> pointer) {
        unsafe {
            return pointer as ptr<int>;
        }
    }

    usize address(ptr<int> pointer) {
        unsafe {
            return pointer as usize;
        }
    }

    ptr<int> from_address(usize address) {
        unsafe {
            return address as ptr<int>;
        }
    }
}
"#,
    );
    let widen = method(&unit, 0, "widen");
    let HirStatement::Return {
        value: Some(value), ..
    } = &widen.body.as_ref().unwrap().statements[0]
    else {
        panic!("expected return");
    };
    let HirExprKind::Cast { expression, ty } = &value.kind else {
        panic!("expected cast expression");
    };
    assert_eq!(ty.to_string(), "long");
    assert_eq!(expression.ty.to_string(), "int");
    assert_eq!(value.ty.to_string(), "long");

    let narrow = method(&unit, 0, "narrow");
    let HirStatement::Return {
        value: Some(value), ..
    } = &narrow.body.as_ref().unwrap().statements[0]
    else {
        panic!("expected return");
    };
    assert!(matches!(
        &value.kind,
        HirExprKind::Cast { ty, .. } if ty.to_string() == "int"
    ));

    assert_has_code(
        r#"class A {
    int f() {
        String text = "x";
        return text as int;
    }
}
"#,
        "TGL-E2034",
    );
    assert_has_code(
        r#"class Box {
}

class A {
    int f() {
        Box box = new Box();
        return box as int;
    }
}
"#,
        "TGL-E2034",
    );
    assert_has_code(
        r#"class A {
    int f(boolean flag) {
        return flag as int;
    }
}
"#,
        "TGL-E2034",
    );
    assert_has_code(
        r#"class A {
    int f() {
        return 1.5 as boolean;
    }
}
"#,
        "TGL-E2034",
    );
    assert_has_code(
        r#"class A {
    ptr<int> f(ptr<int> pointer) {
        unsafe {
            return null as ptr<int>;
        }
    }
}
"#,
        "TGL-E2034",
    );
    assert_has_code(
        r#"class A {
    float f(ptr<int> pointer) {
        unsafe {
            return pointer as float;
        }
    }
}
"#,
        "TGL-E2034",
    );
    assert_has_code(
        r#"class A {
    ptr<int> f(ptr<const int> pointer) {
        return pointer as ptr<int>;
    }
}
"#,
        "TGL-E2028",
    );
}

#[test]
fn floating_point_casts_lower_to_hir_and_validate_operand_types() {
    let unit = check_ok(
        r#"class A {
    int truncate(double value) {
        return value as int;
    }

    double widen(int value) {
        return value as double;
    }

    float narrow(double value) {
        return value as float;
    }

    u8 saturated(double value) {
        return value as u8;
    }

    double promoted(float value) {
        return value as double;
    }

    int literal() {
        return 1.5 as int;
    }
}
"#,
    );
    for (name, target, source) in [
        ("truncate", "int", "double"),
        ("widen", "double", "int"),
        ("narrow", "float", "double"),
        ("saturated", "u8", "double"),
        ("promoted", "double", "float"),
        ("literal", "int", "double"),
    ] {
        let function = method(&unit, 0, name);
        let HirStatement::Return {
            value: Some(value), ..
        } = &function.body.as_ref().unwrap().statements[0]
        else {
            panic!("expected return");
        };
        assert_eq!(value.ty.to_string(), target);
        let HirExprKind::Cast { expression, ty } = &value.kind else {
            panic!("expected cast expression");
        };
        assert_eq!(ty.to_string(), target);
        assert_eq!(expression.ty.to_string(), source);
    }
    for source in [
        r#"class A {
    double f(boolean flag) {
        return flag as double;
    }
}
"#,
        r#"class A {
    boolean f(double value) {
        return value as boolean;
    }
}
"#,
        r#"class Box {
}

class A {
    double f() {
        Box box = new Box();
        return box as double;
    }
}
"#,
        r#"class A {
    float f() {
        String text = "x";
        return text as float;
    }
}
"#,
        r#"class A {
    double f() {
        return null as double;
    }
}
"#,
        r#"class A {
    double f(float[] values) {
        return values as double;
    }
}
"#,
        r#"class A {
    double f(ptr<int> pointer) {
        unsafe {
            return pointer as double;
        }
    }
}
"#,
        r#"class A {
    ptr<int> f(double value) {
        unsafe {
            return value as ptr<int>;
        }
    }
}
"#,
    ] {
        assert_has_code(source, "TGL-E2034");
    }
}

#[test]
fn pointer_casts_and_pointer_arithmetic_lower_with_isize_and_pointee_rules() {
    let unit = check_ok(
        r#"class A {
    ptr<int> advance(ptr<int> pointer, int index) {
        unsafe {
            ptr<int> next = pointer + index;
            next += 2;
            next -= 1;
            return index + pointer;
        }
    }

    isize distance(ptr<int> left, ptr<const int> right) {
        unsafe {
            return left - right;
        }
    }
}
"#,
    );
    let advance = method(&unit, 0, "advance");
    let HirStatement::Unsafe { block, .. } = &advance.body.as_ref().unwrap().statements[0] else {
        panic!("expected unsafe block");
    };
    let HirStatement::Local { initializer, .. } = &block.statements[0] else {
        panic!("expected pointer arithmetic local");
    };
    let initializer = initializer.as_ref().expect("initializer");
    assert_eq!(initializer.ty.to_string(), "ptr<int>");
    let HirExprKind::Binary {
        operator,
        left,
        right,
    } = &initializer.kind
    else {
        panic!("expected pointer addition");
    };
    assert!(matches!(operator, tegal_ast::BinaryOperator::Add));
    assert_eq!(left.ty.to_string(), "ptr<int>");
    assert_eq!(right.ty.to_string(), "int");

    let distance = method(&unit, 0, "distance");
    let HirStatement::Unsafe { block, .. } = &distance.body.as_ref().unwrap().statements[0] else {
        panic!("expected unsafe block");
    };
    let HirStatement::Return {
        value: Some(value), ..
    } = &block.statements[0]
    else {
        panic!("expected return");
    };
    assert_eq!(value.ty.to_string(), "isize");
    assert!(matches!(
        &value.kind,
        HirExprKind::Binary {
            operator: tegal_ast::BinaryOperator::Subtract,
            ..
        }
    ));

    for (source, code) in [
        (
            r#"class A {
    ptr<int> f(ptr<int> pointer) {
        return pointer + 1;
    }
}
"#,
            "TGL-E2028",
        ),
        (
            r#"class A {
    void f(ptr<int> pointer) {
        pointer += 1;
    }
}
"#,
            "TGL-E2028",
        ),
        (
            r#"class A {
    isize f(ptr<int> left, ptr<u8> right) {
        unsafe {
            return left - right;
        }
    }
}
"#,
            "TGL-E2034",
        ),
        (
            r#"class A {
    ptr<int> f(ptr<int> left, ptr<int> right) {
        unsafe {
            return left + right;
        }
    }
}
"#,
            "TGL-E2034",
        ),
        (
            r#"class A {
    ptr<int> f(ptr<int> pointer) {
        unsafe {
            return pointer + true;
        }
    }
}
"#,
            "TGL-E2034",
        ),
        (
            r#"class A {
    ptr<int> f(ptr<int> pointer) {
        unsafe {
            return pointer * 2;
        }
    }
}
"#,
            "TGL-E2006",
        ),
        (
            r#"class A {
    ptr<int> f(ptr<int> pointer) {
        unsafe {
            pointer += pointer;
            return pointer;
        }
    }
}
"#,
            "TGL-E2034",
        ),
    ] {
        assert_has_code(source, code);
    }
    check_ok(
        r#"class A {
    ptr<int> f(ptr<int> pointer, int index) {
        unsafe {
            pointer += index;
            pointer -= 1;
            return pointer;
        }
    }
}
"#,
    );
}

#[test]
fn pointer_ordering_and_pointer_width_cast_rules() {
    let unit = check_ok(
        r#"class A {
    boolean before(ptr<int> left, ptr<const int> right) {
        unsafe {
            return left < right;
        }
    }

    boolean same(ptr<int> left, ptr<int> right) {
        return left == right;
    }

    ptr<int> round_trip(ptr<int> pointer) {
        unsafe {
            usize address = pointer as usize;
            isize signed = pointer as isize;
            return address as ptr<int>;
        }
    }
}
"#,
    );
    let before = method(&unit, 0, "before");
    let HirStatement::Unsafe { block, .. } = &before.body.as_ref().unwrap().statements[0] else {
        panic!("expected unsafe block");
    };
    let HirStatement::Return {
        value: Some(value), ..
    } = &block.statements[0]
    else {
        panic!("expected return");
    };
    assert_eq!(value.ty.to_string(), "boolean");
    assert!(matches!(
        &value.kind,
        HirExprKind::Binary {
            operator: tegal_ast::BinaryOperator::Less,
            ..
        }
    ));

    let round_trip = method(&unit, 0, "round_trip");
    let HirStatement::Unsafe { block, .. } = &round_trip.body.as_ref().unwrap().statements[0]
    else {
        panic!("expected unsafe block");
    };
    assert_eq!(block.statements.len(), 3);

    for (source, code) in [
        (
            r#"class A {
    boolean f(ptr<int> left, ptr<int> right) {
        return left < right;
    }
}
"#,
            "TGL-E2028",
        ),
        (
            r#"class A {
    boolean f(ptr<int> left, ptr<u8> right) {
        unsafe {
            return left < right;
        }
    }
}
"#,
            "TGL-E2006",
        ),
        (
            r#"class A {
    ptr<int> f(ptr<int> pointer) {
        unsafe {
            return pointer as u8;
        }
    }
}
"#,
            "TGL-E2034",
        ),
        (
            r#"class A {
    ptr<int> f(u64 address) {
        unsafe {
            return address as ptr<int>;
        }
    }
}
"#,
            "TGL-E2034",
        ),
        (
            r#"class A {
    ptr<int> f(int address) {
        unsafe {
            return address as ptr<int>;
        }
    }
}
"#,
            "TGL-E2034",
        ),
        (
            r#"class Box {
}

class A {
    ptr<Box> f(ptr<int> pointer) {
        unsafe {
            return pointer as ptr<Box>;
        }
    }
}
"#,
            "TGL-E2034",
        ),
        (
            r#"class Box {
}

class A {
    usize f(ptr<Box> pointer) {
        unsafe {
            return pointer as usize;
        }
    }
}
"#,
            "TGL-E2034",
        ),
        (
            r#"class Box {
}

class A {
    ptr<Box> f(usize address) {
        unsafe {
            return address as ptr<Box>;
        }
    }
}
"#,
            "TGL-E2034",
        ),
        (
            r#"class Box {
}

class A {
    ptr<Box> f(ptr<Box> pointer) {
        unsafe {
            return pointer + 1;
        }
    }
}
"#,
            "TGL-E2034",
        ),
        (
            r#"class Box {
}

class A {
    boolean f(ptr<Box> left, ptr<Box> right) {
        unsafe {
            return left < right;
        }
    }
}
"#,
            "TGL-E2006",
        ),
    ] {
        assert_has_code(source, code);
    }
    check_ok(
        r#"class A {
    ptr<int> f(usize address) {
        unsafe {
            return address as ptr<int>;
        }
    }
}
"#,
    );
}

#[test]
fn pointer_index_expressions_lower_to_dereferenced_pointer_addition() {
    let unit = check_ok(
        r#"class Indexed {
    int read(ptr<int> values, int index) {
        unsafe {
            return values[index];
        }
    }

    void write(ptr<int> values, int index, int value) {
        unsafe {
            values[index] = value;
            values[index] += 2;
        }
    }

    int nested(ptr<int> values) {
        unsafe {
            return values[values[0]];
        }
    }

    int readonly(ptr<const int> values, int index) {
        unsafe {
            return values[index];
        }
    }
}
"#,
    );

    let read = method(&unit, 0, "read");
    let HirStatement::Unsafe { block, .. } = &read.body.as_ref().unwrap().statements[0] else {
        panic!("expected unsafe block");
    };
    let HirStatement::Return {
        value: Some(value), ..
    } = &block.statements[0]
    else {
        panic!("expected return");
    };
    assert_eq!(value.ty.to_string(), "int");
    let HirExprKind::Unary {
        operator: UnaryOperator::Dereference,
        operand,
    } = &value.kind
    else {
        panic!("expected dereference of a pointer addition");
    };
    assert_eq!(operand.ty.to_string(), "ptr<int>");
    let HirExprKind::Binary {
        left,
        operator,
        right,
    } = &operand.kind
    else {
        panic!("expected pointer addition");
    };
    assert_eq!(*operator, BinaryOperator::Add);
    assert_eq!(left.ty.to_string(), "ptr<int>");
    assert_eq!(right.ty.to_string(), "int");

    let write = method(&unit, 0, "write");
    let HirStatement::Unsafe { block, .. } = &write.body.as_ref().unwrap().statements[0] else {
        panic!("expected unsafe block");
    };
    let HirStatement::Expression { expression, .. } = &block.statements[0] else {
        panic!("expected assignment statement");
    };
    let HirExprKind::Assignment {
        target,
        operator: tegal_ast::AssignmentOperator::Assign,
        value,
    } = &expression.kind
    else {
        panic!("expected plain assignment");
    };
    assert_eq!(target.ty.to_string(), "int");
    assert_eq!(value.ty.to_string(), "int");
    assert!(matches!(
        &target.kind,
        HirExprKind::Unary {
            operator: UnaryOperator::Dereference,
            ..
        }
    ));
    let HirStatement::Expression { expression, .. } = &block.statements[1] else {
        panic!("expected compound assignment statement");
    };
    let HirExprKind::Assignment {
        target,
        operator: tegal_ast::AssignmentOperator::AddAssign,
        value,
    } = &expression.kind
    else {
        panic!("expected compound assignment");
    };
    assert_eq!(target.ty.to_string(), "int");
    assert_eq!(value.ty.to_string(), "int");
    assert_eq!(expression.ty.to_string(), "int");

    let nested = method(&unit, 0, "nested");
    let HirStatement::Unsafe { block, .. } = &nested.body.as_ref().unwrap().statements[0] else {
        panic!("expected unsafe block");
    };
    let HirStatement::Return {
        value: Some(value), ..
    } = &block.statements[0]
    else {
        panic!("expected return");
    };
    let HirExprKind::Unary { operand, .. } = &value.kind else {
        panic!("expected outer dereference");
    };
    let HirExprKind::Binary { left, right, .. } = &operand.kind else {
        panic!("expected outer pointer addition");
    };
    assert_eq!(left.ty.to_string(), "ptr<int>");
    assert_eq!(right.ty.to_string(), "int");
    assert!(matches!(
        &right.kind,
        HirExprKind::Unary {
            operator: UnaryOperator::Dereference,
            ..
        }
    ));

    let readonly = method(&unit, 0, "readonly");
    let HirStatement::Unsafe { block, .. } = &readonly.body.as_ref().unwrap().statements[0] else {
        panic!("expected unsafe block");
    };
    let HirStatement::Return {
        value: Some(value), ..
    } = &block.statements[0]
    else {
        panic!("expected return");
    };
    assert_eq!(value.ty.to_string(), "int");
}

#[test]
fn pointer_indexing_validates_pointer_index_and_safety_context() {
    for (source, code) in [
        (
            r#"class A {
    int f(int value) {
        unsafe {
            return value[0];
        }
    }
}
"#,
            "TGL-E2034",
        ),
        (
            r#"class A {
    int f(ptr<int> values) {
        unsafe {
            return values[values];
        }
    }
}
"#,
            "TGL-E2034",
        ),
        (
            r#"class A {
    int f(ptr<int> values) {
        unsafe {
            return values[1.5];
        }
    }
}
"#,
            "TGL-E2034",
        ),
        (
            r#"class Box {
}

class A {
    int f(ptr<Box> values) {
        unsafe {
            return values[0];
        }
    }
}
"#,
            "TGL-E2034",
        ),
        (
            r#"class A {
    int f(ptr<int> values) {
        return values[0];
    }
}
"#,
            "TGL-E2028",
        ),
        (
            r#"class A {
    void f(ptr<int> values) {
        values[0] = 1;
    }
}
"#,
            "TGL-E2028",
        ),
        (
            r#"class A {
    void f(ptr<const int> values) {
        unsafe {
            values[0] = 1;
        }
    }
}
"#,
            "TGL-E2034",
        ),
        (
            r#"class A {
    void f(ptr<const int> values) {
        unsafe {
            values[0] += 1;
        }
    }
}
"#,
            "TGL-E2034",
        ),
    ] {
        assert_has_code(source, code);
    }
}

#[test]
fn address_of_pointer_index_lowers_to_pointer_addition() {
    let unit = check_ok(
        r#"class Addr {
    ptr<int> mutableSlot(ptr<int> values, int index) {
        unsafe {
            return &mut values[index];
        }
    }

    ptr<const int> readonlySlot(ptr<int> values, int index) {
        unsafe {
            return &values[index];
        }
    }

    ptr<const int> constSlot(ptr<const int> values, int index) {
        unsafe {
            return &values[index];
        }
    }
}
"#,
    );

    for (name, expected, pointer) in [
        ("mutableSlot", "ptr<int>", "ptr<int>"),
        ("readonlySlot", "ptr<const int>", "ptr<int>"),
        ("constSlot", "ptr<const int>", "ptr<const int>"),
    ] {
        let function = method(&unit, 0, name);
        let HirStatement::Unsafe { block, .. } = &function.body.as_ref().unwrap().statements[0]
        else {
            panic!("expected unsafe block");
        };
        let HirStatement::Return {
            value: Some(value), ..
        } = &block.statements[0]
        else {
            panic!("expected return");
        };
        assert_eq!(value.ty.to_string(), expected);
        let HirExprKind::Binary {
            left,
            operator,
            right,
        } = &value.kind
        else {
            panic!("expected pointer addition");
        };
        assert_eq!(*operator, BinaryOperator::Add);
        assert_eq!(left.ty.to_string(), pointer);
        assert_eq!(right.ty.to_string(), "int");
    }
}

#[test]
fn address_of_pointer_index_validates_pointer_index_and_safety_context() {
    for (source, code) in [
        (
            r#"class A {
    ptr<int> f(ptr<int> values) {
        return &mut values[0];
    }
}
"#,
            "TGL-E2028",
        ),
        (
            r#"class A {
    ptr<const int> f(ptr<int> values) {
        return &values[0];
    }
}
"#,
            "TGL-E2028",
        ),
        (
            r#"class A {
    ptr<int> f(ptr<const int> values) {
        unsafe {
            return &mut values[0];
        }
    }
}
"#,
            "TGL-E2034",
        ),
        (
            r#"class A {
    ptr<int> f(int value) {
        unsafe {
            return &mut value[0];
        }
    }
}
"#,
            "TGL-E2034",
        ),
        (
            r#"class Box {
}

class A {
    ptr<Box> f(ptr<Box> values) {
        unsafe {
            return &mut values[0];
        }
    }
}
"#,
            "TGL-E2034",
        ),
        (
            r#"class A {
    ptr<int> f(ptr<int> values, boolean flag) {
        unsafe {
            return &values[flag];
        }
    }
}
"#,
            "TGL-E2034",
        ),
    ] {
        assert_has_code(source, code);
    }
}

#[test]
fn address_of_field_lowers_to_field_pointer() {
    let unit = check_ok(
        r#"class Box {
    int value;

    Box() {
        this.value = 1;
    }

    ptr<int> mutableThis() {
        unsafe {
            return &mut this.value;
        }
    }

    ptr<const int> readonlyThis() {
        unsafe {
            return &this.value;
        }
    }
}

class A {
    ptr<int> mutableField(Box box) {
        unsafe {
            return &mut box.value;
        }
    }

    ptr<const int> readonlyField(Box box) {
        unsafe {
            return &box.value;
        }
    }
}

class Derived extends Box {
    ptr<int> mutableSuper() {
        unsafe {
            return &mut super.value;
        }
    }
}
"#,
    );

    for (type_index, name, expected, operator) in [
        (0, "mutableThis", "ptr<int>", UnaryOperator::AddressOfMut),
        (
            0,
            "readonlyThis",
            "ptr<const int>",
            UnaryOperator::AddressOf,
        ),
        (1, "mutableField", "ptr<int>", UnaryOperator::AddressOfMut),
        (
            1,
            "readonlyField",
            "ptr<const int>",
            UnaryOperator::AddressOf,
        ),
        (2, "mutableSuper", "ptr<int>", UnaryOperator::AddressOfMut),
    ] {
        let function = method(&unit, type_index, name);
        let HirStatement::Unsafe { block, .. } = &function.body.as_ref().unwrap().statements[0]
        else {
            panic!("expected unsafe block");
        };
        let HirStatement::Return {
            value: Some(value), ..
        } = &block.statements[0]
        else {
            panic!("expected return");
        };
        assert_eq!(value.ty.to_string(), expected);
        let HirExprKind::Unary {
            operator: actual,
            operand,
        } = &value.kind
        else {
            panic!("expected address-of");
        };
        assert_eq!(*actual, operator);
        assert!(
            matches!(
                &operand.kind,
                HirExprKind::Field {
                    receiver: Some(_),
                    ..
                }
            ),
            "address-of must operate on an instance field access"
        );
    }
}

#[test]
fn address_of_field_validates_safety_context_modifiers_and_target() {
    for (source, code) in [
        (
            r#"class Box {
    int value;
}

class A {
    ptr<const int> f(Box box) {
        return &box.value;
    }
}
"#,
            "TGL-E2028",
        ),
        (
            r#"class Box {
    int value;
}

class A {
    ptr<int> f(Box box) {
        return &mut box.value;
    }
}
"#,
            "TGL-E2028",
        ),
        (
            r#"class Box {
    final int fixed = 1;
}

class A {
    ptr<int> f(Box box) {
        unsafe {
            return &mut box.fixed;
        }
    }
}
"#,
            "TGL-E2008",
        ),
        (
            r#"class Box {
    static final int fixed = 1;
}

class A {
    ptr<int> f() {
        unsafe {
            return &mut Box.fixed;
        }
    }
}
"#,
            "TGL-E2008",
        ),
        (
            r#"class Box {
    static int count;
}

class A {
    ptr<const int> f() {
        return &Box.count;
    }
}
"#,
            "TGL-E2028",
        ),
        (
            r#"enum Kind {
    A,
    B,
}

class A {
    ptr<const Kind> f() {
        unsafe {
            return &Kind.A;
        }
    }
}
"#,
            "TGL-E2034",
        ),
        (
            r#"class Box {
    int value;
}

class A {
    ptr<const int> f(Box box) {
        unsafe {
            return &(box.value);
        }
    }
}
"#,
            "TGL-E2034",
        ),
        (
            r#"class Box {
    int value;

    ptr<const int> f() {
        unsafe {
            return &value;
        }
    }
}
"#,
            "TGL-E2034",
        ),
    ] {
        assert_has_code(source, code);
    }
    check_ok(
        r#"class Box {
    int value = 1;
    final int fixed = 2;
}

class A {
    ptr<const int> f(Box box) {
        unsafe {
            ptr<const int> slot = &box.fixed;
            return &box.value;
        }
    }
}
"#,
    );
}

#[test]
fn address_of_static_field_lowers_to_field_pointer() {
    let unit = check_ok(
        r#"class Counter {
    static int count = 1;
    static final int limit = 10;
    static int total;

    static ptr<int> mutableOwn() {
        unsafe {
            return &mut Counter.count;
        }
    }

    static ptr<const int> readonlyOwn() {
        unsafe {
            return &Counter.total;
        }
    }
}

class A {
    ptr<int> mutableForeign() {
        unsafe {
            return &mut Counter.count;
        }
    }

    ptr<const int> readonlyForeign() {
        unsafe {
            return &Counter.limit;
        }
    }

    ptr<int> mutableThroughInstance(Counter counter) {
        unsafe {
            return &mut counter.total;
        }
    }
}
"#,
    );

    for (type_index, name, expected, operator, has_receiver) in [
        (
            0,
            "mutableOwn",
            "ptr<int>",
            UnaryOperator::AddressOfMut,
            false,
        ),
        (
            0,
            "readonlyOwn",
            "ptr<const int>",
            UnaryOperator::AddressOf,
            false,
        ),
        (
            1,
            "mutableForeign",
            "ptr<int>",
            UnaryOperator::AddressOfMut,
            false,
        ),
        (
            1,
            "readonlyForeign",
            "ptr<const int>",
            UnaryOperator::AddressOf,
            false,
        ),
        (
            1,
            "mutableThroughInstance",
            "ptr<int>",
            UnaryOperator::AddressOfMut,
            true,
        ),
    ] {
        let function = method(&unit, type_index, name);
        let HirStatement::Unsafe { block, .. } = &function.body.as_ref().unwrap().statements[0]
        else {
            panic!("expected unsafe block");
        };
        let HirStatement::Return {
            value: Some(value), ..
        } = &block.statements[0]
        else {
            panic!("expected return");
        };
        assert_eq!(value.ty.to_string(), expected);
        let HirExprKind::Unary {
            operator: actual,
            operand,
        } = &value.kind
        else {
            panic!("expected address-of");
        };
        assert_eq!(*actual, operator);
        let HirExprKind::Field { receiver, .. } = &operand.kind else {
            panic!("address-of must operate on a field access");
        };
        assert_eq!(
            receiver.is_some(),
            has_receiver,
            "receiver shape for {name}"
        );
    }
}

#[test]
fn address_of_dereference_lowers_to_pointer_reborrow() {
    let unit = check_ok(
        r#"class Addr {
    ptr<int> mutableSlot(ptr<int> values) {
        unsafe {
            return &mut *values;
        }
    }

    ptr<const int> readonlySlot(ptr<int> values) {
        unsafe {
            return &*values;
        }
    }

    ptr<const int> constSlot(ptr<const int> values) {
        unsafe {
            return &*values;
        }
    }
}
"#,
    );

    for (name, expected, operator, pointer) in [
        (
            "mutableSlot",
            "ptr<int>",
            UnaryOperator::AddressOfMut,
            "ptr<int>",
        ),
        (
            "readonlySlot",
            "ptr<const int>",
            UnaryOperator::AddressOf,
            "ptr<int>",
        ),
        (
            "constSlot",
            "ptr<const int>",
            UnaryOperator::AddressOf,
            "ptr<const int>",
        ),
    ] {
        let function = method(&unit, 0, name);
        let HirStatement::Unsafe { block, .. } = &function.body.as_ref().unwrap().statements[0]
        else {
            panic!("expected unsafe block");
        };
        let HirStatement::Return {
            value: Some(value), ..
        } = &block.statements[0]
        else {
            panic!("expected return");
        };
        assert_eq!(value.ty.to_string(), expected);
        let HirExprKind::Unary {
            operator: actual,
            operand,
        } = &value.kind
        else {
            panic!("expected address-of");
        };
        assert_eq!(*actual, operator);
        let HirExprKind::Unary {
            operator: dereference,
            operand: pointer_expr,
        } = &operand.kind
        else {
            panic!("expected dereference operand");
        };
        assert_eq!(*dereference, UnaryOperator::Dereference);
        assert_eq!(pointer_expr.ty.to_string(), pointer);
    }
}

#[test]
fn address_of_dereference_validates_pointer_and_safety_context() {
    for (source, code) in [
        (
            r#"class A {
    ptr<int> f(ptr<int> values) {
        return &mut *values;
    }
}
"#,
            "TGL-E2028",
        ),
        (
            r#"class A {
    ptr<const int> f(ptr<int> values) {
        return &*values;
    }
}
"#,
            "TGL-E2028",
        ),
        (
            r#"class A {
    ptr<int> f(ptr<const int> values) {
        unsafe {
            return &mut *values;
        }
    }
}
"#,
            "TGL-E2034",
        ),
        (
            r#"class A {
    ptr<int> f(int value) {
        unsafe {
            return &mut *value;
        }
    }
}
"#,
            "TGL-E2034",
        ),
        (
            r#"class A {
    ptr<const int> f(int value) {
        unsafe {
            return &*value;
        }
    }
}
"#,
            "TGL-E2034",
        ),
        (
            r#"class A {
    ptr<const int> f(ptr<int> values) {
        unsafe {
            return &(*values);
        }
    }
}
"#,
            "TGL-E2034",
        ),
    ] {
        assert_has_code(source, code);
    }
    check_ok(
        r#"class A {
    ptr<int> f(ptr<int> values) {
        unsafe {
            ptr<int> slot = &mut *values;
            *slot = 1;
            return &mut *slot;
        }
    }

    ptr<const int> g(ptr<int> values) {
        unsafe {
            return &*values;
        }
    }
}
"#,
    );
}

#[test]
fn extern_static_fields_lower_to_extern_globals() {
    let unit = check_ok(
        r#"class Native {
    @Extern("tegal_counter")
    static int counter;

    @Extern("tegal_limit")
    static final int limit;

    @Extern("tegal_ratio")
    static double ratio;

    @Extern("tegal_slot")
    static ptr<int> slot;

    static int bump() {
        unsafe {
            counter = counter + 1;
            return counter;
        }
    }
}

class Main {
    static int read() {
        unsafe {
            Native.counter = 7;
            return Native.counter;
        }
    }

    static ptr<int> mutableSlot() {
        unsafe {
            return &mut Native.counter;
        }
    }

    static ptr<const int> readonlyLimit() {
        unsafe {
            return &Native.limit;
        }
    }

    static ptr<int> externSlot() {
        unsafe {
            return Native.slot;
        }
    }
}
"#,
    );

    let native = &unit.types[0];
    assert_eq!(native.name, "Native");
    assert_eq!(native.fields.len(), 4);
    let symbols: Vec<Option<&str>> = native
        .fields
        .iter()
        .map(|field| field.extern_symbol.as_deref())
        .collect();
    assert_eq!(
        symbols,
        vec![
            Some("tegal_counter"),
            Some("tegal_limit"),
            Some("tegal_ratio"),
            Some("tegal_slot"),
        ]
    );
    assert!(native.fields.iter().all(|field| field.is_static));
    assert!(!native.fields[0].is_final);
    assert!(native.fields[1].is_final);
    assert_eq!(native.fields[0].ty.to_string(), "int");
    assert_eq!(native.fields[2].ty.to_string(), "double");
    assert_eq!(native.fields[3].ty.to_string(), "ptr<int>");
    assert!(
        unit.types[1]
            .fields
            .iter()
            .all(|field| field.extern_symbol.is_none())
    );

    let hir_dump = tegal_hir::dump::unit(&unit);
    assert!(
        hir_dump.contains("field #0 counter: int static extern(tegal_counter)"),
        "unexpected HIR dump: {hir_dump}"
    );
    assert!(
        hir_dump.contains("field #1 limit: int static final extern(tegal_limit)"),
        "unexpected HIR dump: {hir_dump}"
    );
}

#[test]
fn extern_static_fields_are_validated() {
    assert_has_code(
        r#"class Native {
    @Extern
    static int value;
}
"#,
        "TGL-E2034",
    );
    assert_has_code(
        r#"class Native {
    @Extern("9bad")
    static int value;
}
"#,
        "TGL-E2034",
    );
    assert_has_code(
        r#"class Native {
    @Extern("tegal_value")
    @Extern("tegal_other")
    static int value;
}
"#,
        "TGL-E2003",
    );
    assert_has_code(
        r#"class Native {
    @Extern("tegal_value")
    int value;
}
"#,
        "TGL-E2034",
    );
    assert_has_code(
        r#"class Native {
    @Extern("tegal_value")
    static int value = 1;
}
"#,
        "TGL-E2034",
    );
    assert_has_code(
        r#"class Native {
    @Extern("tegal_value")
    static String value;
}
"#,
        "TGL-E2034",
    );
    assert_has_code(
        r#"class Native {
    @Extern("tegal_value")
    static boolean value;
}
"#,
        "TGL-E2034",
    );
    assert_has_code(
        r#"class Box {
}

class Native {
    @Extern("tegal_value")
    static Box value;
}
"#,
        "TGL-E2034",
    );
    assert_has_code(
        r#"struct Pair {
    @Extern("tegal_value")
    static int value;
}
"#,
        "TGL-E2034",
    );
    assert_has_code(
        r#"class Native {
    @Unsafe
    static int value;
}
"#,
        "TGL-E2002",
    );
    assert_has_code(
        r#"class Native {
    @Extern("tegal_value")
    static int value;
}

class Main {
    static int f() {
        return Native.value;
    }
}
"#,
        "TGL-E2028",
    );
    assert_has_code(
        r#"class Native {
    @Extern("tegal_value")
    static int value;
}

class Main {
    static void f() {
        Native.value = 1;
    }
}
"#,
        "TGL-E2028",
    );
    assert_has_code(
        r#"class Native {
    @Extern("tegal_value")
    static int value;

    static int f() {
        return value;
    }
}
"#,
        "TGL-E2028",
    );
    assert_has_code(
        r#"class Native {
    @Extern("tegal_limit")
    static final int limit;
}

class Main {
    static void f() {
        unsafe {
            Native.limit = 1;
        }
    }
}
"#,
        "TGL-E2008",
    );
    assert_has_code(
        r#"class Native {
    @Extern("tegal_limit")
    static final int limit;
}

class Main {
    static ptr<int> f() {
        unsafe {
            return &mut Native.limit;
        }
    }
}
"#,
        "TGL-E2008",
    );
    assert_has_code(
        r#"class Native {
    @Extern("tegal_value")
    static int value;
}

class Main {
    @NoHeap
    static int f() {
        unsafe {
            return Native.value;
        }
    }
}
"#,
        "TGL-E2027",
    );
}

#[test]
fn returning_the_address_of_a_local_is_rejected() {
    for source in [
        r#"class Main {
    static ptr<int> f() {
        int value = 1;
        unsafe {
            return &value;
        }
    }
}
"#,
        r#"class Main {
    static ptr<int> f() {
        int value = 1;
        unsafe {
            return &mut value;
        }
    }
}
"#,
        r#"class Main {
    static ptr<int> f(int value) {
        unsafe {
            return &mut value;
        }
    }
}
"#,
        r#"class Main {
    static usize f() {
        int value = 1;
        unsafe {
            return &mut value as usize;
        }
    }
}
"#,
    ] {
        assert_has_code(source, "TGL-E2034");
    }
    assert_has_code(
        r#"class Main {
    static ptr<int> f() {
        int value = 1;
        return &value;
    }
}
"#,
        "TGL-E2028",
    );
    check_ok(
        r#"class Box {
    int value;
}

class Main {
    static int f() {
        int value = 1;
        unsafe {
            ptr<int> slot = &mut value;
            *slot = 5;
            return *slot;
        }
    }

    static int g(Box box) {
        unsafe {
            ptr<int> slot = &mut box.value;
            *slot = 2;
            return *slot;
        }
    }
}
"#,
    );
}

#[test]
fn returning_a_local_address_through_a_local_pointer_is_rejected() {
    for source in [
        r#"class Main {
    static ptr<int> f() {
        int value = 1;
        unsafe {
            ptr<int> p = &mut value;
            return p;
        }
    }
}
"#,
        r#"class Main {
    static ptr<const int> f() {
        int value = 1;
        unsafe {
            ptr<const int> p = &value;
            return p;
        }
    }
}
"#,
        r#"class Main {
    static ptr<int> f(ptr<int> p) {
        int value = 1;
        unsafe {
            p = &mut value;
            return p;
        }
    }
}
"#,
        r#"class Main {
    static ptr<int> f() {
        int value = 1;
        unsafe {
            ptr<int> p = &mut value;
            ptr<int> q = p;
            return q;
        }
    }
}
"#,
        r#"class Main {
    static ptr<int> f() {
        int value = 1;
        unsafe {
            ptr<int> p = &mut value;
            ptr<int> q = p + 1;
            return q;
        }
    }
}
"#,
        r#"class Main {
    static ptr<int> f() {
        int value = 1;
        unsafe {
            ptr<int> p = &mut value;
            return p - 1;
        }
    }
}
"#,
        r#"class Main {
    static usize f() {
        int value = 1;
        unsafe {
            usize address = &mut value as usize;
            return address;
        }
    }
}
"#,
        r#"class Main {
    static usize f() {
        int value = 1;
        unsafe {
            usize address = &mut value as usize;
            usize offset = address + 4;
            return offset;
        }
    }
}
"#,
        r#"class Main {
    static ptr<int> f(int value) {
        unsafe {
            ptr<int> p = &mut value;
            return p;
        }
    }
}
"#,
        r#"class Main {
    static ptr<int> f() {
        int value = 1;
        unsafe {
            ptr<int> p = &mut value;
            ptr<int> q = &mut *p;
            return q;
        }
    }
}
"#,
        r#"class Main {
    static ptr<int> f() {
        int value = 1;
        unsafe {
            ptr<int> p = &mut value;
            return &mut *p;
        }
    }
}
"#,
        r#"class Main {
    static ptr<int> f() {
        int value = 1;
        unsafe {
            ptr<int> p = &mut value;
            ptr<int> q = &mut p[0];
            return q;
        }
    }
}
"#,
        r#"class Main {
    static ptr<void> f() {
        int value = 1;
        unsafe {
            ptr<void> opaque = &mut value as ptr<void>;
            return opaque;
        }
    }
}
"#,
    ] {
        assert_has_code(source, "TGL-E2034");
    }
    assert_has_code(
        r#"class Main {
    static ptr<int> f() {
        int value = 1;
        ptr<int> p = &mut value;
        return p;
    }
}
"#,
        "TGL-E2028",
    );
    check_ok(
        r#"class Box {
    int value;
}

class Counter {
    static int count = 1;
}

class Main {
    static ptr<int> passthrough(ptr<int> p) {
        return p;
    }

    static ptr<int> fromField(Box box) {
        unsafe {
            ptr<int> slot = &mut box.value;
            return slot;
        }
    }

    static ptr<int> fromStatic() {
        unsafe {
            ptr<int> slot = &mut Counter.count;
            return slot;
        }
    }

    static ptr<int> fromIndex(ptr<int> values) {
        unsafe {
            ptr<int> slot = &mut values[0];
            return slot;
        }
    }

    static ptr<int> fromDeref(ptr<int> p) {
        unsafe {
            ptr<int> slot = &mut *p;
            return slot;
        }
    }

    static ptr<int> fromParameter(ptr<int> p) {
        unsafe {
            ptr<int> slot = p;
            return slot;
        }
    }

    static int useLocal() {
        int value = 1;
        unsafe {
            ptr<int> slot = &mut value;
            *slot = 5;
            ptr<int> alias = slot;
            *alias = *slot + 1;
            return value;
        }
    }
}
"#,
    );
}

#[test]
fn returning_a_local_address_stored_through_memory_is_rejected() {
    for source in [
        r#"class Holder {
    ptr<int> slot;
}

class Main {
    static ptr<int> f() {
        int value = 1;
        unsafe {
            Holder holder = new Holder();
            holder.slot = &mut value;
            return holder.slot;
        }
    }
}
"#,
        r#"class Holder {
    static ptr<int> slot;
}

class Main {
    static ptr<int> f() {
        int value = 1;
        unsafe {
            Holder.slot = &mut value;
            return Holder.slot;
        }
    }
}
"#,
        r#"class Native {
    @Extern("tegal_slot")
    static ptr<int> slot;
}

class Main {
    static ptr<int> f() {
        int value = 1;
        unsafe {
            Native.slot = &mut value;
            return Native.slot;
        }
    }
}
"#,
        r#"class Main {
    static ptr<int> f(ptr<ptr<int>> address) {
        int value = 1;
        unsafe {
            *address = &mut value;
            return *address;
        }
    }
}
"#,
        r#"class Main {
    static ptr<int> f(ptr<ptr<int>> slots) {
        int value = 1;
        unsafe {
            slots[0] = &mut value;
            return slots[0];
        }
    }
}
"#,
        r#"class Holder {
    ptr<int> slot;
}

class Main {
    static ptr<int> f() {
        int value = 1;
        unsafe {
            Holder holder = new Holder();
            holder.slot = &mut value;
            ptr<int> loaded = holder.slot;
            return loaded;
        }
    }
}
"#,
        r#"class Holder {
    static ptr<int> slot;
}

class Main {
    static ptr<int> f() {
        int value = 1;
        unsafe {
            Holder.slot = &mut value;
            ptr<int> loaded = Holder.slot;
            return loaded;
        }
    }
}
"#,
        r#"class Holder {
    ptr<int> slot;
}

class Main {
    static ptr<int> f() {
        int value = 1;
        unsafe {
            Holder holder = new Holder();
            holder.slot = &mut value;
            return holder.slot + 1;
        }
    }
}
"#,
        r#"class Holder {
    ptr<int> slot;
}

class Main {
    static ptr<int> f() {
        int value = 1;
        unsafe {
            Holder holder = new Holder();
            return holder.slot = &mut value;
        }
    }
}
"#,
    ] {
        assert_has_code(source, "TGL-E2034");
    }
    let (_, diagnostics) = check_source(
        r#"class Holder {
    ptr<int> slot;
}

class Main {
    static ptr<int> f() {
        int value = 1;
        Holder holder = new Holder();
        holder.slot = &mut value;
        return holder.slot;
    }
}
"#,
    );
    let codes = diagnostic_codes(&diagnostics);
    assert!(
        codes.iter().any(|code| code == "TGL-E2034")
            && codes.iter().any(|code| code == "TGL-E2028"),
        "expected TGL-E2034 and TGL-E2028 outside unsafe, found {codes:?}"
    );
}

#[test]
fn storing_unrelated_pointers_does_not_taint_returns() {
    check_ok(
        r#"class Holder {
    ptr<int> slot;
}

class Other {
    ptr<int> slot;
}

class Counter {
    static int count = 1;
}

class Main {
    static ptr<int> fromField(ptr<int> input) {
        unsafe {
            Holder holder = new Holder();
            holder.slot = input;
            return holder.slot;
        }
    }

    static ptr<int> fromParameter(ptr<int> input) {
        unsafe {
            Holder holder = new Holder();
            holder.slot = input;
            ptr<int> copy = holder.slot;
            return copy;
        }
    }

    static ptr<int> taintedStoreThenParameter(ptr<int> input) {
        int value = 1;
        unsafe {
            Holder holder = new Holder();
            holder.slot = &mut value;
            return input;
        }
    }

    static ptr<int> otherFieldWhileHolderTainted(ptr<int> input) {
        int value = 1;
        unsafe {
            Holder holder = new Holder();
            holder.slot = &mut value;
            Other other = new Other();
            other.slot = input;
            return other.slot;
        }
    }

    static ptr<int> staticAddressWhileFieldTainted() {
        int value = 1;
        unsafe {
            Holder holder = new Holder();
            holder.slot = &mut value;
            return &mut Counter.count;
        }
    }
}
"#,
    );
    check_ok(
        r#"class Main {
    static int dereferenceWriteThenReturn() {
        int value = 1;
        unsafe {
            ptr<int> slot = &mut value;
            *slot = 5;
            ptr<int> alias = slot;
            *alias = *slot + 1;
            return *slot;
        }
    }
}
"#,
    );
    check_ok(
        r#"class Main {
    static int indexStoreThenValue(ptr<ptr<int>> slots) {
        int value = 1;
        unsafe {
            slots[0] = &mut value;
            return value;
        }
    }
}
"#,
    );
}
