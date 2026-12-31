# Benchmarks

## Purpose

Record measured frontend performance for the implemented Phase 0/1 crates. This is a
smoke-level micro-benchmark harness (`tegal-bench`) without external dependencies. It is not
a claim of parity with other compilers, backends, or build systems.

## Harness

`crates/tegal-bench` generates a deterministic synthetic workload of Tegal classes with
fields, constructors, methods, expressions, and control flow, then times:

- **lex** — `tegal_lexer::lex` over the generated source;
- **parse (lex+parse)** — `tegal_parser::parse` over the same source.

Each measurement runs one warm-up parse, then `--iterations` repetitions. The harness
checksums token/diagnostic/declaration counts and uses `std::hint::black_box` to prevent
elimination. The generated workload is asserted to parse without diagnostics in tests.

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
| Date | 2026-06-10 |
| Machine | AMD Ryzen 5 5500GT with Radeon Graphics (6 cores, 12 logical processors) |
| Operating system | Microsoft Windows 11 IoT Enterprise LTSC, version 10.0.26100 |
| Rust | `rustc 1.100.1 (20ddd0171 2026-11-25)` |
| Cargo | `cargo 1.100.1 (3acc79c0c 2026-11-05)` |
| Profile | release |
| Flags | none beyond the workspace settings (`opt-level` default for release) |
| Workload | synthetic, 20 classes, 12084 bytes |
| Iterations | 200 |

| Stage | Total | Average | Throughput |
| --- | --- | --- | --- |
| lex | 11.983 ms | 0.060 ms | 201.7 MB/s |
| parse (lex+parse) | 76.119 ms | 0.381 ms | 31.8 MB/s |

Because the harness is small and timing is sampled by wall clock, repeat runs vary by
roughly 5–20% (an earlier 20-iteration run reported 246.3 MB/s lex and 26.4 MB/s parse).
Compare runs only on the same machine, with the same compiler, profile, flags, and
workload.

## Limitations

- Single-threaded; no parallel scaling measurement yet.
- Measures lexing and parsing only; no name resolution, type checking, ownership/borrow
  checking, MIR, code generation, linking, or runtime.
- No per-phase breakdown beyond lex vs parse, and no memory/allocation measurement.
- No cold/warm compilation or incremental reuse benchmarks until those features exist.
- Not a substitute for the performance workstream in `docs/ROADMAP.md`.
