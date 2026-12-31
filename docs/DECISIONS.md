# Architecture and Product Decisions

This document records the current design baseline. Items marked “proposed” remain open until
validated by implementation and tests.

## Accepted identity decisions

| Decision | Current value |
|---|---|
| Language name | Tegal |
| Language source extension | `.tgl` |
| Compiler binary | `tegalc` |
| Build/package manager | Gresik |
| Properties file | `gresik.properties` |
| Structured build config | `gresik.yaml` |
| Project settings | `settings.yaml` |
| Lockfile | `gresik.lock` |
| `.grsk` extension | Explicitly rejected |
| `gradle.properties` | Not used |

## Language decisions

| Topic | Decision |
|---|---|
| Paradigm | OOP + structured + systems |
| Inheritance | Hybrid: single class inheritance, interfaces, composition |
| Ownership | Both implicit inference and explicit controls |
| Allocation | Stack and heap, plus inline and static storage |
| Shared ownership | Borrowing and explicit ARC |
| Syntax | Java-inspired plus systems extensions |
| Target | General-purpose plus AI/HPC |
| GC | None |
| VM | None |
| Compiler implementation | Rust first |
| Development backend | Cranelift |
| Release backend | LLVM |
| Compilation | Incremental, definition-oriented, parallel |

## Important clarifications

1. **No-heap is a guarantee, not a fifth physical memory region.** Stack, inline, and static
   storage can be used without dynamic heap allocation.
2. **ARC is not cycle-collecting.** Strong cycles require weak references or explicit cycle breaking.
3. **Implicit ownership is not permission to guess.** Ambiguous cases must produce diagnostics or
   require explicit syntax.
4. **Stack/heap placement must preserve lifetimes.** Escape analysis cannot override safety.
5. **Function-level compilation is dependency-aware.** Signature, layout, generic, or inline-body
   changes may invalidate dependents.
6. **Native runtime is allowed.** No VM means no bytecode interpreter; small runtime support for
   allocation, ARC, platform calls, or concurrency may still exist.
7. **Performance parity is a goal, not a guarantee.** Benchmark evidence is required.
8. **The Phase 3 runtime boundary is not memory safety.** The initial code-generation subset
   links a minimal C runtime and supports no heap allocation; it is not verified no-heap and
   does not justify memory-safety claims until Phase 5.

## Open decisions

- Final grammar and exact keywords.
- Whether `stack`, `heap`, and `inline` are declaration modifiers or allocation expressions.
- Exact object representation and ABI.
- Destructor protocol and panic behavior.
- Nullability representation and flow narrowing.
- Generic constraints, variance, and specialization.
- Exception/result model.
- Thread-safe versus local ARC types.
- Async state allocation model.
- YAML schema and configuration precedence finalization.
- Package registry protocol and trust/security model.
- Supported platforms and linker policy.
- Whether a leading UTF-8 byte order mark in `.tgl` source is accepted or rejected (it is
  currently rejected as `TGL-E0001`).
- How the formatter preserves comments, doc comments, and original line breaks once those
  are represented in the syntax tree (the current baseline drops comments and refuses
  in-place rewrites of commented files).
- Whether LLVM is mandatory or an optional backend in initial releases.
- How the initial standard library exposes `String` and the `print`/`println` builtins
  (they are currently resolved as external names and checker builtins respectively).
- Final object layout, symbol mangling, and calling convention beyond the Phase 3 subset ABI
  documented in `docs/adr/0005-mir-cranelift-codegen-and-linker.md`.
- Debug information and source-mapping format for native builds.
- Platform newline policy and standard library print formatting (the Phase 3 runtime
  currently writes `\n` deterministically on every platform and uses C `%g` for floats).
- Multi-file linking and module resolution policy (Phase 3 builds a single source file).
- Runtime allocation/ownership interface and how the C runtime boundary evolves once
  ownership and ARC exist.
