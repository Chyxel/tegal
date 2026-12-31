# Architecture Decision Records

Architecture Decision Records (ADRs) capture implementation and architecture
decisions that are narrower than the product decisions in
[`../DECISIONS.md`](../DECISIONS.md).

## Naming

ADRs are numbered sequentially in the form `NNNN-short-title.md`.

## Status values

- **Proposed** — under discussion; not binding.
- **Accepted** — implemented or actively being implemented.
- **Superseded** — replaced by a later ADR; link the replacement.

## Index

- [0001 — Rust workspace foundation](0001-rust-workspace-foundation.md)
- [0002 — Initial grammar subset](0002-initial-grammar-subset.md)
- [0003 — Formatter baseline, golden parser tests, and benchmark harness](0003-formatter-goldens-and-benchmarks.md)
- [0004 — Typed language core (Phase 2 subset)](0004-typed-language-core.md)
- [0005 — MIR, Cranelift code generation, and native linking (Phase 3 subset)](0005-mir-cranelift-codegen-and-linker.md)
