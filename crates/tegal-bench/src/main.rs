//! Command-line entry point for the Tegal benchmark harness.

use std::env;
use std::process::ExitCode;

use tegal_bench::{BenchConfig, render_json, render_report, run};

const USAGE: &str = "\
tegal-bench - deterministic frontend micro-benchmark harness

USAGE:
    tegal-bench [--classes N] [--iterations N] [--json]
    tegal-bench --help

OPTIONS:
    --classes N       Number of generated classes (default 100)
    --iterations N    Timed iterations per stage (default 10)
    --json            Print a JSON object instead of a text report
    -h, --help        Print this help message
";

#[derive(Debug, Eq, PartialEq)]
enum Command {
    Help,
    Run { config: BenchConfig, json: bool },
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    match parse_args(&args) {
        Ok(Command::Help) => {
            print!("{USAGE}");
            ExitCode::SUCCESS
        }
        Ok(Command::Run { config, json }) => {
            let outcome = run(&config);
            if json {
                println!("{}", render_json(&config, &outcome));
            } else {
                print!("{}", render_report(&config, &outcome));
            }
            ExitCode::SUCCESS
        }
        Err(message) => {
            eprintln!("error: {message}\n\n{}", USAGE.trim_end());
            ExitCode::from(2)
        }
    }
}

fn parse_args(args: &[String]) -> Result<Command, String> {
    let mut config = BenchConfig::default();
    let mut json = false;
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--help" | "-h" => return Ok(Command::Help),
            "--json" => json = true,
            "--classes" => {
                index += 1;
                let value = args.get(index).ok_or("'--classes' requires a value")?;
                config.classes = parse_count("--classes", value)?;
            }
            "--iterations" => {
                index += 1;
                let value = args.get(index).ok_or("'--iterations' requires a value")?;
                config.iterations = parse_count("--iterations", value)?;
            }
            other => return Err(format!("unrecognized argument '{other}'")),
        }
        index += 1;
    }
    Ok(Command::Run { config, json })
}

fn parse_count(flag: &str, value: &str) -> Result<usize, String> {
    value.parse::<usize>().map_err(|_| {
        format!("invalid value '{value}' for '{flag}': expected a non-negative integer")
    })
}

#[cfg(test)]
mod tests {
    use super::{Command, parse_args};
    use tegal_bench::BenchConfig;

    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| (*value).to_owned()).collect()
    }

    #[test]
    fn defaults_match_the_bench_config_defaults() {
        assert_eq!(
            parse_args(&[]).unwrap(),
            Command::Run {
                config: BenchConfig::default(),
                json: false
            }
        );
    }

    #[test]
    fn flags_override_defaults() {
        assert_eq!(
            parse_args(&args(&["--classes", "5", "--iterations", "2", "--json"])).unwrap(),
            Command::Run {
                config: BenchConfig {
                    classes: 5,
                    iterations: 2
                },
                json: true
            }
        );
    }

    #[test]
    fn help_is_recognized() {
        assert_eq!(parse_args(&args(&["--help"])).unwrap(), Command::Help);
        assert_eq!(parse_args(&args(&["-h"])).unwrap(), Command::Help);
    }

    #[test]
    fn invalid_arguments_are_rejected() {
        assert!(
            parse_args(&args(&["--unknown"]))
                .unwrap_err()
                .contains("unrecognized")
        );
        assert!(
            parse_args(&args(&["--classes"]))
                .unwrap_err()
                .contains("requires a value")
        );
        assert!(
            parse_args(&args(&["--iterations", "-1"]))
                .unwrap_err()
                .contains("invalid value")
        );
        assert!(
            parse_args(&args(&["file.tgl"]))
                .unwrap_err()
                .contains("unrecognized")
        );
    }
}
