//! Signature tracking tests (ADR 0040).

use tegal_hir::HirUnit;
use tegal_incremental::content_hashes;
use tegal_incremental::signature::{signature_dependencies, signature_hashes};
use tegal_parser::parse;
use tegal_source::FileId;
use tegal_typeck::check;

const BASE: &str = "public class Box {} public class Use { \
    public int run() { Box box = new Box(); return 1; } \
    public Box make() { return new Box(); } }";

fn lower(source: &str) -> HirUnit {
    let (ast, diagnostics) = parse(FileId::new(0), source).into_parts();
    assert!(diagnostics.is_empty(), "parse diagnostics: {diagnostics:?}");
    let (unit, diagnostics) = check(&ast).into_parts();
    assert!(diagnostics.is_empty(), "diagnostics: {diagnostics:?}");
    unit
}

#[test]
fn a_body_edit_changes_content_but_not_signature() {
    let edited = BASE.replace("return 1;", "return 2;");
    let (before, after) = (lower(BASE), lower(&edited));
    assert_ne!(
        content_hashes(&before, |_| Some(BASE)).expect("hashes"),
        content_hashes(&after, |_| Some(edited.as_str())).expect("hashes")
    );
    assert_eq!(
        signature_hashes(&before, |_| Some(BASE)).expect("hashes"),
        signature_hashes(&after, |_| Some(edited.as_str())).expect("hashes")
    );
}

#[test]
fn a_return_type_edit_changes_the_signature() {
    let edited = BASE.replace("int run", "long run");
    assert_ne!(
        signature_hashes(&lower(BASE), |_| Some(BASE)).expect("hashes"),
        signature_hashes(&lower(&edited), |_| Some(edited.as_str())).expect("hashes")
    );
}

#[test]
fn body_references_are_not_signature_dependencies() {
    let graph = signature_dependencies(&lower(BASE)).expect("graph");
    let of = |wanted: &str| -> Vec<String> {
        let (_, targets) = graph
            .iter()
            .find(|(path, _)| path.to_string() == wanted)
            .expect("definition");
        targets.iter().map(ToString::to_string).collect()
    };
    assert_eq!(of("Use::method:run"), ["Use"]);
    assert_eq!(of("Use::method:make"), ["Box", "Use"]);
}
