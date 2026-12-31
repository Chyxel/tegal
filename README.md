# Tegal + Gresik — Starter Bundle

**Tegal** is the proposed native, memory-safe, Java-inspired systems programming language.
**Gresik** is its build system and package manager.

This repository is a planning and implementation starter. It contains product requirements,
language documentation, compiler architecture, repository conventions, and a staged roadmap
toward a self-hosting Tegal compiler.

## Current status

The repository defines a **design baseline** and an initial Phase 0 Rust workspace skeleton.
`tegalc` currently exposes only `--help` and `--version`; lexing, parsing, type checking, and
code generation are not implemented yet. Tegal self-hosting is a later milestone and must not
be claimed until the Tegal compiler can build a reproducible compiler release from Tegal source.

## Identity

| Item | Decision |
|---|---|
| Language | Tegal |
| Source extension | `.tgl` |
| Compiler executable | `tegalc` |
| Build/package tool | Gresik |
| Gresik properties | `gresik.properties` |
| Gresik structured config | `gresik.yaml` |
| Project settings | `settings.yaml` |
| Dependency lockfile | `gresik.lock` |
| Build output | `build/` |
| Initial compiler implementation | Rust |
| Development codegen | Cranelift |
| Optimized codegen | LLVM |
| Execution | Native AOT; no VM; no GC |

There is deliberately **no `.grsk` file extension** and no `gradle.properties`.

## Repository map

- `PRD.md` — top-level product requirements.
- `AGENTS.md` — instructions for AI coding agents and contributors.
- `crates/tegalc/` — compiler executable skeleton and CLI tests.
- `crates/tegal-source/` — typed file/module/definition IDs, source spans, and source map.
- `crates/tegal-diagnostics/` — stable diagnostic codes and diagnostic rendering.
- `docs/adr/` — architecture decision records.
- `.github/workflows/ci.yml` — formatting, linting, and test CI.
- `docs/PRD.md` — detailed product requirements and acceptance criteria.
- `docs/ROADMAP.md` — phased implementation and bootstrap plan.
- `docs/LANGUAGE_SPEC.md` — Tegal language specification draft.
- `docs/GETTING_STARTED.md` — proposed user-facing language guide.
- `docs/PROJECT_STRUCTURE.md` — source/project layout conventions.
- `docs/GRESIK.md` — build system and package manager design.
- `docs/COMPILER_ARCHITECTURE.md` — Rust compiler architecture.
- `docs/MEMORY_MODEL.md` — allocation, ownership, borrowing, and safety.
- `docs/AI_TOOLING.md` — diagnostics and AI-friendly compiler interface.
- `docs/BOOTSTRAP.md` — staged transition from Rust implementation to Tegal self-hosting.
- `docs/DECISIONS.md` — accepted decisions and unresolved design questions.

## Development commands (available now)

These commands run the Phase 0 skeleton:

```bash
cargo build --workspace
cargo test --workspace --all-targets
cargo run -p tegalc -- --version
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
```

## Suggested first commands (once implemented)

```bash
gresik init MyApplication
cd MyApplication
gresik check
gresik build
gresik run
```

These commands are planned interfaces, not yet implemented.
