//! Golden tests for the parser.
//!
//! Each case under `tests/golden/valid` has a `.tgl` source file and a
//! matching `.ast` file holding the deterministic, span-free dump from
//! `tegal_ast::dump::unit`. Each case under `tests/golden/invalid` has a
//! `.tgl` source file and a matching `.diag` file describing every diagnostic
//! by severity, stable code, line:column, message, notes, and suggestions.
//!
//! Run `UPDATE_GOLDEN=1 cargo test -p tegal-parser --test golden` to
//! regenerate the expected files after an intentional change.

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use tegal_diagnostics::Diagnostic;
use tegal_parser::parse;
use tegal_source::{FileId, SourceMap};

fn golden_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("golden")
}

fn tgl_files(directory: &Path) -> Vec<PathBuf> {
    let mut files: Vec<_> = fs::read_dir(directory)
        .unwrap_or_else(|error| panic!("failed to read {}: {error}", directory.display()))
        .map(|entry| entry.expect("directory entry").path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "tgl"))
        .collect();
    files.sort();
    files
}

fn expected_files(directory: &Path, extension: &str) -> Vec<PathBuf> {
    let mut files: Vec<_> = fs::read_dir(directory)
        .unwrap_or_else(|error| panic!("failed to read {}: {error}", directory.display()))
        .map(|entry| entry.expect("directory entry").path())
        .filter(|path| path.extension().is_some_and(|value| value == extension))
        .collect();
    files.sort();
    files
}

fn update_golden_enabled() -> bool {
    std::env::var_os("UPDATE_GOLDEN").is_some_and(|value| {
        let value = value.to_string_lossy();
        let value = value.trim();
        !value.is_empty() && value != "0" && !value.eq_ignore_ascii_case("false")
    })
}

fn check_golden(expected_path: &Path, actual: &str) {
    if update_golden_enabled() {
        fs::write(expected_path, actual)
            .unwrap_or_else(|error| panic!("failed to write {}: {error}", expected_path.display()));
        return;
    }
    let expected = fs::read_to_string(expected_path).unwrap_or_else(|error| {
        panic!(
            "failed to read {} ({error}); run with UPDATE_GOLDEN=1 to create it",
            expected_path.display()
        )
    });
    assert_eq!(
        actual,
        expected,
        "golden mismatch for {}; run with UPDATE_GOLDEN=1 if the change is intentional",
        expected_path.display()
    );
}

#[test]
fn valid_cases_match_their_ast_dumps() {
    let directory = golden_root().join("valid");
    let files = tgl_files(&directory);
    assert!(!files.is_empty(), "no valid golden cases found");
    for file in files {
        let source = fs::read_to_string(&file).expect("read source");
        let parsed = parse(FileId::new(0), &source);
        assert!(
            parsed.diagnostics().is_empty(),
            "{} should parse without diagnostics: {:?}",
            file.display(),
            parsed.diagnostics()
        );
        let actual = tegal_ast::dump::unit(parsed.unit());
        check_golden(&file.with_extension("ast"), &actual);
    }
}

#[test]
fn invalid_cases_match_their_diagnostic_listings() {
    let directory = golden_root().join("invalid");
    let files = tgl_files(&directory);
    assert!(!files.is_empty(), "no invalid golden cases found");
    for file in files {
        let source = fs::read_to_string(&file).expect("read source");
        let parsed = parse(FileId::new(0), &source);
        assert!(
            !parsed.diagnostics().is_empty(),
            "{} should produce diagnostics",
            file.display()
        );
        let actual = render_diagnostics(&source, parsed.diagnostics());
        check_golden(&file.with_extension("diag"), &actual);
    }
}

#[test]
fn no_stale_golden_files_exist() {
    for (kind, extension) in [("valid", "ast"), ("invalid", "diag")] {
        let directory = golden_root().join(kind);
        let sources: Vec<_> = tgl_files(&directory)
            .into_iter()
            .map(|path| path.with_extension(extension))
            .collect();
        for expected in expected_files(&directory, extension) {
            assert!(
                sources.contains(&expected),
                "stale golden file without source: {}",
                expected.display()
            );
        }
    }
}

fn render_diagnostics(source: &str, diagnostics: &[Diagnostic]) -> String {
    let mut sources = SourceMap::new();
    let file = sources
        .add_file("case.tgl", source)
        .expect("source fits the source map");
    let mut output = String::new();
    for diagnostic in diagnostics {
        let code = diagnostic.code().as_str();
        let severity = diagnostic.severity().label();
        match diagnostic.primary_span() {
            Some(span) => {
                let position = sources
                    .file(file)
                    .and_then(|source_file| source_file.line_col(span.start()))
                    .expect("primary span resolves to a line");
                let _ = writeln!(
                    output,
                    "{severity}[{code}] {}:{}: {}",
                    position.line(),
                    position.column(),
                    diagnostic.message()
                );
            }
            None => {
                let _ = writeln!(output, "{severity}[{code}]: {}", diagnostic.message());
            }
        }
        for related in diagnostic.related() {
            let position = sources
                .file(file)
                .and_then(|source_file| source_file.line_col(related.span().start()));
            match position {
                Some(position) => {
                    let _ = writeln!(
                        output,
                        "  related {}:{}: {}",
                        position.line(),
                        position.column(),
                        related.message()
                    );
                }
                None => {
                    let _ = writeln!(output, "  related: {}", related.message());
                }
            }
        }
        for note in diagnostic.notes() {
            let _ = writeln!(output, "  note: {note}");
        }
        for suggestion in diagnostic.suggestions() {
            let _ = writeln!(output, "  help: {}", suggestion.message());
        }
    }
    output
}
