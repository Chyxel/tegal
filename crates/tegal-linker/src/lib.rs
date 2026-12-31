//! Native linker driver for Tegal compiler output.
//!
//! The compiler backend emits a native object file and this crate invokes a
//! system C compiler driver (`clang`, `cc`, or `gcc`, or `CC` when set) to
//! compile the embedded minimal runtime and link it with the generated object
//! into an executable. No link step runs a VM or bytecode interpreter.

use std::env;
use std::fmt;
use std::path::{Path, PathBuf};
use std::process::Command;

/// The embedded source of the initial Tegal native runtime.
pub const RUNTIME_SOURCE: &str = include_str!("../../../runtime/tegal_runtime.c");

/// A linker-driver error.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LinkError {
    message: String,
}

impl LinkError {
    fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl fmt::Display for LinkError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for LinkError {}

/// Writes the embedded runtime C source to `path`.
///
/// # Errors
///
/// Returns an error when the file cannot be written.
pub fn write_runtime_source(path: &Path) -> Result<(), LinkError> {
    std::fs::write(path, RUNTIME_SOURCE)
        .map_err(|error| LinkError::new(format!("failed to write '{}': {error}", path.display())))
}

/// Links `object` and `runtime_source` into an executable at `output`.
///
/// The first available compiler driver is used: the `CC` environment variable
/// when set, otherwise `clang`, `cc`, and `gcc` in that order. The runtime
/// source is compiled and linked in one driver invocation.
///
/// # Errors
///
/// Returns an error when no compiler driver can be started or when the driver
/// exits unsuccessfully. Captured standard error and standard output are
/// included in the error message.
pub fn link_executable(
    object: &Path,
    runtime_source: &Path,
    output: &Path,
) -> Result<(), LinkError> {
    let mut attempts = Vec::new();
    let candidates = compiler_candidates();
    for candidate in candidates {
        let command = Command::new(&candidate)
            .arg(object)
            .arg(runtime_source)
            .arg("-o")
            .arg(output)
            .output();
        match command {
            Ok(result) => {
                if result.status.success() {
                    return Ok(());
                }
                let stderr = String::from_utf8_lossy(&result.stderr);
                let stdout = String::from_utf8_lossy(&result.stdout);
                let mut details = stderr.trim().to_owned();
                if !stdout.trim().is_empty() {
                    if !details.is_empty() {
                        details.push('\n');
                    }
                    details.push_str(stdout.trim());
                }
                return Err(LinkError::new(format!(
                    "native linker driver '{}' failed with {}{}",
                    candidate,
                    result.status,
                    if details.is_empty() {
                        String::new()
                    } else {
                        format!(": {details}")
                    }
                )));
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                attempts.push(candidate);
            }
            Err(error) => {
                return Err(LinkError::new(format!(
                    "failed to run native linker driver '{candidate}': {error}"
                )));
            }
        }
    }
    Err(LinkError::new(format!(
        "no native C compiler/linker driver found (tried {}); install clang or set CC",
        attempts.join(", ")
    )))
}

/// Returns whether a native linker driver appears to be available.
///
/// This starts `<candidate> --version` and checks that it exits successfully.
/// It is intended for diagnostics and environment-dependent tests; a negative
/// result does not guarantee that linking will fail if the environment changes.
#[must_use]
pub fn linker_available() -> bool {
    compiler_candidates().into_iter().any(|candidate| {
        Command::new(candidate)
            .arg("--version")
            .output()
            .is_ok_and(|output| output.status.success())
    })
}

fn compiler_candidates() -> Vec<String> {
    let mut candidates = Vec::new();
    if let Ok(cc) = env::var("CC")
        && !cc.trim().is_empty()
    {
        candidates.push(cc);
    }
    for candidate in ["clang", "cc", "gcc"] {
        if !candidates.iter().any(|existing| existing == candidate) {
            candidates.push(candidate.to_owned());
        }
    }
    candidates
}

/// Returns the default intermediate object path derived from `output`.
#[must_use]
pub fn companion_object_path(output: &Path) -> PathBuf {
    output.with_extension(if cfg!(windows) { "obj" } else { "o" })
}

/// Returns the temporary runtime source path derived from `output`.
#[must_use]
pub fn companion_runtime_path(output: &Path) -> PathBuf {
    output.with_extension("tegal-runtime.c")
}
