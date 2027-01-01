# ADR 0001 — Rust workspace foundation

**Status:** Accepted  
**Roadmap milestone:** Phase 0 — Design and repository foundation

## Context

The repository started as a documentation-only design baseline. The compiler
must be implemented in Rust first, and the architecture calls for small crates
with explicit boundaries. Phase 0 requires a buildable, tested compiler
skeleton while later phases add lexing, parsing, semantics, and code
generation.

## Decision

Create a Cargo workspace with only crates that currently have real content.
The initial foundation contained:

- `crates/tegalc` — compiler executable and command-line skeleton.
- `crates/tegal-source` — typed source identities, byte spans, source files,
  and the source map.
- `crates/tegal-diagnostics` — validated stable diagnostic codes, diagnostic
  data, and deterministic human-readable rendering.

Phase 1 later added `crates/tegal-lexer`, `crates/tegal-ast`, and
`crates/tegal-parser`; see ADR 0002.

The workspace uses Rust edition 2024 with a minimum Rust version of 1.85. The
toolchain file selects stable Rust with `rustfmt` and `clippy` components.

At the time of this ADR the foundation had no third-party runtime or development
dependencies. JSON diagnostics and richer CLI parsing are deferred until their
requirements are implemented and any dependency can be justified; ADR 0005 later
added Cranelift and `object` dependencies for the native backend.

Workspace lints warn on missing public documentation and forbid `unsafe` code
in the initial foundation.

## Consequences

- `cargo build`, `cargo test`, `cargo fmt`, and `cargo clippy` work from the
  repository root.
- New crates are added as their roadmap phase reaches them instead of creating
  empty placeholder crates.
- Source and diagnostic types can evolve with versioned serialization before
  they become cache or metadata formats.
- At the time of this ADR, `tegalc` exposed only `--help` and `--version` and did
  not claim lexing, analysis, or code generation capability; see "Later updates".
- Packages remain `publish = false` until the project license decision is
  finalized.

## Later updates

- Phase 1 added `tegal-lexer`, `tegal-ast`, `tegal-parser`, and `tegal-fmt`
  (ADR 0002, ADR 0003).
- Phases 2–3 added `tegal-hir`, `tegal-typeck`, `tegal-mir`,
  `tegal-backend-cranelift`, `tegal-linker`, `runtime/tegal_runtime.c`, and
  `tegal-bench` (ADR 0004–0006).
- `tegalc` now exposes `check`, `hir`, `mir`, `fmt`, and `build`; see
  `README.md`. Proposed Phase 7 ecosystem primitives are not implemented.
