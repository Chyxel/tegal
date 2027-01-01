<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="resources/assets/icons/svg/tegal-logo-latar-gelap.svg">
    <source media="(prefers-color-scheme: light)" srcset="resources/assets/icons/svg/tegal-logo-latar-terang.svg">
    <img src="resources/assets/icons/svg/tegal-logo-latar-terang.svg" alt="Tegal" height="64">
  </picture>
  &nbsp;&nbsp;
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="resources/assets/icons/svg/gresik-logo-latar-gelap.svg">
    <source media="(prefers-color-scheme: light)" srcset="resources/assets/icons/svg/gresik-logo-latar-terang.svg">
    <img src="resources/assets/icons/svg/gresik-logo-latar-terang.svg" alt="Gresik" height="64">
  </picture>
</p>

---

Native, memory-safe systems programming with familiar Java-inspired syntax—no VM, no GC, and zero runtime reference-counting overhead.

- **Tegal (`.tgl`):** Statically typed language compiled to native code via **`tegalc`** (bootstrapped in Rust). Designed around compile-time ownership/borrowing, scoped arenas, and explicit `unsafe` boundaries.
- **Gresik:** Independent build system and package manager (`gresik.yaml`, `gresik.properties`, `settings.yaml`, `gresik.lock`).

This repository houses the specifications, architectural decisions, engineering rules, and staged roadmap toward a self-hosting Tegal compiler.

## Current status

The repository defines a **design baseline** and an initial Rust workspace: Phase 0
foundation and Phase 1 frontend are complete, Phase 2 implements name resolution, type
checking, and typed HIR for an initial typed subset, and Phase 3 provides partial native
compilation for single- and multi-file programs (see
`docs/adr/0002-initial-grammar-subset.md`,
`docs/adr/0003-formatter-goldens-and-benchmarks.md`,
`docs/adr/0004-typed-language-core.md`,
`docs/adr/0005-mir-cranelift-codegen-and-linker.md`,
`docs/adr/0006-multi-file-modules.md`,
`docs/adr/0008-member-visibility.md`,
`docs/adr/0009-struct-and-enum-value-types.md`,
`docs/adr/0010-dwarf-debug-information.md`, and
`docs/adr/0011-oop-object-model.md`). `tegalc` lexes, parses, and type checks the subset,
reports lexical, syntax, and semantic diagnostics through `tegalc check <FILE>...`,
prints the typed HIR through `tegalc hir <FILE>...`, prints backend-neutral MIR through
`tegalc mir <FILE>...`, builds a native executable from one or more source files through
`tegalc build <FILE>... [-o <PATH>] [-g | --debug]` (Cranelift object emission plus a system
C compiler driver linking a minimal C runtime; `-g` adds DWARF 4 line-table and function
debug information to the object), and canonically formats source through `tegalc fmt`
(comments are not preserved yet). Source files passed to one command form one program:
each file is a module with its own package and imports, cross-module type references
require a `public` declaration, and member-level visibility is enforced in the type checker
(`private` within the declaring type, default within the module, `protected` within the
module and subclasses in any module, `public` across modules; `TGL-E2019`). A benchmark harness (`tegal-bench`) and golden parser
tests are in place. Code generation covers the Phase 3 subset (static methods, primitives,
enums, control flow, calls, printing) plus the initial Phase 4 OOP object model (classes,
instance fields/methods, constructors with `this`/`super`, single inheritance,
interfaces, abstract/final rules, static fields with constant initializers, `new` through
`tegal_alloc`, runtime null checks through `tegal_null_check`, and generated static/dynamic
dispatch; ADR 0011); structs, arrays, enum payloads, generics, method overloading, and
exceptions are still rejected with diagnostics. DWARF debug information is emitted for the
code-generation subset when `-g`/`--debug` is passed (source-line tables and function DIEs
only; no local variables, types, or PDB). Ownership checking, memory-safety claims, and
Gresik are not implemented yet; all Gresik commands and configuration schemas are planned
interfaces (`docs/GRESIK.md`), not executable tools. Tegal self-hosting is a later milestone
and must not be claimed until the Tegal compiler can build a reproducible compiler release
from Tegal source.

Roadmap status: Phase 0 is complete, Phases 1–2 are implemented for the initial grammar and
typed subsets (including `struct`/`enum` declarations and integer-ordinal enum values;
ADR 0009), Phase 3 is implemented for the initial native code-generation subset
(including DWARF line-table debug information for that subset; ADR 0010), Phase 4
implements the initial OOP subset with member-level access control (ADR 0008, ADR 0011),
Phases 5–7 are not started, Phase 8's ecosystem primitives are
**proposed / planned** coverage-first scope, and Phase 9 self-hosting is not started (see
`docs/ROADMAP.md`). The proposed ecosystem scope covers memory/layout/allocator foundations,
packet and networking primitives, windowing and graphics foundations, numeric and
formal-verification math tracks, and general ecosystem basics (text/UTF-8, filesystem/process,
concurrency, reflection/derive/macros, and `Result` error handling). None of these proposed
primitives is implemented, mature, or audited yet; see `docs/LANGUAGE_SPEC.md` §15 and
`docs/DECISIONS.md`.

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

- `PRD.md` — top-level product requirements (summary; detailed FRs in `docs/PRD.md`).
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
- `runtime/tegal_runtime.c` — minimal C runtime for print builtins, runtime initialization, `tegal_alloc`, and `tegal_null_check`.
- `resources/assets/icons/` — official Tegal and Gresik icons and logos (SVG and PNG); see `docs/BRANDING.md`.
- `crates/tegal-fmt/` — canonical formatter baseline (AST-based, drops comments).
- `crates/tegal-bench/` — deterministic frontend benchmark harness.
- `docs/adr/` — architecture decision records (accepted decisions and proposed ecosystem scope).
- `.github/workflows/ci.yml` — formatting, linting, tests, documentation-link check, and a benchmark smoke run.
- `scripts/check_doc_links.py` — internal Markdown link and repository path checker.
- `docs/PRD.md` — detailed functional requirements, proposed ecosystem FRs, and release-gate status.
- `docs/ROADMAP.md` — phased implementation and bootstrap plan (canonical roadmap; no root `ROADMAP.md`).
- `docs/LANGUAGE_SPEC.md` — Tegal language specification draft, including §15 proposed ecosystem primitives.
- `docs/GETTING_STARTED.md` — proposed user-facing language guide.
- `docs/PROJECT_STRUCTURE.md` — source/project layout conventions.
- `docs/GRESIK.md` — build system and package manager design.
- `docs/COMPILER_ARCHITECTURE.md` — Rust compiler architecture.
- `docs/MEMORY_MODEL.md` — allocation, ownership, borrowing, and safety.
- `docs/AI_TOOLING.md` — diagnostics and AI-friendly compiler interface.
- `docs/BENCHMARKS.md` — benchmark harness methodology and recorded measurements.
- `docs/BOOTSTRAP.md` — staged transition from Rust implementation to Tegal self-hosting.
- `docs/DECISIONS.md` — accepted decisions and unresolved design questions.
- `docs/BRANDING.md` — brand asset inventory, naming, palette, and Markdown usage.

## Development commands (available now)

These commands run the implemented Phase 0–4 workspace (paths below assume a project with
the standard layout from `docs/PROJECT_STRUCTURE.md`; no example project is committed):

```bash
cargo build --workspace
cargo test --workspace --all-targets
cargo run -p tegalc -- --version
cargo run -p tegalc -- check src/main/tegal/com/example/Main.tgl
cargo run -p tegalc -- hir src/main/tegal/com/example/Main.tgl
cargo run -p tegalc -- mir src/main/tegal/com/example/Main.tgl
cargo run -p tegalc -- build src/main/tegal/com/example/Main.tgl -o build/Main
cargo run -p tegalc -- build -g src/main/tegal/com/example/Main.tgl -o build/Main
cargo run -p tegalc -- fmt --check src/main/tegal/com/example/Main.tgl
cargo run --release -p tegal-bench -- --classes 20 --iterations 200
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
python3 scripts/check_doc_links.py
```

`tegalc build` requires a system C compiler driver (`clang`, `cc`, or `gcc`, or the `CC`
environment variable) on `PATH`. Without `-o`, the executable is written to
`build/<stem of the first file>[.exe]` in the current working directory. Source files
passed to one command are checked together as one program: each file is a module with its
own package and imports, for example `tegalc build Main.tgl Math.tgl -o build/Main`
(ADR 0006).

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
