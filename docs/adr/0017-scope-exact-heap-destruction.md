# 0017 — Scope-exact deterministic destruction for non-escaping explicit heap locals

- **Status:** Accepted (Phase 5 partial slice; [0020](0020-deterministic-destructors.md)
  adds the user-defined `drop()` destructor protocol for the same non-escaping confined
  allocations; escaping allocations, automatic heap placements that escape, and
  static/inline embedding remain unimplemented)
- **Date:** Phase 5
- **Related:** [0011](0011-oop-object-model.md),
  [0012](0012-initial-memory-safety-analysis.md),
  [0013](0013-escape-analysis-and-stack-placement.md),
  [0015](0015-explicit-storage-modifiers.md),
  [0016](0016-deterministic-heap-deallocation.md), [`../ROADMAP.md`](../ROADMAP.md),
  [`../MEMORY_MODEL.md`](../MEMORY_MODEL.md)
- **Roadmap milestone:** Phase 5 — Memory safety (item "Heap allocation and deterministic
  destruction", partial)

## Context

ADR 0016 introduced deterministic `tegal_free` release for explicit `heap` locals, but
only when the allocation was defined once in the function entry block; the release ran
before every `return`. Explicit `heap` allocations in nested blocks or loops, and paths
that leave a scope through `break` or `continue`, were never released. That left
scope-exact destruction — releasing an object when ownership ends at the end of its
declaring scope — unimplemented and made explicit `heap` locals in loops leak every
iteration.

## Decision

1. MIR locals record the lexical scope that declared them (`MirLocal::scope`), and
   `MirFunction::scope_parents` stores the lexical scope tree with the function scope as
   scope `0`. `MirFunction::scope_within(inner, outer)` answers whether a scope is the
   same as or nested inside another.
2. MIR lowering tracks lexical drop scopes for blocks, `unsafe` blocks, `if`/`else`
   branches, loop bodies, and the function body. Declaring an explicit `heap` local
   records the `NewObject` destination local in the current scope's pending drop list.
3. Lowering emits `FreeObject` markers for pending allocations, in reverse declaration
   order, at every path that leaves the declaring scope:
   - the normal end of a block, branch, loop body, or function body (implicit return);
   - before a `return` from inside the scope, innermost scope first;
   - before `break` or `continue`, for scopes entered inside the loop body only, so
     allocations declared outside the loop stay alive.
   Markers are path-local: sibling branches and later loop iterations emit their own
   markers, and an allocation in a loop body is released at the end of every iteration
   that reached the declaration.
4. Escape analysis keeps a marker only when all of the following hold:
   - the allocation is an explicit pinned `heap` `NewObject`;
   - the allocation does not escape the function under the ADR 0013 escape rules
     (stored into a field or global, passed to an escaping parameter position, or
     returned);
   - every local that may alias the allocation reference — through copies, casts, or
     reference field loads — is declared in the allocation's scope or a nested scope,
     so no reference can outlive the scope exit.
   Every other `FreeObject` marker is removed and the object is never freed.
5. Explicit `heap` locals in non-cyclic blocks and loops are now eligible; the ADR 0016
   entry-block and single-definition restrictions are superseded by the scope rules
   above. The marker refers to the allocation's destination local, which is defined once
   by its `NewObject`, so later reassignment of the source-level local cannot release the
   wrong object or release twice.
6. No user-defined destructor protocol, field-by-field drop order, or panic/unwind
   behavior is added. Automatic heap placements (`new` without an explicit `heap`
   modifier), escaping allocations, and `stack`/`inline` allocations are unchanged:
   automatic non-escaping allocations use frame slots, explicit `stack`/`inline`
   allocations remain frame slots, and escaping objects are never freed. `@NoHeap`
   methods contain no `heap` `new`, so they never emit `tegal_free`.

## Consequences

- Non-escaping explicit `heap` locals are released at their lexical scope exit,
  including nested blocks, loops, `return`, `break`, and `continue`; a loop with an
  explicit heap local no longer leaks per iteration.
- A reference copied into an outer-scope local, stored into a field or global, or
  returned disables the release: the object stays allocated and is never freed,
  preserving the ADR 0011/0016 rule that escaping heap objects are not reclaimed.
- MIR dumps show `free local#N` at scope exits. Tests cover nested blocks, loop-body
  allocations, `break`/`continue` exits, outer-scope aliasing, and a native program run.
- ADR 0020 adds the user-defined `drop()` protocol for these same non-escaping confined
  allocations (destructor calls precede `tegal_free`); field drop order, panic/unwind
  behavior, reclamation of escaping heap objects, and inline/static object storage remain
  future Phase 5 work; the roadmap item stays partial and no full memory-safety claim is
  made.
