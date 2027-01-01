//! Integration tests for the canonical formatter.

use tegal_fmt::{format_source, format_unit};
use tegal_parser::parse;
use tegal_source::FileId;

const ROUND_TRIP_SAMPLES: &[&str] = &[
    r#"
package com.example;

public class Main {
    public static void main(String[] args) {
        System.out.println("Hello, Tegal!");
    }
}
"#,
    r#"
package app;

import com.example.models.User;
import std.io;

@NoHeap
public abstract class Shape<T> extends Base implements Drawable, Comparable<Shape<T>> {
    private final double radius = 1.0;

    public Shape(double radius) {
        this.radius = radius;
    }

    public abstract double area();
}

interface Drawable {
    void draw();
}
"#,
    r#"
class Flow {
    int run(int n) {
        int total = 0;
        final var limit = n * 2;
        while (total < limit) {
            total += 1;
            if (total == 5) {
                continue;
            } else if (total > 8) {
                break;
            } else {
                return total;
            }
        }
        return -1;
    }
}
"#,
    r#"
class Expr {
    int calc(int a, int b) {
        int c = a + b * 2 - (a - b) / 3;
        boolean ok = !(a < b) && a == b || a != 0;
        c = c % 7;
        c += (a + b) * -c;
        User u = new User("Alex", 2);
        u.name = "x";
        var moved = move u;
        char ch = '\n';
        String s = "tab\there \"quoted\"";
        return - -c + +1 + ~0;
    }
}
"#,
    r#"
class Misc {
    int[] values;
    String? name;
    Other?[] items;

    void f() {
        {
            int x = 1;
        }
        ;
        break;
        continue;
        if (true) {
        }
    }
}
"#,
    r#"
public struct Point {
    int x;
    int y;
}

enum Color {
    RED,
    GREEN,
    BLUE
}

enum Empty {}
"#,
    r#"
class Guard {
    @Unsafe
    int raw() {
        unsafe {
            int x = 1;
            return x;
        }
    }

    int safe() {
        unsafe {}
        return 0;
    }
}
"#,
    r#"
class Native {
    @Extern("tegal_add")
    static int add(int left, int right);

    static int bump(int value) {
        ptr<int> writable = &mut value;
        ptr<const int> readonly = &value;
        *writable = *readonly + 1;
        return *writable;
    }
}
"#,
];

fn parse_ok(source: &str) -> tegal_ast::CompilationUnit {
    let parsed = parse(FileId::new(0), source);
    assert!(
        parsed.diagnostics().is_empty(),
        "unexpected diagnostics: {:?}",
        parsed.diagnostics()
    );
    parsed.into_unit()
}

#[test]
fn formats_the_documented_hello_world() {
    let source = "package com.example;\npublic class Main{public static void main(String[] args){System.out.println(\"Hello, Tegal!\");}}";
    let formatted = format_source(FileId::new(0), source).expect("valid source");
    assert_eq!(
        formatted,
        "package com.example;

public class Main {
    public static void main(String[] args) {
        System.out.println(\"Hello, Tegal!\");
    }
}
"
    );
}

#[test]
fn empty_source_formats_to_empty_text() {
    let formatted = format_source(FileId::new(0), "").expect("empty source is valid");
    assert_eq!(formatted, "");
}

#[test]
fn formats_declarations_annotations_and_members() {
    let source = r#"
package app;
import com.example.models.User;
import std.io;
@NoHeap public abstract class Shape<T> extends Base implements Drawable,Comparable<Shape<T>>{
private final double radius=1.0;
public Shape(double radius){this.radius=radius;}
public abstract double area();
}
interface Drawable{void draw();}
class Empty{}
"#;
    let formatted = format_source(FileId::new(0), source).expect("valid source");
    assert_eq!(
        formatted,
        "package app;

import com.example.models.User;
import std.io;

@NoHeap
public abstract class Shape<T> extends Base implements Drawable, Comparable<Shape<T>> {
    private final double radius = 1.0;

    public Shape(double radius) {
        this.radius = radius;
    }

    public abstract double area();
}

interface Drawable {
    void draw();
}

class Empty {}
"
    );
}

#[test]
fn formats_if_else_chains_and_loops() {
    let source = r#"
class Flow {
    int run(int n) {
        int total = 0;
        while (total < n) {
            total += 1;
            if (total == 5) {
                continue;
            } else if (total > 8) {
                break;
            } else {
                return total;
            }
        }
        if (n > 0)
            return n;
        else
            n = n - 1;
        return -1;
    }
}
"#;
    let formatted = format_source(FileId::new(0), source).expect("valid source");
    assert_eq!(
        formatted,
        "class Flow {
    int run(int n) {
        int total = 0;
        while (total < n) {
            total += 1;
            if (total == 5) {
                continue;
            } else if (total > 8) {
                break;
            } else {
                return total;
            }
        }
        if (n > 0)
            return n;
        else
            n = n - 1;
        return -1;
    }
}
"
    );
}

#[test]
fn formats_expressions_with_minimal_parentheses() {
    let source = r#"
class Expr {
    int calc(int a, int b) {
        int c = a + b * 2 - (a - b) / 3;
        boolean ok = !(a < b) && a == b || a != 0;
        c += (a + b) * -c;
        var moved = move - -c;
        char ch = '\n';
        String s = "tab\there \"quoted\"";
        return - -c + +1 + ~0;
    }
}
"#;
    let formatted = format_source(FileId::new(0), source).expect("valid source");
    assert_eq!(
        formatted,
        "class Expr {
    int calc(int a, int b) {
        int c = a + b * 2 - (a - b) / 3;
        boolean ok = !(a < b) && a == b || a != 0;
        c += (a + b) * -c;
        var moved = move - -c;
        char ch = '\\n';
        String s = \"tab\\there \\\"quoted\\\"\";
        return - -c + +1 + ~0;
    }
}
"
    );
}

#[test]
fn formats_parenthesized_receivers_and_calls() {
    let source = "class A { int f(int x) { return (x + 1).hashCode() + (x * 2); } }";
    let formatted = format_source(FileId::new(0), source).expect("valid source");
    assert_eq!(
        formatted,
        "class A {
    int f(int x) {
        return (x + 1).hashCode() + (x * 2);
    }
}
"
    );
}

#[test]
fn formatting_preserves_ast_structure_and_is_idempotent() {
    for source in ROUND_TRIP_SAMPLES {
        let original = parse_ok(source);
        let formatted = format_unit(&original);
        let reparsed = parse_ok(&formatted);
        assert_eq!(
            tegal_ast::dump::unit(&original),
            tegal_ast::dump::unit(&reparsed),
            "AST changed after formatting:\n{formatted}"
        );
        assert_eq!(
            formatted,
            format_unit(&reparsed),
            "formatting is idempotent"
        );
        assert_eq!(formatted, format_source(FileId::new(0), source).unwrap());
    }
}

#[test]
fn invalid_source_returns_diagnostics() {
    let error = format_source(FileId::new(0), "class A { void f( }").unwrap_err();
    assert!(!error.is_empty());
    assert!(
        error
            .iter()
            .any(|diagnostic| diagnostic.code().as_str() == "TGL-E1000")
    );
    let lexical = format_source(FileId::new(0), "class A { int x = `1`; }").unwrap_err();
    assert!(
        lexical
            .iter()
            .any(|diagnostic| diagnostic.code().as_str() == "TGL-E0001")
    );
}

#[test]
fn formats_borrow_declarations() {
    let formatted = format_source(
        FileId::new(0),
        "class A{void f(Box b){borrow Box view=b;borrow mut var edit=b;}}",
    )
    .unwrap();
    assert_eq!(
        formatted,
        "class A {\n    void f(Box b) {\n        borrow Box view = b;\n        borrow mut var edit = b;\n    }\n}\n"
    );
}

#[test]
fn formats_unsafe_blocks_and_annotations() {
    let formatted = format_source(
        FileId::new(0),
        "class A{@Unsafe int raw(){unsafe{int x=1;return x;}}}",
    )
    .unwrap();
    assert_eq!(
        formatted,
        "class A {\n    @Unsafe\n    int raw() {\n        unsafe {\n            int x = 1;\n            return x;\n        }\n    }\n}\n"
    );
}

#[test]
fn formats_explicit_storage_modifiers() {
    let formatted = format_source(
        FileId::new(0),
        "class A{void f(){stack User a=new User();heap final User b=new User();inline var c=new User();}}",
    )
    .unwrap();
    assert_eq!(
        formatted,
        "class A {\n    void f() {\n        stack User a = new User();\n        heap final User b = new User();\n        inline var c = new User();\n    }\n}\n"
    );
}

#[test]
fn formats_shared_and_weak_declarations() {
    let formatted = format_source(
        FileId::new(0),
        "class A{void f(Box b){shared Box first=new Box();shared var second=first;weak Box observer=first;}}",
    )
    .unwrap();
    assert_eq!(
        formatted,
        "class A {\n    void f(Box b) {\n        shared Box first = new Box();\n        shared var second = first;\n        weak Box observer = first;\n    }\n}\n"
    );
}

#[test]
fn formats_pointer_and_extern_declarations() {
    let formatted = format_source(
        FileId::new(0),
        "class Native{@Extern(\"tegal_add\")static int add(int left,int right);static int bump(int value){ptr<int> writable=&mut value;ptr<const int> readonly=&value;*writable=*readonly+1;return *writable;}}",
    )
    .unwrap();
    assert_eq!(
        formatted,
        "class Native {\n    @Extern(\"tegal_add\")\n    static int add(int left, int right);\n\n    static int bump(int value) {\n        ptr<int> writable = &mut value;\n        ptr<const int> readonly = &value;\n        *writable = *readonly + 1;\n        return *writable;\n    }\n}\n"
    );
}

#[test]
fn formats_casts_and_pointer_arithmetic() {
    let formatted = format_source(
        FileId::new(0),
        "class A{static int f(int value,ptr<int> pointer){u8 narrow=value as u8;long wide=value as long*2 as long;int back=narrow as int;long negated=-(value as long);unsafe{ptr<int> next=1+pointer;next-=2;ptr<u8> bytes=pointer as ptr<u8>;return *(next as ptr<int>)-back;}}}",
    )
    .unwrap();
    assert_eq!(
        formatted,
        "class A {\n    static int f(int value, ptr<int> pointer) {\n        u8 narrow = value as u8;\n        long wide = value as long * 2 as long;\n        int back = narrow as int;\n        long negated = -(value as long);\n        unsafe {\n            ptr<int> next = 1 + pointer;\n            next -= 2;\n            ptr<u8> bytes = pointer as ptr<u8>;\n            return *(next as ptr<int>) - back;\n        }\n    }\n}\n"
    );
    let reparsed = format_source(FileId::new(0), &formatted).unwrap();
    assert_eq!(reparsed, formatted);
}

#[test]
fn formats_pointer_indexing() {
    let formatted = format_source(
        FileId::new(0),
        "class A{static int f(ptr<int> values,int index){int first=values[index];values[index]=first+1;values[index]+=2;int negated=-values[index];long widened=values[index] as long;ptr<int> slot=&mut values[index];ptr<const int> peek=&values[index];return values[values[0]];}}",
    )
    .unwrap();
    assert_eq!(
        formatted,
        "class A {\n    static int f(ptr<int> values, int index) {\n        int first = values[index];\n        values[index] = first + 1;\n        values[index] += 2;\n        int negated = -values[index];\n        long widened = values[index] as long;\n        ptr<int> slot = &mut values[index];\n        ptr<const int> peek = &values[index];\n        return values[values[0]];\n    }\n}\n"
    );
    let reparsed = format_source(FileId::new(0), &formatted).unwrap();
    assert_eq!(reparsed, formatted);
}

#[test]
fn formats_address_of_field() {
    let formatted = format_source(
        FileId::new(0),
        "class Box{int value;}class A{static ptr<int> f(Box box){unsafe{ptr<int> slot=&mut box.value;return slot;}}static ptr<const int> g(Box box){unsafe{return &box.value;}}static int h(Box box){unsafe{return *&mut box.value;}}}",
    )
    .unwrap();
    assert_eq!(
        formatted,
        "class Box {\n    int value;\n}\n\nclass A {\n    static ptr<int> f(Box box) {\n        unsafe {\n            ptr<int> slot = &mut box.value;\n            return slot;\n        }\n    }\n\n    static ptr<const int> g(Box box) {\n        unsafe {\n            return &box.value;\n        }\n    }\n\n    static int h(Box box) {\n        unsafe {\n            return *&mut box.value;\n        }\n    }\n}\n"
    );
    let reparsed = format_source(FileId::new(0), &formatted).unwrap();
    assert_eq!(reparsed, formatted);
}

#[test]
fn formats_address_of_static_field() {
    let formatted = format_source(
        FileId::new(0),
        "class Counter{static int count;}class A{static ptr<int> f(){unsafe{return &mut Counter.count;}}static ptr<const int> g(){unsafe{return &Counter.count;}}}",
    )
    .unwrap();
    assert_eq!(
        formatted,
        "class Counter {\n    static int count;\n}\n\nclass A {\n    static ptr<int> f() {\n        unsafe {\n            return &mut Counter.count;\n        }\n    }\n\n    static ptr<const int> g() {\n        unsafe {\n            return &Counter.count;\n        }\n    }\n}\n"
    );
    let reparsed = format_source(FileId::new(0), &formatted).unwrap();
    assert_eq!(reparsed, formatted);
}

#[test]
fn formats_address_of_dereference() {
    let formatted = format_source(
        FileId::new(0),
        "class A{static ptr<int> f(ptr<int> values){unsafe{ptr<int> slot=&mut *values;*slot=*values+1;return slot;}}static ptr<const int> g(ptr<int> values){unsafe{return &*values;}}}",
    )
    .unwrap();
    assert_eq!(
        formatted,
        "class A {\n    static ptr<int> f(ptr<int> values) {\n        unsafe {\n            ptr<int> slot = &mut *values;\n            *slot = *values + 1;\n            return slot;\n        }\n    }\n\n    static ptr<const int> g(ptr<int> values) {\n        unsafe {\n            return &*values;\n        }\n    }\n}\n"
    );
    let reparsed = format_source(FileId::new(0), &formatted).unwrap();
    assert_eq!(reparsed, formatted);
}

#[test]
fn formats_floating_point_casts() {
    let formatted = format_source(
        FileId::new(0),
        "class A{static int f(double value){return value as int;}static double g(int value){return value as double;}static float h(double value){return value as float;}static double k(float value){return value as double;}static u8 m(double value){return value as u8;}}",
    )
    .unwrap();
    assert_eq!(
        formatted,
        "class A {\n    static int f(double value) {\n        return value as int;\n    }\n\n    static double g(int value) {\n        return value as double;\n    }\n\n    static float h(double value) {\n        return value as float;\n    }\n\n    static double k(float value) {\n        return value as double;\n    }\n\n    static u8 m(double value) {\n        return value as u8;\n    }\n}\n"
    );
    let reparsed = format_source(FileId::new(0), &formatted).unwrap();
    assert_eq!(reparsed, formatted);
}

#[test]
fn comments_are_dropped_by_the_ast_baseline() {
    let formatted = format_source(FileId::new(0), "// leading\nclass A { /* inner */ }\n").unwrap();
    assert_eq!(formatted, "class A {}\n");
}
