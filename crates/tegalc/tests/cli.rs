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

fn temp_dir(name: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir =
        std::env::temp_dir().join(format!("tegalc-test-{}-{nanos}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn version_flag_exits_successfully() {
    let output = tegalc().arg("--version").output().unwrap();

    assert!(output.status.success());
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "tegalc pre-alpha-0.00.1\n"
    );
}

#[test]
fn help_lists_the_check_command() {
    let output = tegalc().arg("--help").output().unwrap();

    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(stdout.contains("check <FILE>..."));
    assert!(stdout.contains("hir <FILE>..."));
    assert!(stdout.contains("mir <FILE>..."));
    assert!(stdout.contains("build <FILE>..."));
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
fn check_reports_semantic_diagnostics_with_exit_code_one() {
    let path = temp_source(
        "semantic-error.tgl",
        "class A {\n    void f() {\n        int x = \"text\";\n    }\n}\n",
    );

    let output = tegalc().arg("check").arg(&path).output().unwrap();
    std::fs::remove_file(&path).unwrap();

    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.contains("error[TGL-E2006]"), "stderr: {stderr}");
    assert!(
        stderr.contains("semantic-error.tgl:3:17"),
        "stderr: {stderr}"
    );
}

#[test]
fn check_json_format_reports_empty_diagnostics_for_valid_source() {
    let path = temp_source(
        "json-valid.tgl",
        "package com.example;\npublic class Main {\n    public static void main(String[] args) {\n        System.out.println(\"Hello, Tegal!\");\n    }\n}\n",
    );

    let output = tegalc()
        .args(["check", "--format=json"])
        .arg(&path)
        .output()
        .unwrap();
    std::fs::remove_file(&path).unwrap();

    assert!(output.status.success());
    assert!(output.stderr.is_empty());
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "{\"schemaVersion\":1,\"diagnostics\":[]}\n"
    );
}

#[test]
fn check_json_format_emits_versioned_semantic_diagnostics() {
    let path = temp_source(
        "json-semantic-error.tgl",
        "class A {\n    void f() {\n        int x = \"text\";\n    }\n}\n",
    );

    let output = tegalc()
        .args(["check", "--format=json"])
        .arg(&path)
        .output()
        .unwrap();
    std::fs::remove_file(&path).unwrap();

    assert_eq!(output.status.code(), Some(1));
    assert!(output.stderr.is_empty());
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(
        stdout.starts_with("{\"schemaVersion\":1,\"diagnostics\":[{"),
        "stdout: {stdout}"
    );
    assert!(
        stdout.contains("\"code\":\"TGL-E2006\""),
        "stdout: {stdout}"
    );
    assert!(
        stdout.contains("\"severity\":\"error\""),
        "stdout: {stdout}"
    );
    assert!(
        stdout.contains("\"range\":{\"start\":{\"line\":3,\"column\":17}"),
        "stdout: {stdout}"
    );
    assert!(stdout.contains("\"related\":[]"), "stdout: {stdout}");
    assert!(stdout.contains("\"notes\":[]"), "stdout: {stdout}");
    assert!(stdout.contains("\"suggestions\":[]"), "stdout: {stdout}");
    assert!(stdout.ends_with("}]}\n"), "stdout: {stdout}");
}

#[test]
fn check_json_format_emits_parse_diagnostics_without_semantic_analysis() {
    let path = temp_source("json-parse-error.tgl", "class A { int ; }");

    let output = tegalc()
        .args(["check", "--format=json"])
        .arg(&path)
        .output()
        .unwrap();
    std::fs::remove_file(&path).unwrap();

    assert_eq!(output.status.code(), Some(1));
    assert!(output.stderr.is_empty());
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(
        stdout.starts_with("{\"schemaVersion\":1,\"diagnostics\":[{"),
        "stdout: {stdout}"
    );
    assert!(
        stdout.contains("\"code\":\"TGL-E1000\""),
        "stdout: {stdout}"
    );
    assert!(!stdout.contains("TGL-E2"), "stdout: {stdout}");
}

#[test]
fn check_json_format_keeps_exit_code_two_for_missing_files() {
    let mut path = std::env::temp_dir();
    path.push("tegalc-json-missing-source-file.tgl");
    let _ = std::fs::remove_file(&path);

    let output = tegalc()
        .args(["check", "--format=json"])
        .arg(&path)
        .output()
        .unwrap();

    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.contains("failed to read"));
}

#[test]
fn check_does_not_run_semantic_analysis_after_parse_errors() {
    let path = temp_source("parse-error-only.tgl", "class A { int ; }");

    let output = tegalc().arg("check").arg(&path).output().unwrap();
    std::fs::remove_file(&path).unwrap();

    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.contains("TGL-E1000"), "stderr: {stderr}");
    assert!(!stderr.contains("TGL-E2"), "stderr: {stderr}");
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
fn hir_prints_typed_hir_for_valid_source() {
    let path = temp_source(
        "hir-valid.tgl",
        "class A {\n    int f() {\n        var x = 1;\n        return x;\n    }\n}\n",
    );

    let output = tegalc().arg("hir").arg(&path).output().unwrap();
    std::fs::remove_file(&path).unwrap();

    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(stdout.starts_with("hir\n"));
    assert!(stdout.contains("class A #0"));
    assert!(stdout.contains("function #0 A.f()"));
    assert!(stdout.contains("local #0 x: int = int(1): int"));
    assert!(stdout.contains("return local#0: int"));
    assert!(output.stderr.is_empty());
}

#[test]
fn hir_dumps_unsafe_annotations_and_blocks() {
    let path = temp_source(
        "hir-unsafe.tgl",
        "class A {\n    @Unsafe\n    int raw() {\n        unsafe {\n            return 1;\n        }\n    }\n}\n",
    );

    let output = tegalc().arg("hir").arg(&path).output().unwrap();
    std::fs::remove_file(&path).unwrap();

    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(
        stdout.contains("function #0 A.raw unsafe(): int"),
        "{stdout}"
    );
    assert!(stdout.contains("unsafe\n"), "{stdout}");
    assert!(stdout.contains("return int(1): int"), "{stdout}");
    assert!(output.stderr.is_empty());
}

#[test]
fn hir_reports_semantic_diagnostics_without_printing_a_dump() {
    let path = temp_source(
        "hir-invalid.tgl",
        "class A {\n    void f() {\n        int x = missing;\n    }\n}\n",
    );

    let output = tegalc().arg("hir").arg(&path).output().unwrap();
    std::fs::remove_file(&path).unwrap();

    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.contains("TGL-E2007"), "stderr: {stderr}");
}

#[test]
fn hir_reports_missing_files_with_exit_code_two() {
    let mut path = std::env::temp_dir();
    path.push("tegalc-hir-missing-source-file.tgl");
    let _ = std::fs::remove_file(&path);

    let output = tegalc().arg("hir").arg(&path).output().unwrap();

    assert_eq!(output.status.code(), Some(2));
    assert!(
        String::from_utf8(output.stderr)
            .unwrap()
            .contains("failed to read")
    );
}

#[test]
fn hir_without_files_reports_usage() {
    let output = tegalc().arg("hir").output().unwrap();

    assert_eq!(output.status.code(), Some(2));
    assert!(
        String::from_utf8(output.stderr)
            .unwrap()
            .contains("'hir' requires at least one source file")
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

#[test]
fn mir_prints_mir_for_valid_source() {
    let path = temp_source(
        "mir-valid.tgl",
        "public class Main {\n    public static void main(String[] args) {\n        System.out.println(\"Hello, Tegal!\");\n    }\n}\n",
    );

    let output = tegalc().arg("mir").arg(&path).output().unwrap();
    std::fs::remove_file(&path).unwrap();

    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(stdout.starts_with("mir\n"), "stdout: {stdout}");
    assert!(stdout.contains("function #0 tegal_fn_0 Main.main(local#0: ref): void"));
    assert!(stdout.contains("println local#"));
    assert!(stdout.contains("function #2 main <entry wrapper>(): int exported"));
    assert!(output.stderr.is_empty());
}

#[test]
fn mir_reports_lowering_diagnostics_with_exit_code_one() {
    let path = temp_source(
        "mir-no-main.tgl",
        "class Helper {\n    static void helper() {}\n}\n",
    );

    let output = tegalc().arg("mir").arg(&path).output().unwrap();
    std::fs::remove_file(&path).unwrap();

    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.contains("error[TGL-E3002]"), "stderr: {stderr}");
    assert!(stderr.contains("no 'main' function"), "stderr: {stderr}");
}

#[test]
fn mir_reports_missing_files_with_exit_code_two() {
    let mut path = std::env::temp_dir();
    path.push("tegalc-mir-missing-source-file.tgl");
    let _ = std::fs::remove_file(&path);

    let output = tegalc().arg("mir").arg(&path).output().unwrap();

    assert_eq!(output.status.code(), Some(2));
    assert!(
        String::from_utf8(output.stderr)
            .unwrap()
            .contains("failed to read")
    );
}

#[test]
fn mir_without_files_reports_usage() {
    let output = tegalc().arg("mir").output().unwrap();

    assert_eq!(output.status.code(), Some(2));
    assert!(
        String::from_utf8(output.stderr)
            .unwrap()
            .contains("'mir' requires at least one source file")
    );
}

const HELLO_PROGRAM: &str = "public class Main {\n    public static void main(String[] args) {\n        System.out.println(\"Hello, Tegal!\");\n    }\n}\n";

const SUM_PROGRAM: &str = "class Main {\n    static int sum(int n) {\n        int total = 0;\n        int i = 1;\n        while (i <= n) {\n            total = total + i;\n            i = i + 1;\n        }\n        return total;\n    }\n\n    public static void main(String[] args) {\n        System.out.println(sum(10));\n    }\n}\n";

fn exe_name(stem: &str) -> String {
    format!("{stem}{}", std::env::consts::EXE_SUFFIX)
}

#[test]
fn build_compiles_and_runs_a_native_hello_world() {
    if !tegal_linker::linker_available() {
        return;
    }
    let dir = temp_dir("build-hello");
    let source = dir.join("Hello.tgl");
    let executable = dir.join(exe_name("hello"));
    std::fs::write(&source, HELLO_PROGRAM).unwrap();

    let output = tegalc()
        .arg("build")
        .arg(&source)
        .arg("-o")
        .arg(&executable)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stdout.is_empty());
    assert!(output.stderr.is_empty());

    let run = Command::new(&executable).output().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(run.status.success());
    assert_eq!(run.stdout, b"Hello, Tegal!\n");
    assert!(run.stderr.is_empty());
}

#[test]
fn build_compiles_and_runs_a_program_with_helper_calls_and_loops() {
    if !tegal_linker::linker_available() {
        return;
    }
    let dir = temp_dir("build-sum");
    let source = dir.join("Sum.tgl");
    let executable = dir.join(exe_name("sum"));
    std::fs::write(&source, SUM_PROGRAM).unwrap();

    let output = tegalc()
        .arg("build")
        .arg(&source)
        .arg("-o")
        .arg(&executable)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let run = Command::new(&executable).output().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(run.status.success());
    assert_eq!(run.stdout, b"55\n");
}

#[test]
fn build_with_debug_flag_links_and_runs_a_debug_object() {
    if !tegal_linker::linker_available() {
        return;
    }
    let dir = temp_dir("build-debug");
    let source = dir.join("DebugFlag.tgl");
    let executable = dir.join(exe_name("debug-flag"));
    std::fs::write(&source, HELLO_PROGRAM).unwrap();

    for flag in ["-g", "--debug"] {
        let output = tegalc()
            .arg("build")
            .arg(flag)
            .arg(&source)
            .arg("-o")
            .arg(&executable)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{flag} stderr: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let run = Command::new(&executable).output().unwrap();
        assert!(run.status.success());
        assert_eq!(run.stdout, b"Hello, Tegal!\n");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn build_with_debug_flag_preserves_dwarf_sections_in_the_linked_executable() {
    if !tegal_linker::linker_available() {
        return;
    }
    let dir = temp_dir("build-debug-sections");
    let source = dir.join("DebugSections.tgl");
    let executable = dir.join(exe_name("debug-sections"));
    std::fs::write(&source, HELLO_PROGRAM).unwrap();

    let output = tegalc()
        .arg("build")
        .arg("-g")
        .arg(&source)
        .arg("-o")
        .arg(&executable)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let bytes = std::fs::read(&executable).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    for section in ["debug_abbrev", "debug_info", "debug_line"] {
        let pattern = section.as_bytes();
        assert!(
            bytes.windows(pattern.len()).any(|window| window == pattern),
            "linked debug executable is missing the {section} section"
        );
    }
}

#[test]
fn build_defaults_to_the_build_directory() {
    if !tegal_linker::linker_available() {
        return;
    }
    let dir = temp_dir("build-default");
    let source = dir.join("App.tgl");
    std::fs::write(
        &source,
        "class Main {\n    public static void main(String[] args) {\n        System.out.println(7);\n    }\n}\n",
    )
    .unwrap();

    let output = tegalc()
        .current_dir(&dir)
        .arg("build")
        .arg(&source)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let executable = dir.join("build").join(exe_name("App"));
    assert!(
        executable.is_file(),
        "expected default output at {}",
        executable.display()
    );

    let run = Command::new(&executable).output().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(run.status.success());
    assert_eq!(run.stdout, b"7\n");
}

#[test]
fn build_reports_codegen_diagnostics_without_writing_output() {
    let dir = temp_dir("build-no-main");
    let source = dir.join("NoMain.tgl");
    let executable = dir.join(exe_name("no-main"));
    std::fs::write(&source, "class A {\n    static void helper() {}\n}\n").unwrap();

    let output = tegalc()
        .arg("build")
        .arg(&source)
        .arg("-o")
        .arg(&executable)
        .output()
        .unwrap();
    let executable_exists = executable.exists();
    let _ = std::fs::remove_dir_all(&dir);

    assert_eq!(output.status.code(), Some(1));
    assert!(!executable_exists, "build must not write an executable");
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.contains("error[TGL-E3002]"), "stderr: {stderr}");
}

#[test]
fn build_reports_semantic_diagnostics_with_exit_code_one() {
    let dir = temp_dir("build-semantic");
    let source = dir.join("Bad.tgl");
    let executable = dir.join(exe_name("bad"));
    std::fs::write(
        &source,
        "class A {\n    void f() {\n        int x = \"text\";\n    }\n}\n",
    )
    .unwrap();

    let output = tegalc()
        .arg("build")
        .arg(&source)
        .arg("-o")
        .arg(&executable)
        .output()
        .unwrap();
    let executable_exists = executable.exists();
    let _ = std::fs::remove_dir_all(&dir);

    assert_eq!(output.status.code(), Some(1));
    assert!(!executable_exists);
    assert!(
        String::from_utf8(output.stderr)
            .unwrap()
            .contains("TGL-E2006")
    );
}

#[test]
fn build_reports_missing_files_with_exit_code_two() {
    let mut path = std::env::temp_dir();
    path.push("tegalc-build-missing-source-file.tgl");
    let _ = std::fs::remove_file(&path);

    let output = tegalc().arg("build").arg(&path).output().unwrap();

    assert_eq!(output.status.code(), Some(2));
    assert!(
        String::from_utf8(output.stderr)
            .unwrap()
            .contains("failed to read")
    );
}

#[test]
fn build_without_source_reports_usage() {
    let output = tegalc().arg("build").output().unwrap();

    assert_eq!(output.status.code(), Some(2));
    assert!(
        String::from_utf8(output.stderr)
            .unwrap()
            .contains("'build' requires a source file")
    );
}

const MATH_SOURCE: &str = "package app;\n\npublic class Math {\n    public static int add(int left, int right) {\n        return left + right;\n    }\n}\n";
const MULTI_FILE_MAIN: &str = "package app;\n\nimport app.Math;\n\npublic class Main {\n    public static void main(String[] args) {\n        int sum = Math.add(20, 22);\n        System.out.println(sum);\n    }\n}\n";

#[test]
fn check_hir_and_mir_resolve_imports_across_files() {
    let dir = temp_dir("multi-check");
    let math = dir.join("Math.tgl");
    let main = dir.join("Main.tgl");
    std::fs::write(&math, MATH_SOURCE).unwrap();
    std::fs::write(&main, MULTI_FILE_MAIN).unwrap();

    let success = tegalc()
        .arg("check")
        .arg(&main)
        .arg(&math)
        .output()
        .unwrap();
    assert!(
        success.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&success.stderr)
    );

    let single = tegalc().arg("check").arg(&main).output().unwrap();
    assert_eq!(single.status.code(), Some(1));
    let stderr = String::from_utf8(single.stderr).unwrap();
    assert!(stderr.contains("TGL-E2016"), "stderr: {stderr}");
    assert!(stderr.contains("app.Math"), "stderr: {stderr}");

    let hir = tegalc().arg("hir").arg(&math).arg(&main).output().unwrap();
    assert!(
        hir.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&hir.stderr)
    );
    let dump = String::from_utf8(hir.stdout).unwrap();
    assert!(dump.contains("module #0 package app\n"));
    assert!(dump.contains("module #1 package app\n"));
    assert!(dump.contains("  import app.Math\n"));
    assert!(dump.contains("class Math #0 public\n"));
    assert!(dump.contains("class Main #1 public\n"));

    let mir = tegalc().arg("mir").arg(&math).arg(&main).output().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        mir.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&mir.stderr)
    );
    let dump = String::from_utf8(mir.stdout).unwrap();
    assert!(dump.contains("function #0 tegal_fn_0 Math.add"), "{dump}");
    assert!(dump.contains("Main.main"), "{dump}");
    assert!(dump.contains("<entry wrapper>"), "{dump}");
}

#[test]
fn check_reports_non_public_types_across_files() {
    let dir = temp_dir("multi-visibility");
    let hidden = dir.join("Hidden.tgl");
    let main = dir.join("Main.tgl");
    std::fs::write(
        &hidden,
        "package app;\n\nclass Hidden {\n    static int secret() {\n        return 7;\n    }\n}\n",
    )
    .unwrap();
    std::fs::write(
        &main,
        "package app;\n\nclass Main {\n    int run() {\n        return Hidden.secret();\n    }\n}\n",
    )
    .unwrap();

    let output = tegalc()
        .arg("check")
        .arg(&hidden)
        .arg(&main)
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.contains("TGL-E2018"), "stderr: {stderr}");
    assert!(stderr.contains("Hidden"), "stderr: {stderr}");
}

#[test]
fn check_reports_member_visibility_errors_across_files() {
    let dir = temp_dir("member-visibility");
    let boxed = dir.join("Box.tgl");
    let main = dir.join("Main.tgl");
    std::fs::write(
        &boxed,
        "package app;\n\npublic class Box {\n    public int open;\n    private int hidden;\n}\n",
    )
    .unwrap();
    std::fs::write(
        &main,
        "package app;\n\nclass Main {\n    int run(Box box) {\n        return box.open;\n    }\n}\n",
    )
    .unwrap();

    let hir = tegalc().arg("hir").arg(&boxed).arg(&main).output().unwrap();
    assert!(
        hir.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&hir.stderr)
    );
    let dump = String::from_utf8(hir.stdout).unwrap();
    assert!(dump.contains("field #0 open: int public"), "{dump}");
    assert!(dump.contains("field #1 hidden: int private"), "{dump}");

    std::fs::write(
        &main,
        "package app;\n\nclass Main {\n    int run(Box box) {\n        return box.hidden;\n    }\n}\n",
    )
    .unwrap();
    let output = tegalc()
        .arg("check")
        .arg(&boxed)
        .arg(&main)
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.contains("TGL-E2019"), "stderr: {stderr}");
    assert!(stderr.contains("private"), "stderr: {stderr}");
    assert!(stderr.contains("declared here"), "stderr: {stderr}");
}

#[test]
fn build_compiles_and_runs_a_multi_file_program() {
    if !tegal_linker::linker_available() {
        return;
    }
    let dir = temp_dir("build-multi");
    let math = dir.join("Math.tgl");
    let main = dir.join("Main.tgl");
    let executable = dir.join(exe_name("multi"));
    std::fs::write(&math, MATH_SOURCE).unwrap();
    std::fs::write(&main, MULTI_FILE_MAIN).unwrap();

    let output = tegalc()
        .arg("build")
        .arg(&main)
        .arg(&math)
        .arg("-o")
        .arg(&executable)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let run = Command::new(&executable).output().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(run.status.success());
    assert_eq!(run.stdout, b"42\n");
    assert!(run.stderr.is_empty());
}

const ENUM_PROGRAM: &str = "\
enum Color {
    RED,
    GREEN,
    BLUE
}

class Main {
    static int code(Color color) {
        if (color == Color.RED) {
            return 1;
        }
        if (color == Color.GREEN) {
            return 2;
        }
        return 3;
    }

    public static void main(String[] args) {
        System.out.println(code(Color.GREEN));
        System.out.println(Color.BLUE == Color.BLUE);
    }
}
";

#[test]
fn build_compiles_and_runs_a_program_with_enums() {
    if !tegal_linker::linker_available() {
        return;
    }
    let dir = temp_dir("build-enum");
    let source = dir.join("Color.tgl");
    let executable = dir.join(exe_name("color"));
    std::fs::write(&source, ENUM_PROGRAM).unwrap();

    let output = tegalc()
        .arg("build")
        .arg(&source)
        .arg("-o")
        .arg(&executable)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let run = Command::new(&executable).output().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(run.status.success());
    assert_eq!(run.stdout, b"2\ntrue\n");
    assert!(run.stderr.is_empty());
}

const OOP_PROGRAM: &str = "\
interface Named {
    int tag();
}

abstract class Shape implements Named {
    protected int sides;
    static int created;

    Shape(int sides) {
        this.sides = sides;
        Shape.created = Shape.created + 1;
    }

    abstract int area();

    int sideCount() {
        return this.sides;
    }

    public int tag() {
        return 1;
    }
}

class Square extends Shape {
    private int side;

    Square(int side) {
        super(4);
        this.side = side;
    }

    int area() {
        return this.side * this.side;
    }

    public int tag() {
        return 2;
    }

    int parentTag() {
        return super.tag();
    }
}

class Rect extends Shape {
    private int width;
    private int height;

    Rect(int width, int height) {
        super(4);
        this.width = width;
        this.height = height;
    }

    int area() {
        return this.width * this.height;
    }
}

class Main {
    static int measure(Shape shape) {
        return shape.area();
    }

    public static void main(String[] args) {
        Square square = new Square(5);
        Shape rect = new Rect(3, 4);
        System.out.println(measure(square));
        System.out.println(measure(rect));
        System.out.println(square.sideCount());
        System.out.println(square.tag());
        System.out.println(square.parentTag());
        System.out.println(Shape.created);
    }
}
";

#[test]
fn build_compiles_and_runs_an_oop_program() {
    if !tegal_linker::linker_available() {
        return;
    }
    let dir = temp_dir("build-oop");
    let source = dir.join("Oop.tgl");
    let executable = dir.join(exe_name("oop"));
    std::fs::write(&source, OOP_PROGRAM).unwrap();

    let output = tegalc()
        .arg("build")
        .arg(&source)
        .arg("-o")
        .arg(&executable)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let run = Command::new(&executable).output().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(run.status.success());
    assert_eq!(run.stdout, b"25\n12\n4\n2\n1\n2\n");
    assert!(run.stderr.is_empty());
}

const STACK_OBJECT_PROGRAM: &str = "\
class Counter {
    int value;

    Counter(int start) {
        this.value = start;
    }

    int next() {
        this.value = this.value + 1;
        return this.value;
    }
}

class Main {
    public static void main(String[] args) {
        Counter counter = new Counter(3);
        System.out.println(counter.next());
        System.out.println(counter.value);
    }
}
";

#[test]
fn build_compiles_and_runs_stack_allocated_objects() {
    if !tegal_linker::linker_available() {
        return;
    }
    let dir = temp_dir("build-stack-object");
    let source = dir.join("StackObject.tgl");
    let executable = dir.join(exe_name("stack-object"));
    std::fs::write(&source, STACK_OBJECT_PROGRAM).unwrap();

    let output = tegalc()
        .arg("build")
        .arg(&source)
        .arg("-o")
        .arg(&executable)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let run = Command::new(&executable).output().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(run.status.success());
    assert_eq!(run.stdout, b"4\n4\n");
    assert!(run.stderr.is_empty());
}

const UNSAFE_BOUNDARY_PROGRAM: &str = "\
class Guard {
    @Unsafe
    static int raw(int x) {
        return x + 1;
    }

    static int safe(int x) {
        unsafe {
            return Guard.raw(x);
        }
    }
}

class Main {
    public static void main(String[] args) {
        System.out.println(Guard.safe(41));
    }
}
";

#[test]
fn build_compiles_and_runs_unsafe_boundary() {
    if !tegal_linker::linker_available() {
        return;
    }
    let dir = temp_dir("build-unsafe-boundary");
    let source = dir.join("UnsafeBoundary.tgl");
    let executable = dir.join(exe_name("unsafe-boundary"));
    std::fs::write(&source, UNSAFE_BOUNDARY_PROGRAM).unwrap();

    let output = tegalc()
        .arg("build")
        .arg(&source)
        .arg("-o")
        .arg(&executable)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let run = Command::new(&executable).output().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(run.status.success());
    assert_eq!(run.stdout, b"42\n");
    assert!(run.stderr.is_empty());
}

const OOP_SHAPE_SOURCE: &str = "package app;

public abstract class Shape {
    protected int sides;

    public Shape(int sides) {
        this.sides = sides;
    }

    public abstract int area();

    public int sideCount() {
        return this.sides;
    }
}
";

const OOP_SQUARE_SOURCE: &str = "package app;

public class Square extends Shape {
    private int side;

    public Square(int side) {
        super(4);
        this.side = side;
    }

    public int area() {
        return this.side * this.side;
    }
}
";

const OOP_MAIN_SOURCE: &str = "package app;

public class Main {
    public static void main(String[] args) {
        Square square = new Square(6);
        System.out.println(square.area());
        System.out.println(square.sideCount());
    }
}
";

#[test]
fn build_compiles_and_runs_a_multi_file_oop_program() {
    if !tegal_linker::linker_available() {
        return;
    }
    let dir = temp_dir("build-oop-multi");
    let shape = dir.join("Shape.tgl");
    let square = dir.join("Square.tgl");
    let main = dir.join("Main.tgl");
    let executable = dir.join(exe_name("oop-multi"));
    std::fs::write(&shape, OOP_SHAPE_SOURCE).unwrap();
    std::fs::write(&square, OOP_SQUARE_SOURCE).unwrap();
    std::fs::write(&main, OOP_MAIN_SOURCE).unwrap();

    let output = tegalc()
        .arg("build")
        .arg(&main)
        .arg(&square)
        .arg(&shape)
        .arg("-o")
        .arg(&executable)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let run = Command::new(&executable).output().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(run.status.success());
    assert_eq!(run.stdout, b"36\n4\n");
    assert!(run.stderr.is_empty());
}

const NULL_REFERENCE_PROGRAM: &str = "\
class Shape {
    int sides = 4;

    int area() {
        return this.sides;
    }
}

class Box {
    Shape shape;
}

class Main {
    public static void main(String[] args) {
        Box box = new Box();
        if (box.shape == null) {
            System.out.println(\"null field\");
        }
        System.out.println(box.shape.area());
    }
}
";

#[test]
fn build_reports_runtime_null_reference_and_exits_unsuccessfully() {
    if !tegal_linker::linker_available() {
        return;
    }
    let dir = temp_dir("build-null-ref");
    let source = dir.join("Null.tgl");
    let executable = dir.join(exe_name("null-ref"));
    std::fs::write(&source, NULL_REFERENCE_PROGRAM).unwrap();

    let output = tegalc()
        .arg("build")
        .arg(&source)
        .arg("-o")
        .arg(&executable)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let run = Command::new(&executable).output().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(!run.status.success());
    assert_eq!(run.stdout, b"null field\n");
    assert!(
        String::from_utf8_lossy(&run.stderr).contains("tegal runtime error: null reference"),
        "stderr: {}",
        String::from_utf8_lossy(&run.stderr)
    );
}

const MEMORY_SAFETY_PROGRAM: &str = r#"class Box {
    int value;

    Box(int value) {
        this.value = value;
    }

    void set(int value) {
        this.value = value;
    }

    int get() {
        return this.value;
    }
}

class Main {
    @NoHeap
    static int readViaShared(Box b) {
        borrow Box view = b;
        return view.value;
    }

    public static void main(String[] args) {
        Box b = new Box(40);
        int first = Main.readViaShared(b);
        {
            borrow mut Box edit = b;
            edit.set(first + 2);
        }
        System.out.println(b.get());
        {
            borrow Box view = b;
            System.out.println(view.value);
        }
        System.out.println(Main.readViaShared(b));
    }
}
"#;

#[test]
fn build_compiles_and_runs_phase5_memory_safety_sample() {
    let dir = temp_dir("build-memory-safety");
    let source = dir.join("MemorySafety.tgl");
    let executable = dir.join(exe_name("memory-safety"));
    std::fs::write(&source, MEMORY_SAFETY_PROGRAM).unwrap();

    let output = tegalc()
        .arg("build")
        .arg(&source)
        .arg("-o")
        .arg(&executable)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let run = Command::new(&executable).output().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        run.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(run.stdout, b"42\n42\n42\n");
}

const STORAGE_MODIFIERS_PROGRAM: &str = r#"class Box {
    int value;

    Box(int value) {
        this.value = value;
    }

    int get() {
        return this.value;
    }
}

class Main {
    public static void main(String[] args) {
        stack Box a = new Box(40);
        heap Box b = new Box(2);
        inline var c = new Box(0);
        System.out.println(a.get() + b.get());
        System.out.println(c.get());
    }
}
"#;

#[test]
fn build_compiles_and_runs_explicit_storage_modifiers() {
    let dir = temp_dir("build-storage-modifiers");
    let source = dir.join("Storage.tgl");
    let executable = dir.join(exe_name("storage-modifiers"));
    std::fs::write(&source, STORAGE_MODIFIERS_PROGRAM).unwrap();

    let output = tegalc()
        .arg("build")
        .arg(&source)
        .arg("-o")
        .arg(&executable)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let run = Command::new(&executable).output().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        run.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(run.stdout, b"42\n0\n");
}

const SCOPED_DESTRUCTION_PROGRAM: &str = r#"class Box {
    int value;

    Box(int value) {
        this.value = value;
    }

    int get() {
        return this.value;
    }
}

class Main {
    public static void main(String[] args) {
        int total = 0;
        int i = 0;
        while (i < 5) {
            heap Box box = new Box(i);
            if (i == 1) {
                i = i + 1;
                continue;
            }
            if (i == 3) {
                break;
            }
            total = total + box.get();
            {
                heap Box inner = new Box(10);
                total = total + inner.get();
            }
            i = i + 1;
        }
        System.out.println(total);
    }
}
"#;

#[test]
fn build_compiles_and_runs_scoped_heap_destruction() {
    let dir = temp_dir("build-scoped-destruction");
    let source = dir.join("Scoped.tgl");
    let executable = dir.join(exe_name("scoped-destruction"));
    std::fs::write(&source, SCOPED_DESTRUCTION_PROGRAM).unwrap();

    let output = tegalc()
        .arg("build")
        .arg(&source)
        .arg("-o")
        .arg(&executable)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let run = Command::new(&executable).output().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        run.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(run.stdout, b"22\n");
}

const DESTRUCTOR_PROGRAM: &str = r#"class Resource {
    int id;

    Resource(int id) {
        this.id = id;
    }

    void drop() {
        System.out.println(this.id + 10);
    }
}

class Main {
    public static void main(String[] args) {
        heap Resource first = new Resource(1);
        heap Resource second = new Resource(2);
        {
            inline Resource inner = new Resource(3);
            System.out.println(inner.id);
        }
        System.out.println(second.id);
    }
}
"#;

#[test]
fn build_compiles_and_runs_deterministic_destructors() {
    let dir = temp_dir("build-destructors");
    let source = dir.join("Destructors.tgl");
    let executable = dir.join(exe_name("destructors"));
    std::fs::write(&source, DESTRUCTOR_PROGRAM).unwrap();

    let output = tegalc()
        .arg("build")
        .arg(&source)
        .arg("-o")
        .arg(&executable)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let run = Command::new(&executable).output().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        run.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(run.stdout, b"3\n13\n2\n12\n11\n");
}

const DESTRUCTOR_ESCAPE_PROGRAM: &str = r#"class Keep {
    static Box saved;
}

class Box {
    int value;

    Box(int value) {
        this.value = value;
    }

    void drop() {
        Keep.saved = this;
    }
}

class Sound {
    int value;

    Sound(int value) {
        this.value = value;
    }

    void drop() {
        System.out.println(this.value);
    }
}

class Main {
    public static void main(String[] args) {
        {
            heap Box box = new Box(7);
            heap Sound sound = new Sound(3);
        }
        if (Keep.saved == null) {
            System.out.println(1);
        } else {
            System.out.println(2);
        }
    }
}
"#;

#[test]
fn build_does_not_publish_this_from_a_destructor() {
    let dir = temp_dir("build-destructor-escape");
    let source = dir.join("DestructorEscape.tgl");
    let executable = dir.join(exe_name("destructor_escape"));
    std::fs::write(&source, DESTRUCTOR_ESCAPE_PROGRAM).unwrap();

    let output = tegalc()
        .arg("build")
        .arg(&source)
        .arg("-o")
        .arg(&executable)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let run = Command::new(&executable).output().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        run.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(
        run.stdout, b"3\n1\n",
        "the escaping destructor must be suppressed while a confined destructor still runs"
    );
}

const SHARED_WEAK_PROGRAM: &str = r#"class Box {
    int value;

    Box(int value) {
        this.value = value;
    }
}

class Main {
    public static void main(String[] args) {
        shared Box first = new Box(7);
        shared Box second = first;
        weak Box observer = first;
        System.out.println(first.value + second.value);
        if (observer.upgrade() != null) {
            System.out.println(1);
        } else {
            System.out.println(0);
        }
        {
            shared Box alias = first;
            first = new Box(20);
            System.out.println(alias.value);
        }
        System.out.println(first.value + second.value);
        if (observer.upgrade() != null) {
            System.out.println(1);
        } else {
            System.out.println(0);
        }
        first = new Box(30);
        System.out.println(first.value + second.value);
        second = new Box(50);
        if (observer.upgrade() != null) {
            System.out.println(1);
        } else {
            System.out.println(0);
        }
    }
}
"#;

#[test]
fn build_compiles_and_runs_explicit_shared_and_weak_bindings() {
    let dir = temp_dir("build-shared-weak");
    let source = dir.join("SharedWeak.tgl");
    let executable = dir.join(exe_name("shared-weak"));
    std::fs::write(&source, SHARED_WEAK_PROGRAM).unwrap();

    let output = tegalc()
        .arg("build")
        .arg(&source)
        .arg("-o")
        .arg(&executable)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let run = Command::new(&executable).output().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        run.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(run.stdout, b"14\n1\n7\n27\n1\n37\n0\n");
}

const EXTERN_FFI_C_SOURCE: &str = r#"int tegal_add(int left, int right) {
    return left + right;
}

int tegal_accumulate(int *target, int delta) {
    *target += delta;
    return *target;
}
"#;

const EXTERN_FFI_PROGRAM: &str = r#"class Native {
    @Extern("tegal_add")
    static int add(int left, int right);

    @Extern("tegal_accumulate")
    static int accumulate(ptr<int> target, int delta);
}

class Main {
    public static void main(String[] args) {
        int value = 40;
        int result = 0;
        unsafe {
            result = Native.accumulate(&mut value, 2);
            System.out.println(Native.add(result, 0));
        }
        System.out.println(value);
    }
}
"#;

fn native_c_compiler() -> Option<String> {
    let mut candidates = Vec::new();
    if let Ok(cc) = std::env::var("CC")
        && !cc.trim().is_empty()
    {
        candidates.push(cc);
    }
    for candidate in ["clang", "cc", "gcc"] {
        if !candidates.iter().any(|existing| existing == candidate) {
            candidates.push(candidate.to_owned());
        }
    }
    candidates.into_iter().find(|candidate| {
        Command::new(candidate)
            .arg("--version")
            .output()
            .is_ok_and(|output| output.status.success())
    })
}

#[test]
fn build_links_and_runs_extern_c_functions_from_an_object_file() {
    if !tegal_linker::linker_available() {
        return;
    }
    let Some(compiler) = native_c_compiler() else {
        return;
    };
    let dir = temp_dir("build-extern-ffi");
    let c_source = dir.join("helper.c");
    let object = dir.join(if cfg!(windows) {
        "helper.obj"
    } else {
        "helper.o"
    });
    let source = dir.join("Ffi.tgl");
    let executable = dir.join(exe_name("extern-ffi"));
    std::fs::write(&c_source, EXTERN_FFI_C_SOURCE).unwrap();
    let compile = Command::new(&compiler)
        .arg("-c")
        .arg(&c_source)
        .arg("-o")
        .arg(&object)
        .output()
        .unwrap();
    assert!(
        compile.status.success(),
        "C compiler '{compiler}' failed: {}",
        String::from_utf8_lossy(&compile.stderr)
    );
    std::fs::write(&source, EXTERN_FFI_PROGRAM).unwrap();

    let output = tegalc()
        .arg("build")
        .arg(&source)
        .arg("-o")
        .arg(&executable)
        .arg("--object")
        .arg(&object)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let run = Command::new(&executable).output().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        run.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(run.stdout, b"42\n42\n");
    assert!(run.stderr.is_empty());
}

const CASTS_AND_ARITHMETIC_C_SOURCE: &str = r#"static int tegal_values[3] = {10, 20, 30};

int *tegal_values_ptr(void) {
    return tegal_values;
}

int tegal_third(void) {
    return tegal_values[2];
}
"#;

const CASTS_AND_ARITHMETIC_PROGRAM: &str = r#"class Native {
    @Extern("tegal_values_ptr")
    static ptr<int> values();

    @Extern("tegal_third")
    static int third();
}

class Main {
    public static void main(String[] args) {
        u8 truncated = 300 as u8;
        System.out.println(truncated as int);
        int negative = -1;
        long widened = negative as long;
        System.out.println(widened);
        long big = 4294967297;
        System.out.println(big as int);
        unsafe {
            ptr<int> base = Native.values();
            System.out.println(*base);
            ptr<int> second = base + 2;
            System.out.println(*second);
            *second = 31;
            System.out.println(Native.third());
            isize distance = (base + 2) - base;
            System.out.println(distance as long);
            base += 1;
            System.out.println(*base);
            base -= 1;
            System.out.println(*base);
            usize address = base as usize;
            ptr<int> restored = address as ptr<int>;
            System.out.println(*restored);
            ptr<u8> bytes = base as ptr<u8>;
            ptr<int> back = bytes as ptr<int>;
            System.out.println(*back);
        }
    }
}
"#;

#[test]
fn build_runs_pointer_arithmetic_and_casts_with_extern_c_object() {
    if !tegal_linker::linker_available() {
        return;
    }
    let Some(compiler) = native_c_compiler() else {
        return;
    };
    let dir = temp_dir("build-pointer-arithmetic");
    let c_source = dir.join("values.c");
    let object = dir.join(if cfg!(windows) {
        "values.obj"
    } else {
        "values.o"
    });
    let source = dir.join("Main.tgl");
    let executable = dir.join(exe_name("pointer-arithmetic"));
    std::fs::write(&c_source, CASTS_AND_ARITHMETIC_C_SOURCE).unwrap();
    let compile = Command::new(&compiler)
        .arg("-c")
        .arg(&c_source)
        .arg("-o")
        .arg(&object)
        .output()
        .unwrap();
    assert!(
        compile.status.success(),
        "C compiler '{compiler}' failed: {}",
        String::from_utf8_lossy(&compile.stderr)
    );
    std::fs::write(&source, CASTS_AND_ARITHMETIC_PROGRAM).unwrap();

    let output = tegalc()
        .arg("build")
        .arg(&source)
        .arg("-o")
        .arg(&executable)
        .arg("--object")
        .arg(&object)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let run = Command::new(&executable).output().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        run.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(run.stdout, b"44\n-1\n1\n10\n30\n31\n2\n20\n10\n10\n10\n");
    assert!(run.stderr.is_empty());
}

const POINTER_INDEXING_C_SOURCE: &str = r#"static int tegal_indexed[3] = {10, 20, 30};

int *tegal_indexed_ptr(void) {
    return tegal_indexed;
}

int tegal_indexed_third(void) {
    return tegal_indexed[2];
}

int tegal_bump(int *slot) {
    *slot += 100;
    return *slot;
}
"#;

const POINTER_INDEXING_PROGRAM: &str = r#"class Native {
    @Extern("tegal_indexed_ptr")
    static ptr<int> values();

    @Extern("tegal_indexed_third")
    static int third();

    @Extern("tegal_bump")
    static int bump(ptr<int> slot);
}

class Main {
    public static void main(String[] args) {
        unsafe {
            ptr<int> base = Native.values();
            System.out.println(base[0]);
            System.out.println(base[2]);
            base[1] = 25;
            System.out.println(base[1]);
            base[2] += 5;
            System.out.println(base[2]);
            System.out.println(Native.third());
            int index = 1;
            System.out.println(base[index]);
            base[index] -= 5;
            System.out.println(base[1]);
            System.out.println(Native.values()[2]);
            ptr<int> slot = &mut base[1];
            System.out.println(*slot);
            ptr<const int> peek = &base[2];
            System.out.println(*peek);
            System.out.println(Native.bump(slot));
            System.out.println(base[1]);
        }
    }
}
"#;

#[test]
fn build_runs_pointer_indexing_with_extern_c_object() {
    if !tegal_linker::linker_available() {
        return;
    }
    let Some(compiler) = native_c_compiler() else {
        return;
    };
    let dir = temp_dir("build-pointer-indexing");
    let c_source = dir.join("indexed.c");
    let object = dir.join(if cfg!(windows) {
        "indexed.obj"
    } else {
        "indexed.o"
    });
    let source = dir.join("Main.tgl");
    let executable = dir.join(exe_name("pointer-indexing"));
    std::fs::write(&c_source, POINTER_INDEXING_C_SOURCE).unwrap();
    let compile = Command::new(&compiler)
        .arg("-c")
        .arg(&c_source)
        .arg("-o")
        .arg(&object)
        .output()
        .unwrap();
    assert!(
        compile.status.success(),
        "C compiler '{compiler}' failed: {}",
        String::from_utf8_lossy(&compile.stderr)
    );
    std::fs::write(&source, POINTER_INDEXING_PROGRAM).unwrap();

    let output = tegalc()
        .arg("build")
        .arg(&source)
        .arg("-o")
        .arg(&executable)
        .arg("--object")
        .arg(&object)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let run = Command::new(&executable).output().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        run.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(
        run.stdout,
        b"10\n30\n25\n35\n35\n25\n20\n35\n20\n35\n120\n120\n"
    );
    assert!(run.stderr.is_empty());
}

const FIELD_ADDRESS_C_SOURCE: &str = r#"int tegal_bump(int *slot) {
    *slot += 100;
    return *slot;
}
"#;

const FIELD_ADDRESS_PROGRAM: &str = r#"class Box {
    int value;
    int other;

    Box(int value) {
        this.value = value;
        this.other = value + 1;
    }
}

class Native {
    @Extern("tegal_bump")
    static int bump(ptr<int> slot);
}

class Main {
    public static void main(String[] args) {
        Box box = new Box(10);
        unsafe {
            ptr<int> slot = &mut box.value;
            System.out.println(*slot);
            *slot = 25;
            System.out.println(box.value);
            ptr<const int> peek = &box.other;
            System.out.println(*peek);
            System.out.println(Native.bump(slot));
            System.out.println(box.value);
            System.out.println(box.other);
        }
    }
}
"#;

#[test]
fn build_runs_field_address_with_extern_c_object() {
    if !tegal_linker::linker_available() {
        return;
    }
    let Some(compiler) = native_c_compiler() else {
        return;
    };
    let dir = temp_dir("build-field-address");
    let c_source = dir.join("field_address.c");
    let object = dir.join(if cfg!(windows) {
        "field_address.obj"
    } else {
        "field_address.o"
    });
    let source = dir.join("Main.tgl");
    let executable = dir.join(exe_name("field-address"));
    std::fs::write(&c_source, FIELD_ADDRESS_C_SOURCE).unwrap();
    let compile = Command::new(&compiler)
        .arg("-c")
        .arg(&c_source)
        .arg("-o")
        .arg(&object)
        .output()
        .unwrap();
    assert!(
        compile.status.success(),
        "C compiler '{compiler}' failed: {}",
        String::from_utf8_lossy(&compile.stderr)
    );
    std::fs::write(&source, FIELD_ADDRESS_PROGRAM).unwrap();

    let output = tegalc()
        .arg("build")
        .arg(&source)
        .arg("-o")
        .arg(&executable)
        .arg("--object")
        .arg(&object)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let run = Command::new(&executable).output().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        run.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(run.stdout, b"10\n25\n11\n125\n125\n11\n");
    assert!(run.stderr.is_empty());
}

const DEREFERENCE_ADDRESS_C_SOURCE: &str = r#"int tegal_shift(int *slot) {
    *slot += 10;
    return *slot;
}
"#;

const DEREFERENCE_ADDRESS_PROGRAM: &str = r#"class Native {
    @Extern("tegal_shift")
    static int shift(ptr<int> slot);
}

class Main {
    public static void main(String[] args) {
        int value = 5;
        unsafe {
            ptr<int> direct = &mut value;
            ptr<int> alias = &mut *direct;
            *alias = 7;
            System.out.println(value);
            ptr<const int> peek = &*alias;
            System.out.println(*peek);
            System.out.println(Native.shift(alias));
            System.out.println(value);
        }
    }
}
"#;

#[test]
fn build_runs_address_of_dereference_with_extern_c_object() {
    if !tegal_linker::linker_available() {
        return;
    }
    let Some(compiler) = native_c_compiler() else {
        return;
    };
    let dir = temp_dir("build-dereference-address");
    let c_source = dir.join("dereference_address.c");
    let object = dir.join(if cfg!(windows) {
        "dereference_address.obj"
    } else {
        "dereference_address.o"
    });
    let source = dir.join("Main.tgl");
    let executable = dir.join(exe_name("dereference-address"));
    std::fs::write(&c_source, DEREFERENCE_ADDRESS_C_SOURCE).unwrap();
    let compile = Command::new(&compiler)
        .arg("-c")
        .arg(&c_source)
        .arg("-o")
        .arg(&object)
        .output()
        .unwrap();
    assert!(
        compile.status.success(),
        "C compiler '{compiler}' failed: {}",
        String::from_utf8_lossy(&compile.stderr)
    );
    std::fs::write(&source, DEREFERENCE_ADDRESS_PROGRAM).unwrap();

    let output = tegalc()
        .arg("build")
        .arg(&source)
        .arg("-o")
        .arg(&executable)
        .arg("--object")
        .arg(&object)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let run = Command::new(&executable).output().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        run.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(run.stdout, b"7\n7\n17\n17\n");
    assert!(run.stderr.is_empty());
}

const VOID_POINTER_C_SOURCE: &str = r#"static int tegal_void_value = 41;
void *tegal_void_global = 0;

void *tegal_void_identity(void *handle) {
    return handle;
}

void tegal_void_bump(void *handle) {
    int *slot = (int *)handle;
    *slot += 1;
}

int tegal_void_read(void *handle) {
    return *(int *)handle;
}

void *tegal_void_address(void) {
    return &tegal_void_value;
}
"#;

const VOID_POINTER_PROGRAM: &str = r#"class Native {
    @Extern("tegal_void_identity")
    static ptr<void> identity(ptr<void> handle);

    @Extern("tegal_void_bump")
    static void bump(ptr<void> handle);

    @Extern("tegal_void_read")
    static int read(ptr<void> handle);

    @Extern("tegal_void_address")
    static ptr<void> address();

    @Extern("tegal_void_global")
    static ptr<void> global;
}

class Main {
    public static void main(String[] args) {
        int value = 40;
        unsafe {
            ptr<int> typed = &mut value;
            ptr<void> opaque = typed as ptr<void>;
            ptr<void> same = Native.identity(opaque);
            ptr<int> restored = same as ptr<int>;
            System.out.println(*restored);
            Native.bump(opaque);
            System.out.println(value);
            System.out.println(Native.read(same));
            ptr<void> fromC = Native.address();
            ptr<int> slot = fromC as ptr<int>;
            System.out.println(*slot);
            Native.global = opaque;
            ptr<void> loaded = Native.global;
            System.out.println(loaded == opaque);
            ptr<const void> peek = loaded;
            System.out.println(peek as usize == opaque as usize);
        }
    }
}
"#;

#[test]
fn build_runs_void_pointer_roundtrip_with_extern_c_object() {
    if !tegal_linker::linker_available() {
        return;
    }
    let Some(compiler) = native_c_compiler() else {
        return;
    };
    let dir = temp_dir("build-void-pointer");
    let c_source = dir.join("void_pointer.c");
    let object = dir.join(if cfg!(windows) {
        "void_pointer.obj"
    } else {
        "void_pointer.o"
    });
    let source = dir.join("Main.tgl");
    let executable = dir.join(exe_name("void-pointer"));
    std::fs::write(&c_source, VOID_POINTER_C_SOURCE).unwrap();
    let compile = Command::new(&compiler)
        .arg("-c")
        .arg(&c_source)
        .arg("-o")
        .arg(&object)
        .output()
        .unwrap();
    assert!(
        compile.status.success(),
        "C compiler '{compiler}' failed: {}",
        String::from_utf8_lossy(&compile.stderr)
    );
    std::fs::write(&source, VOID_POINTER_PROGRAM).unwrap();

    let output = tegalc()
        .arg("build")
        .arg(&source)
        .arg("-o")
        .arg(&executable)
        .arg("--object")
        .arg(&object)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let run = Command::new(&executable).output().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        run.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(run.stdout, b"40\n41\n41\n41\ntrue\ntrue\n");
    assert!(run.stderr.is_empty());
}

const STATIC_FIELD_ADDRESS_C_SOURCE: &str = r#"int tegal_bump_global(int *slot) {
    *slot += 7;
    return *slot;
}
"#;

const STATIC_FIELD_ADDRESS_PROGRAM: &str = r#"class Counter {
    static int count = 5;
    static final int limit = 40;
}

class Native {
    @Extern("tegal_bump_global")
    static int bump(ptr<int> slot);
}

class Main {
    public static void main(String[] args) {
        unsafe {
            ptr<int> slot = &mut Counter.count;
            System.out.println(*slot);
            *slot = 11;
            System.out.println(Counter.count);
            ptr<const int> peek = &Counter.count;
            System.out.println(*peek);
            ptr<const int> bound = &Counter.limit;
            System.out.println(*bound);
            System.out.println(Native.bump(slot));
            System.out.println(Counter.count);
        }
    }
}
"#;

#[test]
fn build_runs_static_field_address_with_extern_c_object() {
    if !tegal_linker::linker_available() {
        return;
    }
    let Some(compiler) = native_c_compiler() else {
        return;
    };
    let dir = temp_dir("build-static-field-address");
    let c_source = dir.join("static_field_address.c");
    let object = dir.join(if cfg!(windows) {
        "static_field_address.obj"
    } else {
        "static_field_address.o"
    });
    let source = dir.join("Main.tgl");
    let executable = dir.join(exe_name("static-field-address"));
    std::fs::write(&c_source, STATIC_FIELD_ADDRESS_C_SOURCE).unwrap();
    let compile = Command::new(&compiler)
        .arg("-c")
        .arg(&c_source)
        .arg("-o")
        .arg(&object)
        .output()
        .unwrap();
    assert!(
        compile.status.success(),
        "C compiler '{compiler}' failed: {}",
        String::from_utf8_lossy(&compile.stderr)
    );
    std::fs::write(&source, STATIC_FIELD_ADDRESS_PROGRAM).unwrap();

    let output = tegalc()
        .arg("build")
        .arg(&source)
        .arg("-o")
        .arg(&executable)
        .arg("--object")
        .arg(&object)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let run = Command::new(&executable).output().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        run.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(run.stdout, b"5\n11\n11\n40\n18\n18\n");
    assert!(run.stderr.is_empty());
}

const FLOAT_CAST_C_SOURCE: &str = r#"double tegal_scale(double value) {
    return value * 2.0;
}

float tegal_halve(float value) {
    return value * 0.5f;
}

int tegal_truncate(double value) {
    return (int)value;
}
"#;

const FLOAT_CAST_PROGRAM: &str = r#"class Native {
    @Extern("tegal_scale")
    static double scale(double value);

    @Extern("tegal_halve")
    static float halve(float value);

    @Extern("tegal_truncate")
    static int truncate(double value);
}

class Main {
    public static void main(String[] args) {
        int seed = 3;
        double widened = seed as double;
        System.out.println(widened);
        float half = 5.0 as float;
        System.out.println(half);
        float rounded = 2.75 as float;
        System.out.println(rounded as double);
        double negative = -7.9;
        System.out.println(negative as int);
        u8 wrapped = 300 as u8;
        System.out.println(wrapped);
        System.out.println(wrapped as double);
        unsafe {
            System.out.println(Native.scale(widened));
            System.out.println(Native.halve(half) as double);
            System.out.println(Native.truncate(7.9));
        }
    }
}
"#;

#[test]
fn build_runs_floating_point_casts_with_extern_c_object() {
    if !tegal_linker::linker_available() {
        return;
    }
    let Some(compiler) = native_c_compiler() else {
        return;
    };
    let dir = temp_dir("build-float-casts");
    let c_source = dir.join("float_casts.c");
    let object = dir.join(if cfg!(windows) {
        "float_casts.obj"
    } else {
        "float_casts.o"
    });
    let source = dir.join("Main.tgl");
    let executable = dir.join(exe_name("float-casts"));
    std::fs::write(&c_source, FLOAT_CAST_C_SOURCE).unwrap();
    let compile = Command::new(&compiler)
        .arg("-c")
        .arg(&c_source)
        .arg("-o")
        .arg(&object)
        .output()
        .unwrap();
    assert!(
        compile.status.success(),
        "C compiler '{compiler}' failed: {}",
        String::from_utf8_lossy(&compile.stderr)
    );
    std::fs::write(&source, FLOAT_CAST_PROGRAM).unwrap();

    let output = tegalc()
        .arg("build")
        .arg(&source)
        .arg("-o")
        .arg(&executable)
        .arg("--object")
        .arg(&object)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let run = Command::new(&executable).output().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        run.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(run.stdout, b"3\n5\n2.75\n-7\n44\n44\n6\n2.5\n7\n");
    assert!(run.stderr.is_empty());
}

const EXTERN_DATA_C_SOURCE: &str = r#"int tegal_counter = 5;
double tegal_ratio = 2.5;

int tegal_bump_counter(int amount) {
    tegal_counter += amount;
    return tegal_counter;
}
"#;

const EXTERN_DATA_PROGRAM: &str = r#"class Native {
    @Extern("tegal_counter")
    static int counter;

    @Extern("tegal_ratio")
    static double ratio;

    @Extern("tegal_bump_counter")
    static int bump(int amount);
}

class Main {
    public static void main(String[] args) {
        unsafe {
            System.out.println(Native.counter);
            Native.counter = 11;
            System.out.println(Native.counter);
            System.out.println(Native.bump(7));
            System.out.println(Native.counter);
            ptr<int> slot = &mut Native.counter;
            *slot = *slot + 2;
            System.out.println(Native.counter);
            System.out.println(Native.ratio);
            Native.ratio = 4.5;
            System.out.println(Native.ratio);
        }
    }
}
"#;

#[test]
fn build_runs_extern_data_with_extern_c_object() {
    if !tegal_linker::linker_available() {
        return;
    }
    let Some(compiler) = native_c_compiler() else {
        return;
    };
    let dir = temp_dir("build-extern-data");
    let c_source = dir.join("extern_data.c");
    let object = dir.join(if cfg!(windows) {
        "extern_data.obj"
    } else {
        "extern_data.o"
    });
    let source = dir.join("Main.tgl");
    let executable = dir.join(exe_name("extern-data"));
    std::fs::write(&c_source, EXTERN_DATA_C_SOURCE).unwrap();
    let compile = Command::new(&compiler)
        .arg("-c")
        .arg(&c_source)
        .arg("-o")
        .arg(&object)
        .output()
        .unwrap();
    assert!(
        compile.status.success(),
        "C compiler '{compiler}' failed: {}",
        String::from_utf8_lossy(&compile.stderr)
    );
    std::fs::write(&source, EXTERN_DATA_PROGRAM).unwrap();

    let output = tegalc()
        .arg("build")
        .arg(&source)
        .arg("-o")
        .arg(&executable)
        .arg("--object")
        .arg(&object)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let run = Command::new(&executable).output().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        run.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(run.stdout, b"5\n11\n18\n18\n20\n2.5\n4.5\n");
    assert!(run.stderr.is_empty());
}
