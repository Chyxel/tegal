<p align="center">
  <img src="../resources/assets/icons/svg/tegal-ikon.svg" alt="Tegal" width="40" height="40">
</p>

# Benchmarks

## Purpose

Record measured frontend performance for the implemented frontend crates (Phases 0–2).
This is a smoke-level micro-benchmark harness (`tegal-bench`) without external dependencies.
MIR lowering, code generation, linking, and native execution are not benchmarked yet. It is
not a claim of parity with other compilers, backends, or build systems.

## Harness

`crates/tegal-bench` generates a deterministic synthetic workload of Tegal classes with
fields, constructors, methods, expressions, and control flow, then times:

- **lex** — `tegal_lexer::lex` over the generated source;
- **parse (lex+parse)** — `tegal_parser::parse` over the same source;
- **check (lex+parse+typeck)** — `tegal_parser::parse` followed by `tegal_typeck::check`
  over the parsed unit.

Each measurement runs one warm-up parse and type check, then `--iterations` repetitions.
The harness checksums token/diagnostic/declaration counts and uses `std::hint::black_box`
to prevent elimination. The generated workload is asserted to parse and type check without
diagnostics in tests.

### Commands

```bash
cargo run --release -p tegal-bench -- --classes 20 --iterations 200
cargo run --release -p tegal-bench -- --classes 20 --iterations 200 --json
cargo run --release -p tegal-bench -- --help
```

## Recorded measurement

These numbers were measured on:

| Item | Value |
| --- | --- |
| Date | 2027-01-01 |
| Machine | AMD Ryzen 5 5500GT with Radeon Graphics (6 cores, 12 logical processors) |
| Operating system | Microsoft Windows 11 IoT Enterprise LTSC, version 10.0.26100 |
| Rust | `rustc 1.100.1 (20ddd0171 2026-11-25)` |
| Cargo | `cargo 1.100.1 (3acc79c0c 2026-11-05)` |
| Profile | release |
| Flags | none beyond the workspace settings (`opt-level` default for release) |
| Workload | synthetic, 20 classes, 11796 bytes |
| Iterations | 200 |

| Stage | Total | Average | Throughput |
| --- | --- | --- | --- |
| lex | 10.830 ms | 0.054 ms | 217.8 MB/s |
| parse (lex+parse) | 84.112 ms | 0.421 ms | 28.0 MB/s |
| check (lex+parse+typeck) | 130.124 ms | 0.651 ms | 18.1 MB/s |

The workload was reduced from 12084 bytes (when it still contained `extends Base`) to
11796 bytes by removing the unresolved `import bench.samples.Base;` line, which is rejected
under the multi-file import rules of ADR 0006. A previous run with the 11824-byte workload
on the same machine reported lex 0.049 ms (241.6 MB/s), parse 0.373 ms (31.7 MB/s), and
check 0.665 ms (17.8 MB/s); the differences are within the run-to-run variance below.

Because the harness is small and timing is sampled by wall clock, repeat runs vary by
roughly 5–20% (an earlier 20-iteration run reported 246.3 MB/s lex and 26.4 MB/s parse).
Compare runs only on the same machine, with the same compiler, profile, flags, and
workload.

## Limitations

- Single-threaded; no parallel scaling measurement yet.
- Measures lexing, parsing, and type checking only; no ownership/borrow checking, MIR, code
  generation, linking, or runtime.
- No per-phase breakdown beyond lex vs parse vs parse+typeck, and no memory/allocation
  measurement.
- No cold/warm compilation or incremental reuse benchmarks until those features exist.
- Proposed ecosystem primitives (`docs/LANGUAGE_SPEC.md` §15, `docs/ROADMAP.md` Phase 8) are
  not implemented and therefore have no benchmarks.
- Not a substitute for the performance workstream in `docs/ROADMAP.md`.
