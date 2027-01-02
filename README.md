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
`docs/adr/0010-dwarf-debug-information.md`,
`docs/adr/0011-oop-object-model.md`,
`docs/adr/0012-initial-memory-safety-analysis.md`,
`docs/adr/0013-escape-analysis-and-stack-placement.md`,
`docs/adr/0022-raw-pointers-and-c-abi-ffi.md`,
`docs/adr/0024-casts-and-pointer-arithmetic.md`,
`docs/adr/0025-pointer-indexing.md`,
`docs/adr/0026-address-of-pointer-index.md`,
`docs/adr/0027-address-of-field.md`,
`docs/adr/0028-address-of-dereference.md`,
`docs/adr/0029-explicit-floating-point-casts.md`,
`docs/adr/0030-address-of-static-field.md`,
`docs/adr/0031-extern-data-globals.md`,
`docs/adr/0032-reject-returned-local-address.md`,
`docs/adr/0033-reject-returned-local-address-through-locals.md`,
`docs/adr/0034-void-raw-pointers.md`,
`docs/adr/0035-destructor-receiver-escape.md`, and
`docs/adr/0036-local-address-taint-through-memory-stores.md`). `tegalc` lexes, parses, and type checks the subset,
reports lexical, syntax, and semantic diagnostics through `tegalc check <FILE>...`,
prints the typed HIR through `tegalc hir <FILE>...`, prints backend-neutral MIR through
`tegalc mir <FILE>...`, builds a native executable from one or more source files through
`tegalc build <FILE>... [-o <PATH>] [-g | --debug] [--object <PATH>]...` (Cranelift
object emission plus a system C compiler driver linking a minimal C runtime and any extra
precompiled native object files passed with `--object`, for example C code called through
`@Extern`; `-g` adds DWARF 4 line-table and function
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
only; no local variables, types, or PDB). An initial Phase 5 static memory-safety
analysis subset runs in the type checker (ADR 0012): definite assignment (`TGL-E2022`),
explicit `move` of locals (`TGL-E2023`/`TGL-E2024`), lexically scoped `borrow`/`borrow mut`
with overlap rejection (`TGL-E2025`/`TGL-E2026`), transitive `@NoHeap` verification for
concrete methods plus `@NoHeap` contracts on abstract/interface methods, and whole-program
inference over concrete helpers and unannotated abstract/interface declarations whose
effective concrete implementations are all proven (`TGL-E2027`), and an
`@Unsafe`/`unsafe` call gate with override preservation (`TGL-E2028`). ADR 0022 adds
the initial raw-pointer and C ABI FFI subset: `ptr<T>`/`ptr<const T>` types, `&`/`&mut`
address-of on locals and `*` read/write dereference inside `unsafe` blocks or `@Unsafe`
methods (`TGL-E2028`, `TGL-E2034`), plus bodyless static class methods annotated
`@Extern("symbol")` with C ABI-compatible signatures, linked from native object files
passed to `tegalc build --object <PATH>` (`TGL-E2034`); raw pointers are unchecked and
not lifetime-tracked, and address-of a reference-typed local conservatively disables
release/drop so explicit `heap` objects in that function can leak. ADR 0024 adds
explicit `as` casts (integer narrowing/widening in safe code, plus `unsafe`-gated
pointer casts between C ABI-compatible pointees or `isize`/`usize`), scaled raw-pointer arithmetic
and compound pointer assignment, `ptr<T> - ptr<T>` element distance, and unsigned
pointer ordering comparisons (`TGL-E2028`, `TGL-E2034`, `TGL-E2006`). ADR 0025 adds
postfix `p[i]` raw-pointer indexing (read, assignment target, and compound assignment,
`unsafe`-gated and restricted to C ABI-compatible pointees; `TGL-E2028`, `TGL-E2034`).
ADR 0026 adds address-of a pointer index (`&p[i]` producing `ptr<const T>` and
`&mut p[i]` producing `ptr<T>` without a load or store, `unsafe`-gated; `TGL-E2028`,
`TGL-E2034`). ADR 0027 adds address-of an instance field (`&obj.field` producing
`ptr<const T>` and `&mut obj.field` producing `ptr<T>` from the field layout offset with
no field load or store, `unsafe`-gated; bare implicit `this` names are
rejected with `TGL-E2034` and `&mut` on a `final` field with `TGL-E2008`). ADR 0028 adds
address-of a dereference (`&*p` producing `ptr<const T>` and `&mut *p` producing
`ptr<T>` from the pointer value itself with no load or store, `unsafe`-gated; `&mut`
through `ptr<const T>` and non-pointer dereference operands report `TGL-E2034`). ADR 0029 adds explicit floating-point casts (`int`-family to/from
`float`/`double` and `float`/`double` narrowing/widening in safe code; float-to-integer
casts truncate toward zero and saturate, while pointer-to-float, float-to-pointer,
boolean, and reference casts are rejected). ADR 0030 adds address-of a static field
(`&Type.field` producing `ptr<const T>` and `&mut Type.field` producing `ptr<T>` from
the static field's global slot address with no load or store, `unsafe`-gated; `&mut`
on a `final` static field reports `TGL-E2008` and non-field member operands report
`TGL-E2034`). ADR 0031 adds extern data globals: `@Extern("symbol")` static class fields
with C ABI-compatible scalar/pointer types and no initializer are declared as imported C
data symbols (never defined by the Tegal object), and read, written, and addressed
under the `unsafe` gate (`TGL-E2028`; `final` writes and `&mut` report `TGL-E2008`;
non-static, initialized, non-class, or non-C-ABI fields report `TGL-E2034`). ADR 0032
rejects returning the direct address of a local variable (`&local`/`&mut local`,
including parameters and a value cast of the address) with `TGL-E2034` even inside
`unsafe`; ADR 0033 extends that rejection to a local address held in local variables,
copies, casts, and pointer arithmetic with a flow-insensitive per-function taint (it
never clears on reassignment and does not cross calls). ADR 0034
adds opaque C `void *` raw pointers: `ptr<void>` and `ptr<const void>` are accepted as
copyable, comparable, castable, and C ABI-compatible pointer types, while dereference,
indexing, address-of a dereference or index, and pointer arithmetic on them are
rejected with `TGL-E2034` until cast to a typed pointer. ADR 0036 extends the
returned-local-address taint through field, static-field, extern-global, dereference,
and pointer-index stores, rejecting later loads and returns of a stored local address
with `TGL-E2034` (flow-insensitive per unit; calls still do not propagate taint).
Escape analysis in MIR then places `new` objects that provably cannot outlive their frame
in a zero-initialized stack slot instead of calling `tegal_alloc` (ADR 0013); escaping,
returned, and loop-allocated objects stay on the heap.
Full lifetime/region inference, complete ARC/weak coverage, remaining raw-pointer/FFI
rules (function pointers, variadics, extern data beyond ADR 0031 scalar/pointer globals, inline assembly, C layout rules,
boolean/reference casts, array types, and pointer lifetime tracking beyond ADR 0032/ADR 0033/ADR 0036), and full memory-safety claims
are not implemented yet. Gresik is deferred to the end of the roadmap (Phase 9, after self-hosting)
and will be implemented in Tegal itself (ADR 0014); all Gresik commands and configuration
schemas are planned interfaces (`docs/GRESIK.md`), not executable tools. Tegal self-hosting is a later milestone
and must not be claimed until the Tegal compiler can build a reproducible compiler release
from Tegal source.

Roadmap status: Phase 0 is complete, Phases 1–2 are implemented for the initial grammar and
typed subsets (including `struct`/`enum` declarations and integer-ordinal enum values;
ADR 0009), Phase 3 is implemented for the initial native code-generation subset
(including DWARF line-table debug information for that subset; ADR 0010), Phase 4
implements the initial OOP subset with member-level access control (ADR 0008, ADR 0011),
Phase 5 implements partial memory-safety slices: static analysis and the `@Unsafe`/`unsafe`
boundary gate (ADR 0012), escape analysis and stack placement (ADR 0013), explicit
storage/destruction slices (ADR 0015–0017, ADR 0020), local `shared`/`weak` bindings
(ADR 0021), the initial raw-pointer/C ABI FFI subset with casts, pointer arithmetic,
pointer indexing, address-of a pointer index, address-of an instance field,
address-of a dereference, address-of a static field, extern data globals, direct,
through-local, and store-propagated returned-local-address rejection, opaque
`ptr<void>` raw pointers, explicit floating-point casts, and the destructor receiver
(`this`) escape check (ADR 0022, ADR 0024, ADR 0025,
ADR 0026, ADR 0027, ADR 0028, ADR 0029, ADR 0030, ADR 0031, ADR 0032, ADR 0033,
ADR 0034, ADR 0035, ADR 0036),
and whole-program
no-heap inference for concrete helpers and abstract/interface declarations (ADR 0019,
ADR 0023); the Phase 5 exit
gate is not met and the rest of Phase 5 remains open. Phase 6
(incremental and parallel compiler) is not started, Phase 7's ecosystem primitives are
**proposed / planned** coverage-first scope, Phase 8 self-hosting is not started, and
Phase 9 (Gresik) is deferred to the end of the roadmap so it can be implemented in Tegal
itself rather than as an early Rust tool (ADR 0014; see `docs/ROADMAP.md`). The proposed ecosystem scope covers memory/layout/allocator foundations,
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
- `crates/tegal-incremental/` — definition content hashes for incremental compilation (ADR 0038, partial; not yet used by `tegalc`).
- `crates/tegal-typeck/` — name resolution, type checking, HIR lowering, and the initial Phase 5 static memory-safety analysis (`safety.rs`, `@NoHeap`, and the `@Unsafe`/`unsafe` boundary; ADR 0012).
- `crates/tegal-mir/` — backend-neutral MIR, deterministic MIR lowering/dump, and escape analysis with automatic stack placement (`escape.rs`; ADR 0013).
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
- `docs/PHASE5_PLAN.md` — living Phase 5 slice plan with status, dependencies, ADRs, and tests.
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
