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
- [0006 — Multi-file modules, imports, and visibility (Phase 3 exit gate)](0006-multi-file-modules.md)
- [0007 — Proposed ecosystem primitives (coverage-first, Phase 8; proposed)](0007-proposed-ecosystem-primitives.md)
- [0008 — Member visibility enforcement (Phase 4 access-control slice)](0008-member-visibility.md)
- [0009 — Struct and enum value-type grammar slice (Phase 2)](0009-struct-and-enum-value-types.md)
- [0010 — DWARF debug information and source mapping (Phase 3)](0010-dwarf-debug-information.md)
- [0011 — OOP object model, layout, dispatch, and runtime allocation (Phase 4)](0011-oop-object-model.md)

ADR 0007 is a **proposed** scope record only; none of its ecosystem primitives is implemented,
mature, or audited. ADR 0008 is accepted and covers compile-time member visibility only; it
adds no runtime object support. ADR 0009 is accepted and covers the `struct`/`enum` grammar,
type-checking, and integer-ordinal enum lowering only; struct layout and runtime construction
remain unimplemented. ADR 0010 is accepted and covers DWARF 4 line-table and subprogram
DIEs for the Phase 3 code-generation subset only; variable/type debug information, unwind
tables, and PDB output remain unimplemented. ADR 0011 is accepted and covers the initial
Phase 4 OOP subset: classes, fields, constructors, single inheritance, interfaces, abstract
classes, static members, runtime allocation/null checks, and static/dynamic dispatch.
Generics, method overloading, arrays, structs at runtime, destruction/GC, and memory-safety
verification remain unimplemented.
