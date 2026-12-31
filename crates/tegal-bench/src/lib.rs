//! Deterministic micro-benchmark harness for the Tegal frontend.
//!
//! The harness measures three stages over a generated, deterministic workload:
//! lexing alone through `tegal-lexer`, the parser through `tegal-parser::parse`
//! (which lexes and parses), and the typed core through `tegal-typeck::check`
//! over the parsed unit. Source generation happens once before timing so it is
//! excluded from measurements.
//!
//! The numbers are smoke benchmarks for spotting gross regressions; they are
//! not a substitute for release-profile measurements on dedicated hardware,
//! and they must always be reported together with the hardware, compiler
//! version, profile, flags, and workload size recorded by the tool.

use std::fmt::Write as _;
use std::hint::black_box;
use std::time::{Duration, Instant};

use tegal_source::FileId;

/// Benchmark configuration controlling workload size and repetition count.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct BenchConfig {
    /// Number of generated classes in the synthetic workload.
    pub classes: usize,
    /// Number of timed iterations for each stage.
    pub iterations: usize,
}

impl Default for BenchConfig {
    fn default() -> Self {
        Self {
            classes: 100,
            iterations: 10,
        }
    }
}

/// Measured results of one benchmark run.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct BenchOutcome {
    /// Byte length of the generated workload.
    pub workload_bytes: usize,
    /// Number of timed iterations per stage.
    pub iterations: usize,
    /// Total duration of the lexing stage.
    pub lex_total: Duration,
    /// Total duration of the full lex-plus-parse stage.
    pub parse_total: Duration,
    /// Total duration of the parse-plus-type-check stage.
    pub check_total: Duration,
}

impl BenchOutcome {
    /// Returns the average lexing duration per iteration.
    #[must_use]
    pub fn lex_per_iteration(&self) -> Duration {
        average(self.lex_total, self.iterations)
    }

    /// Returns the average lex-plus-parse duration per iteration.
    #[must_use]
    pub fn parse_per_iteration(&self) -> Duration {
        average(self.parse_total, self.iterations)
    }

    /// Returns the average parse-plus-type-check duration per iteration.
    #[must_use]
    pub fn check_per_iteration(&self) -> Duration {
        average(self.check_total, self.iterations)
    }

    /// Returns lexing throughput in bytes per second, if time elapsed.
    #[must_use]
    pub fn lex_bytes_per_second(&self) -> Option<f64> {
        throughput(self.workload_bytes, self.iterations, self.lex_total)
    }

    /// Returns full-frontend throughput in bytes per second, if time elapsed.
    #[must_use]
    pub fn parse_bytes_per_second(&self) -> Option<f64> {
        throughput(self.workload_bytes, self.iterations, self.parse_total)
    }

    /// Returns typed-core throughput in bytes per second, if time elapsed.
    #[must_use]
    pub fn check_bytes_per_second(&self) -> Option<f64> {
        throughput(self.workload_bytes, self.iterations, self.check_total)
    }
}

fn average(total: Duration, iterations: usize) -> Duration {
    if iterations == 0 {
        Duration::ZERO
    } else {
        total / u32::try_from(iterations).unwrap_or(u32::MAX)
    }
}

fn throughput(bytes: usize, iterations: usize, total: Duration) -> Option<f64> {
    let seconds = total.as_secs_f64();
    if seconds <= 0.0 || iterations == 0 {
        return None;
    }
    Some((bytes as f64 * iterations as f64) / seconds)
}

/// Generates a deterministic Tegal source workload with `classes` classes.
///
/// Each class declares fields, a constructor, and a method that exercise
/// declarations, operators, calls, and control flow. The generated source is
/// accepted by the initial typed subset, so all three benchmark stages run on
/// the same workload. The output depends only on `classes`, so benchmark runs
/// are comparable across invocations.
#[must_use]
pub fn generate_source(classes: usize) -> String {
    let mut source = String::from("package bench.generated;\n\nimport bench.samples.Base;\n\n");
    for index in 0..classes {
        let _ = write!(
            source,
            "public class Generated{index} {{
    private int value{index} = {index};
    private String label{index} = \"generated-{index}\";

    public Generated{index}(int value{index}) {{
        this.value{index} = value{index};
    }}

    public int compute{index}(int a, int b) {{
        int total = a + b * 2 - a / 3;
        if (total > 10) {{
            total += this.value{index};
        }} else if (total < -10) {{
            total -= 1;
        }} else {{
            total = total % 7;
        }}
        while (total > 100) {{
            total = total / 2;
        }}
        if (a == b) {{
            total += 1;
        }}
        return total;
    }}
}}
",
            index = index
        );
    }
    source
}

/// Runs the benchmark harness with `config`.
///
/// When `iterations` is zero nothing is timed and durations are zero.
/// `classes` zero still measures the fixed header text so throughput is
/// defined.
#[must_use]
pub fn run(config: &BenchConfig) -> BenchOutcome {
    let source = generate_source(config.classes);
    let workload_bytes = source.len();
    let file = FileId::new(0);

    // Warm-up so first-call page faults and lazy initialization do not skew
    // the first timed iteration.
    let warm = tegal_parser::parse(file, &source);
    let warm_check = tegal_typeck::check(warm.unit());
    black_box(warm.unit().declarations.len());
    black_box(warm_check.diagnostics().len());

    let mut lex_checksum = 0usize;
    let lex_total = measure(config.iterations, || {
        let result = tegal_lexer::lex(file, &source);
        lex_checksum = lex_checksum.wrapping_add(result.tokens().len());
        lex_checksum = lex_checksum.wrapping_add(result.diagnostics().len());
        black_box(&result);
    });
    black_box(lex_checksum);

    let mut parse_checksum = 0usize;
    let parse_total = measure(config.iterations, || {
        let result = tegal_parser::parse(file, &source);
        parse_checksum = parse_checksum.wrapping_add(result.unit().declarations.len());
        parse_checksum = parse_checksum.wrapping_add(result.diagnostics().len());
        black_box(&result);
    });
    black_box(parse_checksum);

    let mut check_checksum = 0usize;
    let check_total = measure(config.iterations, || {
        let parsed = tegal_parser::parse(file, &source);
        let checked = tegal_typeck::check(parsed.unit());
        check_checksum = check_checksum.wrapping_add(parsed.diagnostics().len());
        check_checksum = check_checksum.wrapping_add(checked.diagnostics().len());
        check_checksum = check_checksum.wrapping_add(checked.unit().types.len());
        black_box(&checked);
    });
    black_box(check_checksum);

    BenchOutcome {
        workload_bytes,
        iterations: config.iterations,
        lex_total,
        parse_total,
        check_total,
    }
}

fn measure(iterations: usize, mut body: impl FnMut()) -> Duration {
    if iterations == 0 {
        return Duration::ZERO;
    }
    let start = Instant::now();
    for _ in 0..iterations {
        body();
    }
    start.elapsed()
}

/// Renders a human-readable benchmark report including environment details.
#[must_use]
pub fn render_report(config: &BenchConfig, outcome: &BenchOutcome) -> String {
    let mut report = String::new();
    let _ = writeln!(
        report,
        "workload: synthetic ({} classes), {} bytes",
        config.classes, outcome.workload_bytes
    );
    let _ = writeln!(report, "iterations: {}", outcome.iterations);
    let _ = writeln!(
        report,
        "environment: os={} arch={} profile={} rustc={}",
        std::env::consts::OS,
        std::env::consts::ARCH,
        if cfg!(debug_assertions) {
            "debug"
        } else {
            "release"
        },
        option_env!("TEGAL_BENCH_RUSTC").unwrap_or("unknown"),
    );
    let _ = writeln!(
        report,
        "lex: total={:.3} ms avg={:.3} ms throughput={}",
        ms(outcome.lex_total),
        ms(outcome.lex_per_iteration()),
        throughput_text(outcome.lex_bytes_per_second())
    );
    let _ = writeln!(
        report,
        "parse (lex+parse): total={:.3} ms avg={:.3} ms throughput={}",
        ms(outcome.parse_total),
        ms(outcome.parse_per_iteration()),
        throughput_text(outcome.parse_bytes_per_second())
    );
    let _ = writeln!(
        report,
        "check (lex+parse+typeck): total={:.3} ms avg={:.3} ms throughput={}",
        ms(outcome.check_total),
        ms(outcome.check_per_iteration()),
        throughput_text(outcome.check_bytes_per_second())
    );
    report
}

/// Renders a JSON object with the same fields as [`render_report`].
#[must_use]
pub fn render_json(config: &BenchConfig, outcome: &BenchOutcome) -> String {
    let mut json = String::from("{");
    let _ = write!(
        json,
        "\"classes\":{},\"bytes\":{},\"iterations\":{},\"profile\":\"{}\",\"os\":\"{}\",\"arch\":\"{}\"",
        config.classes,
        outcome.workload_bytes,
        outcome.iterations,
        if cfg!(debug_assertions) {
            "debug"
        } else {
            "release"
        },
        std::env::consts::OS,
        std::env::consts::ARCH
    );
    let _ = write!(
        json,
        ",\"lex_total_ns\":{},\"lex_avg_ns\":{},\"parse_total_ns\":{},\"parse_avg_ns\":{},\"check_total_ns\":{},\"check_avg_ns\":{}",
        outcome.lex_total.as_nanos(),
        outcome.lex_per_iteration().as_nanos(),
        outcome.parse_total.as_nanos(),
        outcome.parse_per_iteration().as_nanos(),
        outcome.check_total.as_nanos(),
        outcome.check_per_iteration().as_nanos()
    );
    if let Some(value) = outcome.lex_bytes_per_second() {
        let _ = write!(json, ",\"lex_bytes_per_second\":{value:.3}");
    }
    if let Some(value) = outcome.parse_bytes_per_second() {
        let _ = write!(json, ",\"parse_bytes_per_second\":{value:.3}");
    }
    if let Some(value) = outcome.check_bytes_per_second() {
        let _ = write!(json, ",\"check_bytes_per_second\":{value:.3}");
    }
    json.push('}');
    json
}

fn ms(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1000.0
}

fn throughput_text(value: Option<f64>) -> String {
    match value {
        Some(bytes_per_second) => format!("{:.1} MB/s", bytes_per_second / 1_000_000.0),
        None => "n/a".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_source_is_deterministic() {
        assert_eq!(generate_source(3), generate_source(3));
        assert_ne!(generate_source(3), generate_source(4));
    }

    #[test]
    fn generated_source_parses_without_diagnostics() {
        for classes in [0, 1, 5] {
            let source = generate_source(classes);
            let parsed = tegal_parser::parse(FileId::new(0), &source);
            assert!(
                parsed.diagnostics().is_empty(),
                "unexpected diagnostics for {classes} classes: {:?}",
                parsed.diagnostics()
            );
            assert_eq!(parsed.unit().declarations.len(), classes);
        }
    }

    #[test]
    fn generated_source_type_checks_without_diagnostics() {
        for classes in [0, 1, 5] {
            let source = generate_source(classes);
            let parsed = tegal_parser::parse(FileId::new(0), &source);
            let checked = tegal_typeck::check(parsed.unit());
            assert!(
                checked.diagnostics().is_empty(),
                "unexpected semantic diagnostics for {classes} classes: {:?}",
                checked.diagnostics()
            );
            assert_eq!(checked.unit().types.len(), classes);
        }
    }

    #[test]
    fn run_respects_iteration_count_and_reports_workload_size() {
        let config = BenchConfig {
            classes: 2,
            iterations: 3,
        };
        let outcome = run(&config);
        assert_eq!(outcome.iterations, 3);
        assert_eq!(outcome.workload_bytes, generate_source(2).len());
        assert!(outcome.lex_total >= outcome.lex_per_iteration());
    }

    #[test]
    fn zero_iterations_produce_zero_timings() {
        let config = BenchConfig {
            classes: 1,
            iterations: 0,
        };
        let outcome = run(&config);
        assert_eq!(outcome.lex_total, Duration::ZERO);
        assert_eq!(outcome.parse_total, Duration::ZERO);
        assert_eq!(outcome.check_total, Duration::ZERO);
        assert_eq!(outcome.lex_bytes_per_second(), None);
        assert_eq!(outcome.check_bytes_per_second(), None);
    }

    #[test]
    fn report_and_json_include_the_workload() {
        let config = BenchConfig {
            classes: 1,
            iterations: 1,
        };
        let outcome = run(&config);
        let report = render_report(&config, &outcome);
        assert!(report.contains("synthetic (1 classes)"));
        assert!(report.contains("iterations: 1"));
        assert!(report.contains("parse (lex+parse)"));
        assert!(report.contains("check (lex+parse+typeck)"));
        let json = render_json(&config, &outcome);
        assert!(json.starts_with('{'));
        assert!(json.contains("\"classes\":1"));
        assert!(json.contains("\"iterations\":1"));
    }
}
