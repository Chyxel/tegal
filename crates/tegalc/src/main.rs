//! The `tegalc` compiler executable.
//!
//! The current executable provides `check`, which lexes and parses `.tgl`
//! source files using the initial language subset and renders diagnostics.
//! Type checking, name resolution, and code generation are later roadmap
//! phases.

use std::env;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use tegal_parser::parse;
use tegal_source::SourceMap;

const HELP: &str = "\
tegalc - the Tegal compiler

USAGE:
    tegalc check <FILE>...
    tegalc --help
    tegalc --version

COMMANDS:
    check <FILE>...    Parse Tegal source files and report lexical and syntax diagnostics

OPTIONS:
    -h, --help         Print this help message
    -V, --version      Print compiler version

STATUS:
    The compiler currently lexes and parses an initial language subset.
    Type checking, name resolution, and code generation are not implemented yet.
";

#[derive(Debug, Eq, PartialEq)]
enum Command {
    Help,
    Version,
    Check(Vec<PathBuf>),
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    match parse_args(&args) {
        Ok(Command::Help) => {
            print!("{HELP}");
            ExitCode::SUCCESS
        }
        Ok(Command::Version) => {
            println!("tegalc {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        Ok(Command::Check(paths)) => check_files(&paths),
        Err(message) => {
            eprintln!("{message}");
            ExitCode::from(2)
        }
    }
}

fn parse_args(args: &[String]) -> Result<Command, String> {
    match args {
        [] => Ok(Command::Help),
        [arg] if arg == "--help" || arg == "-h" => Ok(Command::Help),
        [arg] if arg == "--version" || arg == "-V" => Ok(Command::Version),
        [command, rest @ ..] if command == "check" => {
            if rest.is_empty() {
                Err(format!(
                    "error: 'check' requires at least one source file\n\n{}",
                    HELP.trim_end()
                ))
            } else {
                Ok(Command::Check(rest.iter().map(PathBuf::from).collect()))
            }
        }
        [arg] => Err(format!(
            "error: unrecognized argument '{arg}'\n\n{}",
            HELP.trim_end()
        )),
        _ => Err(format!("error: too many arguments\n\n{}", HELP.trim_end())),
    }
}

fn check_files(paths: &[PathBuf]) -> ExitCode {
    let mut had_diagnostics = false;
    for path in paths {
        match check_file(path) {
            Ok(found_diagnostics) => had_diagnostics |= found_diagnostics,
            Err(message) => {
                eprintln!("error: {message}");
                return ExitCode::from(2);
            }
        }
    }

    if had_diagnostics {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}

fn check_file(path: &Path) -> Result<bool, String> {
    let mut sources = SourceMap::new();
    let file = sources.load_file(path).map_err(|error| error.to_string())?;
    let diagnostics = {
        let Some(source) = sources.file(file) else {
            return Err(format!("failed to load '{}'", path.display()));
        };
        parse(file, source.text()).into_diagnostics()
    };

    let had_diagnostics = !diagnostics.is_empty();
    for diagnostic in diagnostics {
        eprintln!("{}", diagnostic.render_human(&sources));
    }
    Ok(had_diagnostics)
}

#[cfg(test)]
mod tests {
    use super::{Command, parse_args};
    use std::path::PathBuf;

    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| (*value).to_owned()).collect()
    }

    #[test]
    fn no_arguments_prints_help() {
        assert_eq!(parse_args(&[]).unwrap(), Command::Help);
    }

    #[test]
    fn version_prints_package_version() {
        assert_eq!(parse_args(&args(&["--version"])).unwrap(), Command::Version);
        assert_eq!(parse_args(&args(&["-V"])).unwrap(), Command::Version);
    }

    #[test]
    fn short_help_flag_is_accepted() {
        assert_eq!(parse_args(&args(&["-h"])).unwrap(), Command::Help);
        assert_eq!(parse_args(&args(&["--help"])).unwrap(), Command::Help);
    }

    #[test]
    fn check_accepts_one_or_more_paths() {
        assert_eq!(
            parse_args(&args(&["check", "Main.tgl", "User.tgl"])).unwrap(),
            Command::Check(vec![PathBuf::from("Main.tgl"), PathBuf::from("User.tgl")])
        );
    }

    #[test]
    fn check_without_paths_returns_an_error() {
        let error = parse_args(&args(&["check"])).unwrap_err();
        assert!(error.contains("'check' requires at least one source file"));
        assert!(error.contains("--help"));
    }

    #[test]
    fn unknown_argument_returns_an_error() {
        let error = parse_args(&args(&["--unknown"])).unwrap_err();
        assert!(error.contains("unrecognized argument '--unknown'"));
        assert!(error.contains("--help"));
    }

    #[test]
    fn too_many_arguments_returns_an_error() {
        let error = parse_args(&args(&["--version", "--help"])).unwrap_err();
        assert!(error.contains("too many arguments"));
    }
}
