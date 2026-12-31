# Tegal + Gresik

Native, memory-safe systems programming with familiar Java-inspired syntax—no VM, no GC, and zero runtime reference-counting overhead.

- **Tegal (`.tgl`):** Statically typed language compiled to native code via **`tegalc`** (bootstrapped in Rust). Designed around compile-time ownership/borrowing, scoped arenas, and explicit `unsafe` boundaries.
- **Gresik:** Independent build system and package manager (`gresik.yaml`, `gresik.properties`, `settings.yaml`, `gresik.lock`).

This repository houses the specifications, architectural decisions, engineering rules, and staged roadmap toward a self-hosting Tegal compiler.

## Current status

The repository defines a **design baseline** and an initial Rust workspace: Phase 0
foundation is complete and Phase 1 frontend crates implement the initial Tegal subset (see
`docs/adr/0002-initial-grammar-subset.md` and `docs/adr/0003-formatter-goldens-and-benchmarks.md`).
`tegalc` lexes and parses the subset, reports lexical and syntax diagnostics through
`tegalc check <FILE>...`, and canonically formats source through `tegalc fmt` (comments are
not preserved yet). A benchmark harness (`tegal-bench`) and golden parser tests are in
place. Type checking, name resolution, code generation, and Gresik are not implemented
yet. Tegal self-hosting is a later milestone and must not be claimed until the Tegal
compiler can build a reproducible compiler release from Tegal source.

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
- `crates/tegalc/` — compiler executable with `check`, `fmt`, `--help`, and `--version`.
- `crates/tegal-source/` — typed file/module/definition IDs, source spans, and source map.
- `crates/tegal-diagnostics/` — stable diagnostic codes and diagnostic rendering.
- `crates/tegal-lexer/` — tokenizer for the initial `.tgl` lexical subset.
- `crates/tegal-ast/` — spanned abstract syntax tree and deterministic structural dump.
- `crates/tegal-parser/` — recursive-descent parser with error recovery and golden tests.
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

These commands run the implemented Phase 0/1 workspace:

```bash
cargo build --workspace
cargo test --workspace --all-targets
cargo run -p tegalc -- --version
cargo run -p tegalc -- check src/main/tegal/com/example/Main.tgl
cargo run -p tegalc -- fmt --check src/main/tegal/com/example/Main.tgl
cargo run --release -p tegal-bench -- --classes 20 --iterations 200
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
```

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
