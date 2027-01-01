# 0015 — Explicit storage modifiers (`stack`, `heap`, `inline`) and escape enforcement

- **Status:** Accepted (Phase 5 partial slice; static object storage and inline
  aggregate fields remain unimplemented; heap deallocation point 7 is amended by ADR 0016
  for non-escaping explicit `heap` locals)
- **Date:** Phase 5
- **Related:** [0011](0011-oop-object-model.md),
  [0012](0012-initial-memory-safety-analysis.md),
  [0013](0013-escape-analysis-and-stack-placement.md), [`../ROADMAP.md`](../ROADMAP.md),
  [`../LANGUAGE_SPEC.md`](../LANGUAGE_SPEC.md), [`../MEMORY_MODEL.md`](../MEMORY_MODEL.md)

## Context

`docs/LANGUAGE_SPEC.md` §9 proposes explicit storage forms such as
`stack User local = new User("A");`, `heap User persistent = new User("B");`, and
`inline User embedded = new User("C");`. ADR 0013 implements automatic stack placement:
escape analysis moves a non-escaping `new` object into a zero-initialized frame slot.
The Phase 5 item "Inline and static storage" asks for explicit storage control, while the
exact grammar for `static` object initialization remains unfinalized in the language spec.

## Decision

1. Local variable declarations accept an optional storage class keyword (`stack`, `heap`,
   or `inline`) before `final` and the type, matching the documented forms:
   `stack User local = new User("A");`. The `var` spelling is allowed and infers the
   declared type from the `new` initializer.
2. A storage class is valid only for a class or interface type and only when the
   initializer is syntactically a `new` expression. Invalid uses report `TGL-E2029` in the
   type checker. This restriction keeps the Phase 5 slice small; storage classes on
   arbitrary reference initializers are future work.
3. HIR records the storage class on `HirLocal`. MIR `NewObject` records the final
   `storage` (`heap`, `stack`, or `inline`) and a `pinned` flag.
4. Escape analysis in `tegal-mir` keeps the ADR 0013 automatic behavior for unpinned
   allocations (non-escaping allocations in non-cyclic blocks become `stack`). Pinned
   allocations are never silently moved:
   - explicit `heap` always calls `tegal_alloc` and stays on the heap;
   - explicit `stack` uses a frame slot and is rejected with `TGL-E2030` when the
     allocation escapes the declaring function or is allocated in a block that may execute
     more than once;
   - explicit `inline` is represented in this slice as frame-embedded storage with no
     separate heap allocation (the same zero-initialized frame-slot representation and
     layout as `stack`) and has the same `TGL-E2030` escape and repeat-execution rejection.
5. Code generation treats `stack` and `inline` as a zero-initialized frame slot with the
   same object header and field layout as a heap object; no runtime helper is called for
   either. `inline` field/aggregate embedding inside another object's layout is **not**
   implemented yet.
6. `static` storage remains limited to scalar class static fields already implemented in
   Phase 4. Static object initialization, initialization order, and lifetime rules are not
   added by this ADR because the language spec leaves their grammar unfinalized.
7. Heap deallocation and deterministic destruction are unchanged: heap objects placed by
   explicit `heap` or by escaping `new` are still never freed, and there is no GC or
   reference counting.

## Consequences

- Programs can pin dynamic allocation (`heap`) or require frame-confined storage
  (`stack`, `inline`); misuse is rejected before code generation or during escape analysis
  rather than silently changing storage.
- `TGL-E2029` (type-checker storage declaration error) and `TGL-E2030` (MIR explicit
  storage escape/repeat-execution error) are stable diagnostic codes.
- Static object storage remains partial, so the roadmap Phase 5 "Inline and static
  storage" item is marked partial; lifetime/region inference, deterministic destruction,
  heap deallocation, ARC/weak references, and raw-pointer/FFI rules remain unimplemented.
