//! Dependency graph tests (ADR 0039).

use tegal_incremental::dependencies::dependency_graph;
use tegal_parser::parse;
use tegal_source::FileId;
use tegal_typeck::check;

const SOURCE: &str = "public class Box { public int value; public Box() {} \
    public int get() { return this.value; } } \
    public class Use { public int run() { Box box = new Box(); return box.get(); } \
    public int alone() { return 1; } }";

fn dependencies(of: &str) -> Vec<String> {
    let (ast, diagnostics) = parse(FileId::new(0), SOURCE).into_parts();
    assert!(diagnostics.is_empty(), "parse diagnostics: {diagnostics:?}");
    let (unit, diagnostics) = check(&ast).into_parts();
    assert!(diagnostics.is_empty(), "diagnostics: {diagnostics:?}");
    let graph = dependency_graph(&unit).expect("graph");
    let (_, targets) = graph
        .iter()
        .find(|(path, _)| path.to_string() == of)
        .expect("definition");
    targets.iter().map(ToString::to_string).collect()
}

#[test]
fn a_body_depends_on_what_it_constructs_and_calls() {
    assert_eq!(
        dependencies("Use::method:run"),
        ["Box", "Box::method:get", "Box::constructor", "Use"]
    );
}

#[test]
fn a_field_read_is_an_edge() {
    assert_eq!(dependencies("Box::method:get"), ["Box", "Box::field:value"]);
}

#[test]
fn unrelated_definitions_are_not_dependencies() {
    assert_eq!(dependencies("Use::method:alone"), ["Use"]);
}
