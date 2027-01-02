//! Content hash tests (ADR 0038).

use std::collections::BTreeMap;

use tegal_incremental::{ContentHash, HashError, content_hashes};
use tegal_parser::parse;
use tegal_source::FileId;
use tegal_typeck::check;

fn hashes(source: &str) -> BTreeMap<String, ContentHash> {
    let (ast, diagnostics) = parse(FileId::new(0), source).into_parts();
    assert!(diagnostics.is_empty(), "parse diagnostics: {diagnostics:?}");
    let (unit, diagnostics) = check(&ast).into_parts();
    assert!(diagnostics.is_empty(), "diagnostics: {diagnostics:?}");
    content_hashes(&unit, |_| Some(source))
        .expect("hashes")
        .into_iter()
        .map(|(path, hash)| (path.to_string(), hash))
        .collect()
}

const BASE: &str = "public class Counter { private int value; \
    public int next() { return 1; } public int other() { return 2; } }";

fn changed(from: &str, to: &str) -> Vec<String> {
    let before = hashes(BASE);
    let after = hashes(&BASE.replacen(from, to, 1));
    assert_eq!(before.len(), after.len());
    before
        .into_iter()
        .filter(|(path, hash)| after.get(path) != Some(hash))
        .map(|(path, _)| path)
        .collect()
}

#[test]
fn trivia_and_member_order_do_not_change_hashes() {
    assert!(changed("return 1;", "/* note */\n    return   1; // one\n").is_empty());
    let reordered = "public class Counter { public int other() { return 2; } \
        public int next() { return 1; } private int value; }";
    assert_eq!(hashes(BASE), hashes(reordered));
}

#[test]
fn a_body_edit_changes_only_that_method() {
    assert_eq!(changed("return 1;", "return 3;"), ["Counter::method:next"]);
}

#[test]
fn member_modifiers_belong_to_the_member() {
    assert_eq!(
        changed("private int", "public int"),
        ["Counter::field:value"]
    );
    assert_eq!(
        changed("public int next", "@NoHeap public int next"),
        ["Counter::method:next"]
    );
}

#[test]
fn a_header_edit_changes_only_the_type() {
    assert_eq!(changed("public class", "public final class"), ["Counter"]);
}

#[test]
fn missing_source_is_an_error() {
    let (ast, _) = parse(FileId::new(0), BASE).into_parts();
    let (unit, _) = check(&ast).into_parts();
    assert!(matches!(
        content_hashes(&unit, |_| None),
        Err(HashError::Source(_))
    ));
}
