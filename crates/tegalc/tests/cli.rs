//! Integration tests for the `tegalc` command-line interface.

use std::path::PathBuf;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

fn tegalc() -> Command {
    Command::new(env!("CARGO_BIN_EXE_tegalc"))
}

fn temp_source(name: &str, contents: &str) -> PathBuf {
    let mut path = std::env::temp_dir();
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    path.push(format!("tegalc-test-{}-{nanos}-{name}", std::process::id()));
    std::fs::write(&path, contents).unwrap();
    path
}

#[test]
fn version_flag_exits_successfully() {
    let output = tegalc().arg("--version").output().unwrap();

    assert!(output.status.success());
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        format!("tegalc {}\n", env!("CARGO_PKG_VERSION"))
    );
}

#[test]
fn help_lists_the_check_command() {
    let output = tegalc().arg("--help").output().unwrap();

    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(stdout.contains("check <FILE>..."));
    assert!(stdout.contains("fmt [--check | --write] <FILE>..."));
}

#[test]
fn unknown_argument_exits_with_usage_error() {
    let output = tegalc().arg("--unknown").output().unwrap();

    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.contains("unrecognized argument '--unknown'"));
}

#[test]
fn check_accepts_valid_source() {
    let path = temp_source(
        "valid.tgl",
        "package com.example;\npublic class Main {\n    public static void main(String[] args) {\n        System.out.println(\"Hello, Tegal!\");\n    }\n}\n",
    );

    let output = tegalc().arg("check").arg(&path).output().unwrap();
    std::fs::remove_file(&path).unwrap();

    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stdout.is_empty());
    assert!(output.stderr.is_empty());
}

#[test]
fn check_reports_syntax_diagnostics_with_exit_code_one() {
    let path = temp_source("invalid.tgl", "class A { int ; }");

    let output = tegalc().arg("check").arg(&path).output().unwrap();
    std::fs::remove_file(&path).unwrap();

    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.contains("error[TGL-E1000]: expected member name"));
    assert!(stderr.contains("invalid.tgl:1:15"));
}

#[test]
fn check_reports_missing_files_with_exit_code_two() {
    let mut path = std::env::temp_dir();
    path.push("tegalc-missing-source-file.tgl");
    let _ = std::fs::remove_file(&path);

    let output = tegalc().arg("check").arg(&path).output().unwrap();

    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.contains("failed to read"));
}

#[test]
fn check_without_files_reports_usage() {
    let output = tegalc().arg("check").output().unwrap();

    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.contains("'check' requires at least one source file"));
}

const CANONICAL: &str = "package app;\n\nclass A {\n    int x = 1;\n}\n";

#[test]
fn fmt_prints_canonical_source() {
    let path = temp_source("fmt-print.tgl", "package app;class A{int x=1;}");

    let output = tegalc().arg("fmt").arg(&path).output().unwrap();
    std::fs::remove_file(&path).unwrap();

    assert!(output.status.success());
    assert_eq!(String::from_utf8(output.stdout).unwrap(), CANONICAL);
    assert!(output.stderr.is_empty());
}

#[test]
fn fmt_check_reports_unformatted_and_accepts_formatted_files() {
    let unformatted = temp_source("fmt-check-bad.tgl", "package app;class A{int x=1;}");
    let output = tegalc()
        .args(["fmt", "--check"])
        .arg(&unformatted)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(
        String::from_utf8(output.stderr)
            .unwrap()
            .contains("not canonically formatted")
    );
    std::fs::remove_file(&unformatted).unwrap();

    let formatted = temp_source("fmt-check-good.tgl", CANONICAL);
    let output = tegalc()
        .args(["fmt", "--check"])
        .arg(&formatted)
        .output()
        .unwrap();
    std::fs::remove_file(&formatted).unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stderr.is_empty());
}

#[test]
fn fmt_write_rewrites_files_in_place() {
    let path = temp_source("fmt-write.tgl", "package app;class A{int x=1;}");

    let output = tegalc()
        .args(["fmt", "--write"])
        .arg(&path)
        .output()
        .unwrap();
    let contents = std::fs::read_to_string(&path).unwrap();
    std::fs::remove_file(&path).unwrap();

    assert!(output.status.success());
    assert!(output.stdout.is_empty());
    assert_eq!(contents, CANONICAL);
}

#[test]
fn fmt_write_refuses_files_with_comments() {
    let original = "// keep me\nclass A {}\n";
    let path = temp_source("fmt-write-comment.tgl", original);

    let output = tegalc()
        .args(["fmt", "--write"])
        .arg(&path)
        .output()
        .unwrap();
    let contents = std::fs::read_to_string(&path).unwrap();
    std::fs::remove_file(&path).unwrap();

    assert_eq!(output.status.code(), Some(1));
    assert!(
        String::from_utf8(output.stderr)
            .unwrap()
            .contains("contains comments")
    );
    assert_eq!(contents, original);
}

#[test]
fn fmt_reports_syntax_diagnostics_with_exit_code_one() {
    let path = temp_source("fmt-invalid.tgl", "class A {\n");

    let output = tegalc().arg("fmt").arg(&path).output().unwrap();
    std::fs::remove_file(&path).unwrap();

    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    assert!(
        String::from_utf8(output.stderr)
            .unwrap()
            .contains("TGL-E1000")
    );
}

#[test]
fn fmt_reports_missing_files_with_exit_code_two() {
    let mut path = std::env::temp_dir();
    path.push("tegalc-fmt-missing-source-file.tgl");
    let _ = std::fs::remove_file(&path);

    let output = tegalc().arg("fmt").arg(&path).output().unwrap();

    assert_eq!(output.status.code(), Some(2));
    assert!(
        String::from_utf8(output.stderr)
            .unwrap()
            .contains("failed to read")
    );
}

#[test]
fn fmt_without_files_reports_usage() {
    let output = tegalc().arg("fmt").output().unwrap();

    assert_eq!(output.status.code(), Some(2));
    assert!(
        String::from_utf8(output.stderr)
            .unwrap()
            .contains("'fmt' requires at least one source file")
    );
}
