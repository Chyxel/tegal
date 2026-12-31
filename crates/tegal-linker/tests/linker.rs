//! Integration tests for the native linker driver.

use std::path::PathBuf;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use tegal_linker::{
    RUNTIME_SOURCE, companion_object_path, companion_runtime_path, link_executable,
    linker_available, write_runtime_source,
};

fn temp_path(name: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    std::env::temp_dir().join(format!(
        "tegal-linker-test-{}-{nanos}-{name}",
        std::process::id()
    ))
}

#[test]
fn embedded_runtime_defines_the_print_helpers() {
    for helper in [
        "tegal_runtime_init",
        "tegal_print_newline",
        "tegal_print_bool",
        "tegal_print_char",
        "tegal_print_i64",
        "tegal_print_u64",
        "tegal_print_f32",
        "tegal_print_f64",
        "tegal_print_str",
    ] {
        assert!(
            RUNTIME_SOURCE.contains(&format!("void {helper}(")),
            "missing runtime helper {helper}"
        );
    }
}

#[test]
fn companion_paths_derive_from_the_output_location() {
    let output = PathBuf::from("build").join("app");
    assert_eq!(
        companion_object_path(&output),
        PathBuf::from("build").join(if cfg!(windows) { "app.obj" } else { "app.o" })
    );
    assert_eq!(
        companion_runtime_path(&output),
        PathBuf::from("build").join("app.tegal-runtime.c")
    );
}

#[test]
fn write_runtime_source_round_trips_the_embedded_source() {
    let path = temp_path("tegal_runtime.c");
    write_runtime_source(&path).expect("runtime source write");
    let contents = std::fs::read_to_string(&path).expect("runtime source read");
    let _ = std::fs::remove_file(&path);
    assert_eq!(contents, RUNTIME_SOURCE);
}

#[test]
fn missing_object_file_reports_a_linker_error() {
    let object = temp_path("missing.obj");
    let runtime = temp_path("runtime.c");
    let output = temp_path(if cfg!(windows) { "out.exe" } else { "out" });
    write_runtime_source(&runtime).expect("runtime source write");

    let error = link_executable(&object, &runtime, &output)
        .expect_err("linking a missing object file must fail");
    let _ = std::fs::remove_file(&runtime);
    let _ = std::fs::remove_file(&output);

    let message = error.to_string();
    assert!(
        message.contains("native linker driver")
            || message.contains("no native C compiler/linker driver found"),
        "unexpected error message: {message}"
    );
}

#[test]
fn links_a_native_program_when_a_driver_is_available() {
    if !linker_available() {
        return;
    }
    let main_source = temp_path("main.c");
    let runtime = temp_path("runtime.c");
    let output = temp_path(if cfg!(windows) {
        "linked.exe"
    } else {
        "linked"
    });
    std::fs::write(&main_source, "int main(void) { return 0; }\n").expect("write main");
    write_runtime_source(&runtime).expect("runtime source write");

    link_executable(&main_source, &runtime, &output).expect("native link must succeed");
    let status = Command::new(&output)
        .status()
        .expect("linked executable runs");
    let _ = std::fs::remove_file(&main_source);
    let _ = std::fs::remove_file(&runtime);
    let _ = std::fs::remove_file(&output);
    assert!(status.success());
}
