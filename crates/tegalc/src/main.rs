//! The `tegalc` compiler executable.
//!
//! The current executable provides `check`, which lexes, parses, and type
//! checks `.tgl` source files as one program using the implemented language
//! subset and renders diagnostics; `hir` and `mir`, which print the typed HIR
//! and MIR dumps for files that check cleanly; `build`, which emits a native
//! object with Cranelift and links a native executable; and `fmt`, which
//! prints, checks, or rewrites files in canonical form.

use std::env;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};

use tegal_backend_cranelift::{emit_object, emit_object_with_debug};
use tegal_diagnostics::{Diagnostic, render_json_report};
use tegal_fmt::format_source;
use tegal_hir::HirUnit;
use tegal_hir::dump as hir_dump;
use tegal_lexer::lex;
use tegal_linker::{LinkOptions, link_executable_with_options, write_runtime_source};
use tegal_mir::lower as lower_mir;
use tegal_parser::parse;
use tegal_source::{SourceMap, TEGAL_VERSION};
use tegal_typeck::check_program;

const HELP: &str = "\
tegalc - the Tegal compiler

USAGE:
    tegalc check <FILE>... [--format=human|json]
    tegalc hir <FILE>...
    tegalc mir <FILE>...
    tegalc fmt [--check | --write] <FILE>...
    tegalc build <FILE>... [-o <OUTPUT>] [-g | --debug] [--object <OBJECT>]...
    tegalc --help
    tegalc --version

COMMANDS:
    check <FILE>...    Parse and type check Tegal source files as one program
        --format=human  Human-readable diagnostics on standard error (default)
        --format=json   Print the versioned JSON diagnostics report to standard output
    hir <FILE>...      Print the typed HIR for files that check cleanly
    mir <FILE>...      Print the MIR for files that check and lower cleanly
    fmt <FILE>...      Print canonically formatted source to standard output
        --check        Exit 1 when a file differs from canonical formatting
        --write        Rewrite files in place (refuses files that contain comments)
    build <FILE>...    Compile one or more source files as one program to a
                       native executable
        -o, --output <PATH>
                       Write the executable to PATH (default:
                       build/<stem of first file>[.exe])
        -g, --debug    Emit DWARF debug information (source-line tables and
                       function DIEs; no local-variable or type info yet)
        --object <PATH>  Link a precompiled native object file into the
                       executable, for example C code called through
                       @Extern; may be repeated

OPTIONS:
    -h, --help         Print this help message
    -V, --version      Print compiler version

STATUS:
    The compiler lexes, parses, type checks, and lowers the implemented
    language subset through typed HIR and backend-neutral MIR to a native
    object file, then links it with the minimal C runtime using a system C
    compiler driver (clang, cc, or gcc). No VM and no garbage collector are
    involved. Source files passed to one command are checked together as one
    program; each file is a module with its own package and imports (ADR 0006).
    The subset includes an initial OOP object model (classes, fields,
    constructors, single inheritance, interfaces, abstract classes, static
    members, and static/dynamic dispatch; ADR 0011). Structs, arrays, enum
    payloads, exceptions, generics, method overloading, and non-constant
    static initializers are not yet supported by code generation; see
    docs/COMPILER_ARCHITECTURE.md.
    The formatter drops comments; comment-preserving formatting is not implemented.
";

#[derive(Debug, Eq, PartialEq)]
enum Command {
    Help,
    Version,
    Check(CheckOptions),
    Hir(Vec<PathBuf>),
    Mir(Vec<PathBuf>),
    Fmt {
        paths: Vec<PathBuf>,
        mode: FormatMode,
    },
    Build(BuildOptions),
}

#[derive(Debug, Eq, PartialEq)]
struct CheckOptions {
    paths: Vec<PathBuf>,
    format: OutputFormat,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum OutputFormat {
    Human,
    Json,
}

#[derive(Debug, Eq, PartialEq)]
struct BuildOptions {
    sources: Vec<PathBuf>,
    output: Option<PathBuf>,
    debug: bool,
    objects: Vec<PathBuf>,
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
            println!("tegalc {TEGAL_VERSION}");
            ExitCode::SUCCESS
        }
        Ok(Command::Check(options)) => check_files(&options),
        Ok(Command::Hir(paths)) => hir_files(&paths),
        Ok(Command::Mir(paths)) => mir_files(&paths),
        Ok(Command::Fmt { paths, mode }) => format_files(&paths, mode),
        Ok(Command::Build(options)) => build_command(&options),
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
        [command, rest @ ..] if command == "check" => parse_check_args(rest),
        [command, rest @ ..] if command == "hir" => {
            if rest.is_empty() {
                Err(format!(
                    "error: 'hir' requires at least one source file\n\n{}",
                    HELP.trim_end()
                ))
            } else {
                Ok(Command::Hir(rest.iter().map(PathBuf::from).collect()))
            }
        }
        [command, rest @ ..] if command == "mir" => {
            if rest.is_empty() {
                Err(format!(
                    "error: 'mir' requires at least one source file\n\n{}",
                    HELP.trim_end()
                ))
            } else {
                Ok(Command::Mir(rest.iter().map(PathBuf::from).collect()))
            }
        }
        [command, rest @ ..] if command == "fmt" => parse_fmt_args(rest),
        [command, rest @ ..] if command == "build" => parse_build_args(rest),
        [arg] => Err(format!(
            "error: unrecognized argument '{arg}'\n\n{}",
            HELP.trim_end()
        )),
        _ => Err(format!("error: too many arguments\n\n{}", HELP.trim_end())),
    }
}

fn parse_check_args(rest: &[String]) -> Result<Command, String> {
    let mut format: Option<OutputFormat> = None;
    let mut paths = Vec::new();
    let mut index = 0;
    while index < rest.len() {
        let argument = &rest[index];
        let value = if argument == "--format" {
            let Some(value) = rest.get(index + 1) else {
                return Err(format!(
                    "error: '--format' requires 'human' or 'json'\n\n{}",
                    HELP.trim_end()
                ));
            };
            index += 2;
            Some(value.as_str())
        } else if let Some(value) = argument.strip_prefix("--format=") {
            index += 1;
            Some(value)
        } else {
            None
        };
        if let Some(value) = value {
            set_output_format(&mut format, parse_output_format(value)?)?;
            continue;
        }
        if argument.starts_with('-') {
            return Err(format!(
                "error: unrecognized option '{argument}' for 'check'\n\n{}",
                HELP.trim_end()
            ));
        }
        paths.push(PathBuf::from(argument));
        index += 1;
    }
    if paths.is_empty() {
        return Err(format!(
            "error: 'check' requires at least one source file\n\n{}",
            HELP.trim_end()
        ));
    }
    Ok(Command::Check(CheckOptions {
        paths,
        format: format.unwrap_or(OutputFormat::Human),
    }))
}

fn parse_output_format(value: &str) -> Result<OutputFormat, String> {
    match value {
        "human" => Ok(OutputFormat::Human),
        "json" => Ok(OutputFormat::Json),
        other => Err(format!(
            "error: unknown format '{other}'; expected 'human' or 'json'\n\n{}",
            HELP.trim_end()
        )),
    }
}

fn set_output_format(
    slot: &mut Option<OutputFormat>,
    requested: OutputFormat,
) -> Result<(), String> {
    if slot.is_some() {
        return Err(format!(
            "error: '--format' may be specified only once\n\n{}",
            HELP.trim_end()
        ));
    }
    *slot = Some(requested);
    Ok(())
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

fn parse_build_args(rest: &[String]) -> Result<Command, String> {
    let mut sources: Vec<PathBuf> = Vec::new();
    let mut output: Option<PathBuf> = None;
    let mut debug = false;
    let mut objects: Vec<PathBuf> = Vec::new();
    let mut index = 0;
    while index < rest.len() {
        let argument = &rest[index];
        match argument.as_str() {
            "--object" => {
                let Some(value) = rest.get(index + 1) else {
                    return Err(format!(
                        "error: '{argument}' requires an object path\n\n{}",
                        HELP.trim_end()
                    ));
                };
                objects.push(PathBuf::from(value));
                index += 2;
            }
            "-o" | "--output" => {
                let Some(value) = rest.get(index + 1) else {
                    return Err(format!(
                        "error: '{argument}' requires an output path\n\n{}",
                        HELP.trim_end()
                    ));
                };
                if output.is_some() {
                    return Err(format!(
                        "error: '--output' specified more than once\n\n{}",
                        HELP.trim_end()
                    ));
                }
                output = Some(PathBuf::from(value));
                index += 2;
            }
            "-g" | "--debug" => {
                debug = true;
                index += 1;
            }
            other if other.starts_with('-') => {
                return Err(format!(
                    "error: unrecognized option '{other}' for 'build'\n\n{}",
                    HELP.trim_end()
                ));
            }
            path => {
                sources.push(PathBuf::from(path));
                index += 1;
            }
        }
    }
    if sources.is_empty() {
        return Err(format!(
            "error: 'build' requires a source file\n\n{}",
            HELP.trim_end()
        ));
    }
    Ok(Command::Build(BuildOptions {
        sources,
        output,
        debug,
        objects,
    }))
}

fn build_command(options: &BuildOptions) -> ExitCode {
    match build_file(options) {
        Ok(true) => ExitCode::from(1),
        Ok(false) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("error: {message}");
            ExitCode::from(2)
        }
    }
}

fn build_file(options: &BuildOptions) -> Result<bool, String> {
    let Some((unit, sources)) = analyze_files(&options.sources)? else {
        return Ok(true);
    };
    let mir = match lower_mir(&unit) {
        Ok(mir) => mir,
        Err(diagnostics) => {
            for diagnostic in &diagnostics {
                eprintln!("{}", diagnostic.render_human(&sources));
            }
            return Ok(true);
        }
    };
    let object = if options.debug {
        emit_object_with_debug(&mir, &sources)
    } else {
        emit_object(&mir)
    }
    .map_err(|error| format!("code generation failed: {error}"))?;
    let output = options
        .output
        .clone()
        .unwrap_or_else(|| default_output_path(&options.sources));
    if let Some(parent) = output.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)
            .map_err(|error| format!("failed to create '{}': {error}", parent.display()))?;
    }

    let work_dir = temp_build_dir();
    std::fs::create_dir_all(&work_dir)
        .map_err(|error| format!("failed to create '{}': {error}", work_dir.display()))?;
    let result = write_and_link(&work_dir, &object, &output, &options.objects, options.debug);
    let _ = std::fs::remove_dir_all(&work_dir);
    result.map_err(|error| format!("linking failed: {error}"))?;
    Ok(false)
}

fn write_and_link(
    work_dir: &Path,
    object: &[u8],
    output: &Path,
    extra_objects: &[PathBuf],
    debug: bool,
) -> Result<(), String> {
    let object_path = work_dir.join(if cfg!(windows) {
        "program.obj"
    } else {
        "program.o"
    });
    let runtime_path = work_dir.join("tegal_runtime.c");
    std::fs::write(&object_path, object)
        .map_err(|error| format!("failed to write '{}': {error}", object_path.display()))?;
    write_runtime_source(&runtime_path).map_err(|error| error.to_string())?;
    link_executable_with_options(
        &object_path,
        &runtime_path,
        output,
        LinkOptions {
            debug,
            extra_objects: extra_objects.to_vec(),
        },
    )
    .map_err(|error| error.to_string())
}

fn default_output_path(sources: &[PathBuf]) -> PathBuf {
    let stem = sources
        .first()
        .and_then(|source| source.file_stem())
        .and_then(|stem| stem.to_str())
        .filter(|stem| !stem.is_empty())
        .unwrap_or("program");
    PathBuf::from("build").join(format!("{stem}{}", env::consts::EXE_SUFFIX))
}

fn temp_build_dir() -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_nanos());
    env::temp_dir().join(format!("tegalc-build-{}-{nanos}", std::process::id()))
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

fn analyze_files(paths: &[PathBuf]) -> Result<Option<(HirUnit, SourceMap)>, String> {
    analyze_files_with_format(paths, OutputFormat::Human)
}

fn analyze_files_with_format(
    paths: &[PathBuf],
    format: OutputFormat,
) -> Result<Option<(HirUnit, SourceMap)>, String> {
    let mut sources = SourceMap::new();
    let mut files = Vec::with_capacity(paths.len());
    for path in paths {
        let file = sources.load_file(path).map_err(|error| error.to_string())?;
        files.push((file, path));
    }
    let mut units = Vec::with_capacity(files.len());
    let mut parse_diagnostics = Vec::new();
    for (file, path) in files {
        let Some(source) = sources.file(file) else {
            return Err(format!("failed to load '{}'", path.display()));
        };
        let (ast, diagnostics) = parse(file, source.text()).into_parts();
        parse_diagnostics.extend(diagnostics);
        units.push(ast);
    }
    if !parse_diagnostics.is_empty() {
        emit_diagnostics(&parse_diagnostics, &sources, format);
        return Ok(None);
    }

    let (unit, diagnostics) = check_program(&units).into_parts();
    if !diagnostics.is_empty() {
        emit_diagnostics(&diagnostics, &sources, format);
        return Ok(None);
    }
    Ok(Some((unit, sources)))
}

fn emit_diagnostics(diagnostics: &[Diagnostic], sources: &SourceMap, format: OutputFormat) {
    match format {
        OutputFormat::Human => {
            for diagnostic in diagnostics {
                eprintln!("{}", diagnostic.render_human(sources));
            }
        }
        OutputFormat::Json => {
            println!("{}", render_json_report(diagnostics, sources));
        }
    }
}

fn check_files(options: &CheckOptions) -> ExitCode {
    match analyze_files_with_format(&options.paths, options.format) {
        Ok(Some((_unit, sources))) => {
            if options.format == OutputFormat::Json {
                println!("{}", render_json_report(&[], &sources));
            }
            ExitCode::SUCCESS
        }
        Ok(None) => ExitCode::from(1),
        Err(message) => {
            eprintln!("error: {message}");
            ExitCode::from(2)
        }
    }
}

fn hir_files(paths: &[PathBuf]) -> ExitCode {
    match analyze_files(paths) {
        Ok(Some((unit, _sources))) => {
            print!("{}", hir_dump::unit(&unit));
            ExitCode::SUCCESS
        }
        Ok(None) => ExitCode::from(1),
        Err(message) => {
            eprintln!("error: {message}");
            ExitCode::from(2)
        }
    }
}

fn mir_files(paths: &[PathBuf]) -> ExitCode {
    let result = match analyze_files(paths) {
        Ok(result) => result,
        Err(message) => {
            eprintln!("error: {message}");
            return ExitCode::from(2);
        }
    };
    let Some((unit, sources)) = result else {
        return ExitCode::from(1);
    };
    match lower_mir(&unit) {
        Ok(mir) => {
            print!("{}", tegal_mir::dump::unit(&mir));
            ExitCode::SUCCESS
        }
        Err(diagnostics) => {
            for diagnostic in &diagnostics {
                eprintln!("{}", diagnostic.render_human(&sources));
            }
            ExitCode::from(1)
        }
    }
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
    use super::{BuildOptions, CheckOptions, Command, FormatMode, OutputFormat, parse_args};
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
            Command::Check(CheckOptions {
                paths: vec![PathBuf::from("Main.tgl"), PathBuf::from("User.tgl")],
                format: OutputFormat::Human,
            })
        );
    }

    #[test]
    fn check_accepts_human_and_json_output_formats() {
        assert_eq!(
            parse_args(&args(&["check", "--format=json", "Main.tgl"])).unwrap(),
            Command::Check(CheckOptions {
                paths: vec![PathBuf::from("Main.tgl")],
                format: OutputFormat::Json,
            })
        );
        assert_eq!(
            parse_args(&args(&["check", "Main.tgl", "--format", "json"])).unwrap(),
            Command::Check(CheckOptions {
                paths: vec![PathBuf::from("Main.tgl")],
                format: OutputFormat::Json,
            })
        );
        assert_eq!(
            parse_args(&args(&["check", "--format=human", "Main.tgl"])).unwrap(),
            Command::Check(CheckOptions {
                paths: vec![PathBuf::from("Main.tgl")],
                format: OutputFormat::Human,
            })
        );
    }

    #[test]
    fn check_rejects_invalid_or_repeated_format_options() {
        let unknown = parse_args(&args(&["check", "--format=xml", "Main.tgl"])).unwrap_err();
        assert!(unknown.contains("unknown format 'xml'"));
        let missing = parse_args(&args(&["check", "Main.tgl", "--format"])).unwrap_err();
        assert!(missing.contains("requires 'human' or 'json'"));
        let repeated = parse_args(&args(&[
            "check",
            "--format=json",
            "--format=human",
            "Main.tgl",
        ]))
        .unwrap_err();
        assert!(repeated.contains("may be specified only once"));
        let option = parse_args(&args(&["check", "--unknown", "Main.tgl"])).unwrap_err();
        assert!(option.contains("unrecognized option '--unknown'"));
    }

    #[test]
    fn check_without_paths_returns_an_error() {
        let error = parse_args(&args(&["check"])).unwrap_err();
        assert!(error.contains("'check' requires at least one source file"));
        assert!(error.contains("--help"));
    }

    #[test]
    fn hir_accepts_paths_and_requires_at_least_one() {
        assert_eq!(
            parse_args(&args(&["hir", "Main.tgl"])).unwrap(),
            Command::Hir(vec![PathBuf::from("Main.tgl")])
        );
        assert!(
            parse_args(&args(&["hir"]))
                .unwrap_err()
                .contains("'hir' requires at least one source file")
        );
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

    #[test]
    fn mir_accepts_paths_and_requires_at_least_one() {
        assert_eq!(
            parse_args(&args(&["mir", "Main.tgl"])).unwrap(),
            Command::Mir(vec![PathBuf::from("Main.tgl")])
        );
        assert!(
            parse_args(&args(&["mir"]))
                .unwrap_err()
                .contains("'mir' requires at least one source file")
        );
    }

    #[test]
    fn build_accepts_sources_and_optional_output() {
        assert_eq!(
            parse_args(&args(&["build", "Main.tgl"])).unwrap(),
            Command::Build(BuildOptions {
                sources: vec![PathBuf::from("Main.tgl")],
                output: None,
                debug: false,
                objects: Vec::new(),
            })
        );
        assert_eq!(
            parse_args(&args(&["build", "Main.tgl", "Math.tgl"])).unwrap(),
            Command::Build(BuildOptions {
                sources: vec![PathBuf::from("Main.tgl"), PathBuf::from("Math.tgl")],
                output: None,
                debug: false,
                objects: Vec::new(),
            })
        );
        assert_eq!(
            parse_args(&args(&["build", "Main.tgl", "-o", "out/Main.exe"])).unwrap(),
            Command::Build(BuildOptions {
                sources: vec![PathBuf::from("Main.tgl")],
                output: Some(PathBuf::from("out/Main.exe")),
                debug: false,
                objects: Vec::new(),
            })
        );
        assert_eq!(
            parse_args(&args(&["build", "--output", "app", "Main.tgl", "Math.tgl"])).unwrap(),
            Command::Build(BuildOptions {
                sources: vec![PathBuf::from("Main.tgl"), PathBuf::from("Math.tgl")],
                output: Some(PathBuf::from("app")),
                debug: false,
                objects: Vec::new(),
            })
        );
        assert_eq!(
            parse_args(&args(&["build", "-g", "Main.tgl"])).unwrap(),
            Command::Build(BuildOptions {
                sources: vec![PathBuf::from("Main.tgl")],
                output: None,
                debug: true,
                objects: Vec::new(),
            })
        );
        assert_eq!(
            parse_args(&args(&["build", "--debug", "Main.tgl", "-o", "app"])).unwrap(),
            Command::Build(BuildOptions {
                sources: vec![PathBuf::from("Main.tgl")],
                output: Some(PathBuf::from("app")),
                debug: true,
                objects: Vec::new(),
            })
        );
        assert_eq!(
            parse_args(&args(&[
                "build", "Main.tgl", "--object", "native.o", "--object", "extra.o"
            ]))
            .unwrap(),
            Command::Build(BuildOptions {
                sources: vec![PathBuf::from("Main.tgl")],
                output: None,
                debug: false,
                objects: vec![PathBuf::from("native.o"), PathBuf::from("extra.o")],
            })
        );
    }

    #[test]
    fn build_rejects_missing_or_conflicting_arguments() {
        assert!(
            parse_args(&args(&["build"]))
                .unwrap_err()
                .contains("'build' requires a source file")
        );
        assert!(
            parse_args(&args(&["build", "A.tgl", "-o"]))
                .unwrap_err()
                .contains("requires an output path")
        );
        assert!(
            parse_args(&args(&["build", "A.tgl", "-o", "x", "-o", "y"]))
                .unwrap_err()
                .contains("more than once")
        );
        assert!(
            parse_args(&args(&["build", "--unknown", "A.tgl"]))
                .unwrap_err()
                .contains("unrecognized option '--unknown'")
        );
        assert!(
            parse_args(&args(&["build", "A.tgl", "--object"]))
                .unwrap_err()
                .contains("requires an object path")
        );
    }
}
