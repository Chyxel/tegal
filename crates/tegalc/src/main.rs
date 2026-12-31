//! The `tegalc` compiler executable.
//!
//! The current executable provides `check`, which lexes and parses `.tgl`
//! source files using the initial language subset and renders diagnostics,
//! and `fmt`, which prints, checks, or rewrites files in canonical form.
//! Type checking, name resolution, and code generation are later roadmap
//! phases.

use std::env;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use tegal_fmt::format_source;
use tegal_lexer::lex;
use tegal_parser::parse;
use tegal_source::SourceMap;

const HELP: &str = "\
tegalc - the Tegal compiler

USAGE:
    tegalc check <FILE>...
    tegalc fmt [--check | --write] <FILE>...
    tegalc --help
    tegalc --version

COMMANDS:
    check <FILE>...    Parse Tegal source files and report lexical and syntax diagnostics
    fmt <FILE>...      Print canonically formatted source to standard output
        --check        Exit 1 when a file differs from canonical formatting
        --write        Rewrite files in place (refuses files that contain comments)

OPTIONS:
    -h, --help         Print this help message
    -V, --version      Print compiler version

STATUS:
    The compiler currently lexes and parses an initial language subset.
    Type checking, name resolution, and code generation are not implemented yet.
    The formatter drops comments; comment-preserving formatting is not implemented.
";

#[derive(Debug, Eq, PartialEq)]
enum Command {
    Help,
    Version,
    Check(Vec<PathBuf>),
    Fmt {
        paths: Vec<PathBuf>,
        mode: FormatMode,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum FormatMode {
    Print,
    Check,
    Write,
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
        Ok(Command::Fmt { paths, mode }) => format_files(&paths, mode),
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
        [command, rest @ ..] if command == "fmt" => parse_fmt_args(rest),
        [arg] => Err(format!(
            "error: unrecognized argument '{arg}'\n\n{}",
            HELP.trim_end()
        )),
        _ => Err(format!("error: too many arguments\n\n{}", HELP.trim_end())),
    }
}

fn parse_fmt_args(rest: &[String]) -> Result<Command, String> {
    if rest.is_empty() {
        return Err(format!(
            "error: 'fmt' requires at least one source file\n\n{}",
            HELP.trim_end()
        ));
    }
    let mut mode: Option<FormatMode> = None;
    let mut paths = Vec::new();
    for argument in rest {
        match argument.as_str() {
            "--check" => set_format_mode(&mut mode, FormatMode::Check, "--check")?,
            "--write" => set_format_mode(&mut mode, FormatMode::Write, "--write")?,
            other if other.starts_with('-') => {
                return Err(format!(
                    "error: unrecognized option '{other}' for 'fmt'\n\n{}",
                    HELP.trim_end()
                ));
            }
            path => paths.push(PathBuf::from(path)),
        }
    }
    if paths.is_empty() {
        return Err(format!(
            "error: 'fmt' requires at least one source file\n\n{}",
            HELP.trim_end()
        ));
    }
    Ok(Command::Fmt {
        paths,
        mode: mode.unwrap_or(FormatMode::Print),
    })
}

fn set_format_mode(
    slot: &mut Option<FormatMode>,
    requested: FormatMode,
    flag: &str,
) -> Result<(), String> {
    match slot {
        Some(existing) if *existing != requested => Err(format!(
            "error: '{flag}' cannot be combined with the other formatting mode\n\n{}",
            HELP.trim_end()
        )),
        _ => {
            *slot = Some(requested);
            Ok(())
        }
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

fn format_files(paths: &[PathBuf], mode: FormatMode) -> ExitCode {
    let mut needs_attention = false;
    for path in paths {
        match format_file(path, mode) {
            Ok(reported) => needs_attention |= reported,
            Err(message) => {
                eprintln!("error: {message}");
                return ExitCode::from(2);
            }
        }
    }

    if needs_attention {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}

/// Returns whether this file should make the command exit with code 1.
fn format_file(path: &Path, mode: FormatMode) -> Result<bool, String> {
    let mut sources = SourceMap::new();
    let file = sources.load_file(path).map_err(|error| error.to_string())?;
    let (text, formatted) = {
        let Some(source) = sources.file(file) else {
            return Err(format!("failed to load '{}'", path.display()));
        };
        let text = source.text().to_owned();
        let lexed = lex(file, &text);
        if mode == FormatMode::Write && !lexed.comments().is_empty() {
            eprintln!(
                "error: '{}' contains comments; refusing to rewrite because comment-preserving formatting is not implemented",
                path.display()
            );
            return Ok(true);
        }
        match format_source(file, &text) {
            Ok(formatted) => (text, formatted),
            Err(diagnostics) => {
                for diagnostic in diagnostics {
                    eprintln!("{}", diagnostic.render_human(&sources));
                }
                return Ok(true);
            }
        }
    };

    match mode {
        FormatMode::Print => {
            print!("{formatted}");
            Ok(false)
        }
        FormatMode::Check => {
            if formatted == text {
                Ok(false)
            } else {
                eprintln!("error: '{}' is not canonically formatted", path.display());
                Ok(true)
            }
        }
        FormatMode::Write => {
            if formatted == text {
                Ok(false)
            } else {
                std::fs::write(path, formatted)
                    .map_err(|error| format!("failed to write '{}': {error}", path.display()))?;
                Ok(false)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Command, FormatMode, parse_args};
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

    #[test]
    fn fmt_defaults_to_printing() {
        assert_eq!(
            parse_args(&args(&["fmt", "Main.tgl"])).unwrap(),
            Command::Fmt {
                paths: vec![PathBuf::from("Main.tgl")],
                mode: FormatMode::Print
            }
        );
    }

    #[test]
    fn fmt_accepts_check_and_write_modes_around_paths() {
        assert_eq!(
            parse_args(&args(&["fmt", "--check", "Main.tgl", "User.tgl"])).unwrap(),
            Command::Fmt {
                paths: vec![PathBuf::from("Main.tgl"), PathBuf::from("User.tgl")],
                mode: FormatMode::Check
            }
        );
        assert_eq!(
            parse_args(&args(&["fmt", "Main.tgl", "--write"])).unwrap(),
            Command::Fmt {
                paths: vec![PathBuf::from("Main.tgl")],
                mode: FormatMode::Write
            }
        );
    }

    #[test]
    fn fmt_without_paths_or_with_conflicting_options_is_rejected() {
        assert!(
            parse_args(&args(&["fmt"]))
                .unwrap_err()
                .contains("'fmt' requires")
        );
        assert!(
            parse_args(&args(&["fmt", "--check"]))
                .unwrap_err()
                .contains("'fmt' requires")
        );
        let conflict = parse_args(&args(&["fmt", "--check", "--write", "Main.tgl"])).unwrap_err();
        assert!(conflict.contains("cannot be combined"));
        let unknown = parse_args(&args(&["fmt", "--unknown", "Main.tgl"])).unwrap_err();
        assert!(unknown.contains("unrecognized option '--unknown'"));
    }
}
