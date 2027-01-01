# Phase 5 implementation plan

Living plan for the unchecked Phase 5 items in [ROADMAP.md](ROADMAP.md). Every missing
sub-item from the text in parentheses of each unchecked roadmap box is split into small
slices with status, dependencies, ADR number, and tests. Slices are implemented one at a
time; a roadmap checkbox is ticked only when all of its sub-items are implemented,
tested, and documented.

Status values: **done**, **next**, **planned**, **blocked** (with reason), **needs
decision** (language semantics or syntax choice for the user).

## Completed Phase 5 slices (reference)

| ADR | Slice |
| --- | --- |
| 0012 | Initial static memory-safety analysis, `@Unsafe`/`unsafe` gate |
| 0013 | Escape analysis and automatic stack placement |
| 0015 | Explicit `stack`/`heap`/`inline` local storage modifiers |
| 0016, 0017 | Deterministic `tegal_free` release of non-escaping `heap` locals |
| 0018 | Last-use borrow regions |
| 0019, 0023 | Whole-program and abstract/interface `@NoHeap` inference |
| 0020 | Deterministic `drop()` destructor protocol (non-escaping allocations) |
| 0021 | Explicit `shared`/`weak` local bindings (opt-in ARC subset) |
| 0022 | Raw pointers and C ABI FFI subset (`ptr<T>`, `@Extern`) |
| 0024 | Explicit `as` casts and raw-pointer arithmetic |
| 0025 | Raw-pointer indexing `p[i]` |
| 0026 | Address-of a pointer index `&p[i]` |
| 0027 | Address-of an instance field `&obj.field` |
| 0028 | Address-of a dereference `&*p` |
| 0029 | Explicit floating-point casts |
| 0030 | Address-of a static field `&Type.field` |
| 0031 | Extern data globals (`@Extern("symbol")` static fields) |
| 0032, 0033 | Reject returning a local address (direct and through local variables) |
| 0034 | Opaque `ptr<void>` / `ptr<const void>` C `void *` raw pointers |
| 0035 | Destructor receiver (`this`) escape check for deterministic destruction |
| 0036 | Reject returning local addresses stored through fields and pointer stores |

## 0. Use-after-free from a destructor storing `this`

User-prioritized fix: a safe `void drop()` that stores `this` (for example
`Keep.saved = this`) compiles, and the object is then freed (explicit `heap`) or its
frame dies (`stack`/`inline`/frame slot), leaving a dangling reference in safe code.
`DropObject` in `crates/tegal-mir/src/escape.rs` is not checked against the
destructor's own escape summary.

- **P0 Destructor receiver escape summary** — status: **done** (ADR 0035);
  dependencies: existing interprocedural escape summaries in `escape.rs`; tests:
  `crates/tegal-mir/tests/mir.rs` (`destructor_storing_this_in_static_field_suppresses_drop_and_free`,
  `destructor_storing_this_in_instance_field_suppresses_drop_and_free`,
  `destructor_helper_storing_this_suppresses_drop_and_free`,
  `destructor_chain_with_escaping_destructor_suppresses_whole_chain`,
  `virtual_call_in_destructor_that_escapes_this_suppresses_drop_and_free`,
  `confined_destructor_with_virtual_call_keeps_drop_and_free`,
  `explicit_frame_storage_with_escaping_destructor_is_rejected`), `escape.rs` unit
  tests for unknown/external destructor callees and external reference arguments, and
  `crates/tegalc/tests/cli.rs` `build_does_not_publish_this_from_a_destructor`.
  Every destructor in the chain must satisfy `E(d, 0) = false`; unknown or external
  callees count as escaping. ARC-zero destructor invocation is still not implemented;
  when it is added it must apply the same rule (tracked in the ARC slice below).

## 1. Heap allocation and deterministic destruction (roadmap checkbox unchecked)

Missing sub-items from the roadmap text: ownership of escaping objects, reclamation of
escaping heap objects, field drop order, partial initialization cleanup, panic/abort
behavior.

- **H1 Field drop order** — status: **next**; dependencies: P0 and field layout/drop
  plumbing; ADR: 0037; tests: MIR drop-order assertions and a runtime CLI test checking
  reverse declaration order and derived-before-base order. User decision (form
  `01afbc62-c832-447f-80ee-e093e87c7a02`): reference fields are owning — a store into a
  reference field transfers ownership (source local becomes unusable), the owner's own
  `drop()` chain runs first, then reference fields are dropped in reverse declaration
  order and derived-before-base.
- **H2 Partial initialization cleanup** — status: **planned**; dependencies: H1;
  ADR: TBD; tests: constructor/field-initializer failure paths. User decision: abort-only
  — constructors cannot fail; partially initialized objects are never dropped, and a
  field that was never initialized stays null and is skipped.
- **H3 Ownership and reclamation of escaping heap objects** — status: **planned**;
  dependencies: H1; ADR: TBD; tests: ownership and leak runtime tests. User decision:
  owning reference fields transfer ownership into the field; escaping heap objects
  otherwise leak (no tracing GC, no implicit reference counting).
- **H4 Panic/abort behavior** — status: **blocked** (no panic, exception, or unwinding
  mechanism exists in the language or runtime); ADR: TBD; user decision: abort-only —
  runtime traps print `tegal runtime error: ...` and exit(1); destructors do not run on
  abort and no unwinding is added.

## 2. Explicit ARC and weak references (roadmap checkbox unchecked)

Missing sub-items from the roadmap text: shared fields, parameters, returns, arrays,
interfaces, destructors at strong count zero, cycle collection, thread-safe atomic
ownership.

- **A1 Destructor at strong count zero** — status: **planned**; dependencies: P0
  escape-summary rule applied to ARC-zero destructors; ADR: TBD; tests: runtime ARC
  release test with `drop()` running exactly once.
- **A2 Shared class fields** — status: **planned**; dependencies: A1; ADR: TBD; tests:
  typeck positive/negative and runtime retain/release tests.
- **A3 Shared parameters and returns** — status: **planned**; dependencies: A1/A2;
  ADR: TBD; tests: typeck and runtime ownership transfer tests.
- **A4 Shared interfaces** — status: **planned**; dependencies: A2/A3; ADR: TBD; tests:
  typeck and runtime dispatch/release tests.
- **A5 Shared arrays** — status: **blocked** (array types are not implemented in the
  language yet); ADR: TBD.
- **A6 Thread-safe atomic ownership** — status: **blocked** (threads and atomics are not
  implemented); ADR: TBD; user decision: defer — existing non-atomic `shared`/`weak`
  counts stay documented as single-thread-only, and the atomic variant is designed with
  Phase 7 threads.
- **A7 Documented cycle behavior and leak test** — status: **planned**; dependencies:
  A2/A3; ADR: TBD; tests: cycle test asserting the documented leak/no-collection
  behavior.

## 3. Lifetime/region inference (roadmap checkbox unchecked)

Missing sub-items from the roadmap text: interprocedural regions, field-sensitive
regions, explicit-annotation regions, field splitting, runtime borrow tracking. Existing
slice: borrow regions inferred from last use at statement granularity within the
declaring block; a loop that uses a borrow keeps the region live across the loop
(ADR 0018).

- **L1 CFG-based borrow liveness** — status: **planned**; dependencies: ADR 0018;
  ADR: TBD; tests: typeck borrow-region tests across branches/loops plus a shared
  monotone dataflow solver test.
- **L2 Interprocedural region summaries** — status: **planned**; dependencies: L1;
  ADR: TBD; tests: typeck tests for returned borrows and argument loans (`Ret(f)`
  per formal approach E; unknown callee rejected).
- **L3 Field-sensitive places, field splitting, and reborrowing** — status:
  **planned**; dependencies: L1 (and L2 for calls); ADR: TBD; tests: typeck tests for
  disjoint field borrows and nested place paths.
- **L4 Explicit-annotation regions** — status: **needs decision** (new annotations or
  syntax; only if proven needed per the task order); ADR: TBD.
- **L5 Runtime borrow tracking** — status: **needs decision** (only if static analysis
  proves insufficient; adds runtime state); ADR: TBD.

## 4. Inline and static storage (roadmap checkbox unchecked)

Missing sub-items from the roadmap text: inline field embedding, static object
initialization/order. Existing slice: explicit `stack`/`heap`/`inline` local
modifiers with escape and repeat-execution rejection (ADR 0015); `inline` currently
uses a zero-initialized frame slot with no field embedding.

- **S1 Static object storage and initialization order** — status: **planned**;
  dependencies: none for the syntax decision; ADR: TBD; tests: typeck/MIR/runtime.
  User decision: `static Class name = new Class(...);` class field, initialized in
  declaration order at program start before `main` (runtime startup calls generated
  initializers).
- **S2 Inline field embedding** — status: **planned**; dependencies: object field
  layout/drop order (H1) and a decision on embedded aggregate ownership; ADR: TBD;
  tests: MIR layout assertions and runtime field access tests.

## 5. Raw-pointer operations and C ABI FFI rules (roadmap checkbox unchecked)

Completed slices: ADR 0022, 0024, 0025, 0026, 0027, 0028, 0029, 0030, 0031, 0032,
0033, 0034, 0036 (see the reference table above). Missing sub-items from the roadmap text:
function pointers, variadic declarations, extern data beyond C ABI-compatible
scalar/pointer static fields, inline assembly, C layout/struct FFI rules,
boolean/reference casts, array types, and pointer lifetime/validity tracking beyond the
returned-local-address rejections.

- **F1 Pointer taint through memory stores** — status: **done** (ADR 0036);
  dependencies: ADR 0033 taint; tests: `crates/tegal-typeck/tests/typeck.rs`
  `returning_a_local_address_stored_through_memory_is_rejected` (instance field, static
  field, `@Extern` global, dereference store, pointer-index store, loaded local,
  arithmetic on a loaded field, assignment-expression return, and the
  `TGL-E2034`+`TGL-E2028` pair outside `unsafe`) and
  `storing_unrelated_pointers_does_not_taint_returns` (pointer-parameter stores, a
  tainted field with an unrelated parameter return, a different field, a static-field
  address, `*slot = 5; return *slot;`, and index store followed by an unrelated local).
  Model limits: per-`FieldId` field set and per-unit indirect flag, flow-insensitive,
  never clearing; calls still do not propagate taint.
- **F2 Boolean/reference casts** — status: **planned**; dependencies: none for pointer
  subset; ADR: TBD; tests: typeck rejection/acceptance and runtime tests if allowed.
- **F3 Function pointers** — status: **needs decision** (function type syntax, address
  of `@Extern` functions, calling convention, `null` and lifetime rules); ADR: TBD.
- **F4 Variadic `@Extern` declarations** — status: **blocked** (no variadic C ABI
  model or `va_list` representation; needs a design decision); ADR: TBD.
- **F5 C layout/struct FFI rules** — status: **blocked** (structs have no runtime
  layout or field access yet); ADR: TBD.
- **F6 Array types** — status: **blocked** (array types are not implemented); ADR: TBD.
- **F7 Inline assembly** — status: **needs decision** (syntax, backend support, and
  safety/unsafe boundary rules); ADR: TBD.
- **F8 Extern data beyond scalar/pointer fields** — status: **blocked** (depends on F3,
  F5, and F6); ADR: TBD.

## Working rules

1. Write the ADR (including how the slice could be unsound) and this plan update before
   implementation; add failing positive, rejection, and runtime tests first.
2. Implement the smallest coherent change; keep `#![forbid(unsafe_code)]`, no GC, and
   no implicit reference counting.
3. Run all CI commands from `.github/workflows/ci.yml` plus
   `python3 scripts/check_doc_links.py` and `git diff --check`, then update docs and
   commit/merge/push as authorized.
4. Re-read this file at the start of every session and continue from the next slice in
   section order (0 → 5), preferring slices that unblock parked items.
