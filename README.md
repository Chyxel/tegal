# Tegal + Gresik

Native, memory-safe systems programming with familiar Java-inspired syntax—no VM, no GC, and zero runtime reference-counting overhead.

- **Tegal (`.tgl`):** Statically typed language compiled to native code via **`tegalc`** (bootstrapped in Rust). Designed around compile-time ownership/borrowing, scoped arenas, and explicit `unsafe` boundaries.
- **Gresik:** Independent build system and package manager (`gresik.yaml`, `gresik.properties`, `settings.yaml`, `gresik.lock`).

This repository houses the specifications, architectural decisions, engineering rules, and staged roadmap toward a self-hosting Tegal compiler.

## Current status

The repository defines a **design baseline** and an initial Rust workspace: Phase 0
foundation and Phase 1 frontend are complete, Phase 2 implements name resolution, type
checking, and typed HIR for an initial typed subset, and Phase 3 provides partial
single-file native compilation (see `docs/adr/0002-initial-grammar-subset.md`,
`docs/adr/0003-formatter-goldens-and-benchmarks.md`,
`docs/adr/0004-typed-language-core.md`, and
`docs/adr/0005-mir-cranelift-codegen-and-linker.md`). `tegalc` lexes, parses, and type
checks the subset, reports lexical, syntax, and semantic diagnostics through `tegalc check
<FILE>...`, prints the typed HIR through `tegalc hir <FILE>...`, prints backend-neutral
MIR through `tegalc mir <FILE>...`, builds a single-file native executable through `tegalc
build <FILE> [-o <PATH>]` (Cranelift object emission plus a system C compiler driver
linking a minimal C runtime), and canonically formats source through `tegalc fmt` (comments
are not preserved yet). A benchmark harness (`tegal-bench`) and golden parser tests are in
place. Code generation covers an initial subset only (static methods, primitives, control
flow, calls, printing); instance members, objects, and arrays are rejected with
diagnostics. Debug symbols, multi-file builds, ownership checking, memory-safety claims,
and Gresik are not implemented yet. Tegal self-hosting is a later milestone and must not
be claimed until the Tegal compiler can build a reproducible compiler release from Tegal
source.

## Identity

| Item                            | Decision                 |
| ------------------------------- | ------------------------ |
| Language                        | Tegal                    |
| Source extension                | `.tgl`                   |
| Compiler executable             | `tegalc`                 |
| Build/package tool              | Gresik                   |
| Gresik properties               | `gresik.properties`      |
| Gresik structured config        | `gresik.yaml`            |
| Project settings                | `settings.yaml`          |
| Dependency lockfile             | `gresik.lock`            |
| Build output                    | `build/`                 |
| Initial compiler implementation | Rust                     |
| Development codegen             | Cranelift                |
| Optimized codegen               | LLVM                     |
| Execution                       | Native AOT; no VM; no GC |

There is deliberately **no `.grsk` file extension** and no `gradle.properties`.

## Repository map

- `PRD.md` — top-level product requirements.
- `AGENTS.md` — instructions for AI coding agents and contributors.
- `crates/tegalc/` — compiler executable with `check`, `hir`, `mir`, `build`, `fmt`, `--help`, and `--version`.
- `crates/tegal-source/` — typed file/module/definition IDs, source spans, and source map.
- `crates/tegal-diagnostics/` — stable diagnostic codes and diagnostic rendering.
- `crates/tegal-lexer/` — tokenizer for the initial `.tgl` lexical subset.
- `crates/tegal-ast/` — spanned abstract syntax tree and deterministic structural dump.
- `crates/tegal-parser/` — recursive-descent parser with error recovery and golden tests.
- `crates/tegal-hir/` — typed HIR with typed IDs and a deterministic structural dump.
- `crates/tegal-typeck/` — name resolution, type checking, and HIR lowering for the typed subset.
- `crates/tegal-mir/` — backend-neutral MIR and deterministic MIR lowering/dump.
- `crates/tegal-backend-cranelift/` — Cranelift native object-file backend for MIR.
- `crates/tegal-linker/` — native linker driver for emitted objects and the embedded runtime.
- `runtime/tegal_runtime.c` — minimal C runtime for print builtins and runtime initialization.
- `crates/tegal-fmt/` — canonical formatter baseline (AST-based, drops comments).
- `crates/tegal-bench/` — deterministic frontend benchmark harness.
- `docs/adr/` — architecture decision records, including the initial grammar subset.
- `.github/workflows/ci.yml` — formatting, linting, tests, and a benchmark smoke run.
- `docs/PRD.md` — detailed product requirements and acceptance criteria.
- `docs/ROADMAP.md` — phased implementation and bootstrap plan.
- `docs/LANGUAGE_SPEC.md` — Tegal language specification draft.
- `docs/GETTING_STARTED.md` — proposed user-facing language guide.
- `docs/PROJECT_STRUCTURE.md` — source/project layout conventions.
- `docs/GRESIK.md` — build system and package manager design.
- `docs/COMPILER_ARCHITECTURE.md` — Rust compiler architecture.
- `docs/MEMORY_MODEL.md` — allocation, ownership, borrowing, and safety.
- `docs/AI_TOOLING.md` — diagnostics and AI-friendly compiler interface.
- `docs/BENCHMARKS.md` — benchmark harness methodology and recorded measurements.
- `docs/BOOTSTRAP.md` — staged transition from Rust implementation to Tegal self-hosting.
- `docs/DECISIONS.md` — accepted decisions and unresolved design questions.

## Development commands (available now)

These commands run the implemented Phase 0–3 workspace:

```bash
cargo build --workspace
cargo test --workspace --all-targets
cargo run -p tegalc -- --version
cargo run -p tegalc -- check src/main/tegal/com/example/Main.tgl
cargo run -p tegalc -- hir src/main/tegal/com/example/Main.tgl
cargo run -p tegalc -- mir src/main/tegal/com/example/Main.tgl
cargo run -p tegalc -- build src/main/tegal/com/example/Main.tgl -o build/Main
cargo run -p tegalc -- fmt --check src/main/tegal/com/example/Main.tgl
cargo run --release -p tegal-bench -- --classes 20 --iterations 200
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
```

`tegalc build` requires a system C compiler driver (`clang`, `cc`, or `gcc`, or the `CC`
environment variable) on `PATH`. Without `-o`, the executable is written to
`build/<stem>[.exe]` in the current working directory.

Regenerate parser golden expectations after an intentional change:

```bash
UPDATE_GOLDEN=1 cargo test -p tegal-parser --test golden
```

On PowerShell, set the variable first: `$env:UPDATE_GOLDEN='1'; cargo test -p tegal-parser --test golden`.

## Suggested first commands (once implemented)

```bash
gresik init MyApplication
cd MyApplication
gresik check
gresik build
gresik run
```

These commands are planned interfaces, not yet implemented.
