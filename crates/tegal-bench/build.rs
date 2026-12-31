//! Build script that records the compiler version for benchmark reports.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let output = std::process::Command::new("rustc")
        .arg("--version")
        .output()
        .or_else(|_| {
            std::process::Command::new("rustc")
                .arg("--version")
                .output()
        });
    if let Ok(output) = output {
        if output.status.success() {
            let version = String::from_utf8_lossy(&output.stdout);
            println!("cargo:rustc-env=TEGAL_BENCH_RUSTC={}", version.trim());
        }
    }
}
