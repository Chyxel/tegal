# 0016 — Deterministic deallocation for non-escaping explicit heap allocations

- **Status:** Accepted (Phase 5 partial slice; release placement and eligibility were
  extended by [0017](0017-scope-exact-heap-destruction.md) to scope-exact destruction,
  and [0020](0020-deterministic-destructors.md) adds `drop()` destructor calls before
  release; escaping allocations remain unreclaimed)
- **Date:** Phase 5
- **Related:** [0011](0011-oop-object-model.md),
  [0012](0012-initial-memory-safety-analysis.md),
  [0013](0013-escape-analysis-and-stack-placement.md),
  [0015](0015-explicit-storage-modifiers.md), [`../ROADMAP.md`](../ROADMAP.md),
  [`../MEMORY_MODEL.md`](../MEMORY_MODEL.md)
- **Roadmap milestone:** Phase 5 — Memory safety (item "Heap allocation and deterministic
  destruction", partial)

## Context

ADR 0011 introduced `new` through the runtime `tegal_alloc` helper and explicitly left
the block unfreed. ADR 0013 moves non-escaping automatic allocations to frame slots, and
ADR 0015 adds explicit `stack`/`heap`/`inline` storage modifiers. The remaining gap
is deallocation: heap blocks are never released, and the language spec (`docs/LANGUAGE_SPEC.md`
§12) notes that the destructor protocol (currently sketched as `drop()`) is not finalized.

## Decision

1. The C runtime gains `tegal_free(void *)`, which calls `free` on a heap reference and is
   a no-op for null. It is a runtime boundary only, matching the existing `tegal_alloc`
   and `tegal_null_check` helpers.
2. MIR gains `FreeObject { object, span }`, rendered as `free local#N` in dumps and emitted
   by the Cranelift backend as a call to `tegal_free`.
3. Escape analysis emits `FreeObject` before every `return` of a function for an
   explicit `heap` allocation only when all of these hold:
   - the allocation reference never escapes the function under the ADR 0013 escape rules;
   - the allocation is in the entry block and that block is not on a control-flow cycle,
     so the allocation executes exactly once and on every path to a `return`;
   - the destination local has exactly one defining instruction, so `FreeObject` releases
     the object that was actually allocated.
4. All other heap objects are still never freed: escaping allocations (including returned
   or stored references), allocations in other blocks or cycles, automatic heap placements,
   and objects whose local is reassigned. `@NoHeap` methods contain no `new`, so they
   never call `tegal_free` either.
5. There is no user-defined destructor, no field-by-field destruction ordering, no double
   destruction check beyond the static rules above, and no GC or reference counting. The
   language-level `drop()` protocol and scope-exact destruction (including early `return`,
   `break`, and `continue`) remain future work.

## Consequences

- Explicit non-escaping `heap` locals used in the function entry block are released
  deterministically before the function returns; programs observe the same behavior and
  no runtime observable change beyond memory release.
- Escaping heap allocations keep their ADR 0011 lifetime (never freed) and no memory-safety
  claim is made for them; the roadmap Phase 5 "Heap allocation and deterministic
  destruction" item is marked partial.
- MIR dumps show `free local#N` at scope exits, and backend `tegal_free`
  calls are covered by integration tests. ADR 0017 supersedes the entry-block and
  before-`return` placement rules above with scope-exact release at every lexical scope
  exit, including loops and `break`/`continue` paths.
