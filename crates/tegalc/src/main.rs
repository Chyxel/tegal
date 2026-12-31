//! The `tegalc` compiler executable.
//!
//! At the Phase 0 skeleton stage the executable exposes only version and help
//! information. Lexing, parsing, type checking, and code generation are added
//! in later roadmap phases.

use std::env;
use std::process::ExitCode;

const HELP: &str = "\
tegalc - the Tegal compiler

USAGE:
    tegalc <OPTION>

OPTIONS:
    -h, --help       Print this help message
    -V, --version    Print compiler version

STATUS:
    The compiler is at the Phase 0 skeleton stage. Lexing, parsing, type
    checking, and code generation are not implemented yet.
";

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    match run(&args) {
        Ok(output) => {
            print!("{output}");
            ExitCode::SUCCESS
        }
        Err(message) => {
            eprintln!("{message}");
            ExitCode::from(2)
        }
    }
}

fn run(args: &[String]) -> Result<String, String> {
    match args {
        [] => Ok(HELP.to_owned()),
        [arg] if arg == "--help" || arg == "-h" => Ok(HELP.to_owned()),
        [arg] if arg == "--version" || arg == "-V" => {
            Ok(format!("tegalc {}\n", env!("CARGO_PKG_VERSION")))
        }
        [arg] => Err(format!(
            "error: unrecognized argument '{arg}'\n\n{}",
            HELP.trim_end()
        )),
        _ => Err(format!("error: too many arguments\n\n{}", HELP.trim_end())),
    }
}

#[cfg(test)]
mod tests {
    use super::run;

    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| (*value).to_owned()).collect()
    }

    #[test]
    fn no_arguments_prints_help() {
        assert_eq!(run(&[]).unwrap(), super::HELP);
    }

    #[test]
    fn version_prints_package_version() {
        let output = run(&args(&["--version"])).unwrap();
        assert_eq!(output, format!("tegalc {}\n", env!("CARGO_PKG_VERSION")));
    }

    #[test]
    fn short_version_and_help_flags_are_accepted() {
        assert_eq!(
            run(&args(&["-V"])).unwrap(),
            run(&args(&["--version"])).unwrap()
        );
        assert_eq!(run(&args(&["-h"])).unwrap(), super::HELP);
    }

    #[test]
    fn unknown_argument_returns_an_error() {
        let error = run(&args(&["--unknown"])).unwrap_err();
        assert!(error.contains("unrecognized argument '--unknown'"));
        assert!(error.contains("--help"));
    }

    #[test]
    fn too_many_arguments_returns_an_error() {
        let error = run(&args(&["--version", "--help"])).unwrap_err();
        assert!(error.contains("too many arguments"));
    }
}
