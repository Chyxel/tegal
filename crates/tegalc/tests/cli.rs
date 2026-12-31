//! Integration tests for the `tegalc` command-line interface.

use std::process::Command;

fn tegalc() -> Command {
    Command::new(env!("CARGO_BIN_EXE_tegalc"))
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
fn unknown_argument_exits_with_usage_error() {
    let output = tegalc().arg("--unknown").output().unwrap();

    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.contains("unrecognized argument '--unknown'"));
}
