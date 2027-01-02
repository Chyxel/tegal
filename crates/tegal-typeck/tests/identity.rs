//! Definition identity tests (ADR 0037).

use tegal_hir::HirUnit;
use tegal_hir::identity::{DefinitionTable, IdentityError};
use tegal_parser::parse;
use tegal_source::FileId;
use tegal_typeck::check_program;

fn lower(sources: &[&str]) -> HirUnit {
    let units: Vec<_> = sources
        .iter()
        .zip(0..)
        .map(|(source, index)| {
            let (ast, diagnostics) = parse(FileId::new(index), source).into_parts();
            assert!(diagnostics.is_empty(), "parse diagnostics: {diagnostics:?}");
            ast
        })
        .collect();
    let (unit, diagnostics) = check_program(&units).into_parts();
    assert!(diagnostics.is_empty(), "diagnostics: {diagnostics:?}");
    unit
}

fn paths(unit: &HirUnit) -> Vec<String> {
    let table = DefinitionTable::build(unit).expect("unique definitions");
    table.iter().map(|(path, _)| path.to_string()).collect()
}

const COUNTER: &str = "package app; public class Counter { int value; \
    public Counter() {} public int next() { return 1; } }";
const OTHER: &str = "package lib; public class Other { public void run() {} }";

#[test]
fn names_types_fields_methods_and_constructors() {
    assert_eq!(
        paths(&lower(&[COUNTER])),
        [
            "app::Counter",
            "app::Counter::field:value",
            "app::Counter::method:next",
            "app::Counter::constructor",
        ]
    );
}

#[test]
fn paths_survive_renumbering_while_ids_do_not() {
    let forward = lower(&[COUNTER, OTHER]);
    let reversed = lower(&[OTHER, COUNTER]);
    assert_eq!(paths(&forward), paths(&reversed));

    let forward = DefinitionTable::build(&forward).expect("table");
    let reversed = DefinitionTable::build(&reversed).expect("table");
    assert!(
        forward
            .iter()
            .any(|(path, id)| reversed.get(path) != Some(id)),
        "reordering files should renumber at least one ID"
    );
}

#[test]
fn body_edits_keep_identity_and_renames_change_it() {
    let before = paths(&lower(&[COUNTER]));
    let body = COUNTER.replace("return 1;", "return 2;");
    assert_eq!(before, paths(&lower(&[&body])));
    let renamed = COUNTER.replace("next()", "advance()");
    assert_ne!(before, paths(&lower(&[&renamed])));
}

#[test]
fn duplicate_paths_are_rejected_not_merged() {
    let mut unit = lower(&[COUNTER]);
    let copy = unit.functions[0].clone();
    unit.functions.push(copy);
    assert!(matches!(
        DefinitionTable::build(&unit),
        Err(IdentityError::Duplicate(_))
    ));
}
