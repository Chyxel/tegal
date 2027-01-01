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
fn comments_are_dropped_by_the_ast_baseline() {
    let formatted = format_source(FileId::new(0), "// leading\nclass A { /* inner */ }\n").unwrap();
    assert_eq!(formatted, "class A {}\n");
}
