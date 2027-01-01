# 0021 — Explicit `shared`/`weak` local bindings (opt-in ARC subset)

- **Status:** Accepted (Phase 5 partial slice; local non-atomic reference counts only;
  no destructors on shared objects, no fields/parameters/returns/fields of shared type,
  no thread-safe variant, no cycle collection, and no full memory-safety claim)
- **Date:** Phase 5
- **Related:** [0011](0011-oop-object-model.md),
  [0012](0012-initial-memory-safety-analysis.md),
  [0013](0013-escape-analysis-and-stack-placement.md),
  [0015](0015-explicit-storage-modifiers.md),
  [0016](0016-deterministic-heap-deallocation.md),
  [0017](0017-scope-exact-heap-destruction.md),
  [0019](0019-whole-program-no-heap-inference.md),
  [0020](0020-deterministic-destructors.md),
  [`../LANGUAGE_SPEC.md`](../LANGUAGE_SPEC.md),
  [`../MEMORY_MODEL.md`](../MEMORY_MODEL.md), [`../DECISIONS.md`](../DECISIONS.md),
  [`../ROADMAP.md`](../ROADMAP.md)
- **Roadmap milestone:** Phase 5 — Memory safety (item "Explicit ARC and weak references",
  partial)

## Context

`docs/LANGUAGE_SPEC.md` §11 and `docs/PRD.md` FR-MEM-004 describe explicit ARC with
`shared` and `weak` references: deterministic reference counting, not tracing GC, with
strong cycles leaking unless broken with weak references. `AGENTS.md` rule 6 forbids
implicit or hot-path reference-counting overhead and requires an explicit ADR for any
exception. `docs/DECISIONS.md` clarification 11 recorded that these requirements were
not yet reconciled and authorized no runtime ARC implementation.

This ADR records the first opt-in slice and the rule-6 exception. Only bindings declared
`shared` or `weak` in Tegal source use reference counting. Ordinary owned objects, `new`
allocations, parameter passing, field access, method calls, and return values never emit
retain or release operations and keep the Phase 4/Phase 5 zero-refcount behavior
unchanged.

## Decision

1. **Explicit local ownership modifiers.** `shared` and `weak` are ownership modifiers on
   local variable declarations (`shared [final] ClassName name = ...;`,
   `weak [final] ClassName name = ...;`; `var` type inference is accepted only when the
   initializer gives a non-nullable class type). They require a non-nullable class type,
   must have an initializer, and cannot be combined with `stack`, `heap`, or `inline`
   storage modifiers or with primitives, arrays, interfaces, nullable types, or `null`.
   Violations report `TGL-E2032`.
2. **Initializers and assignment.**
   - A `shared` binding is initialized by `new Class(...)` (allocating with strong count
     one) or by another `shared` binding (retaining one additional strong reference).
     `shared` assignment supports only simple `=` from `new Class(...)` or another
     `shared` binding; compound assignment is rejected (`TGL-E2033`), and other
     initializers/assignments are rejected (`TGL-E2032`).
   - A `weak` binding is initialized only from a `shared` binding of a compatible class
     type; it does not increment the strong count. Assignment to a `weak` binding is
     rejected (`TGL-E2033`), and other initializers are rejected (`TGL-E2032`).
   - A class that declares `drop()` anywhere on its inheritance chain cannot be allocated
     as `shared` in this slice (`TGL-E2032`), because shared release does not run
     user-defined destructors yet.
3. **Restricted use inside the safe subset.** A `shared` binding supports only field
   reads and writes through the binding as receiver, initialization of another `shared`
   binding, assignment from `new` or another `shared` binding, and initialization of a
   `weak` binding. Copying it into an ordinary binding, calling methods on it, borrowing
   it, moving it, returning it, passing it as an argument, or storing it in a field or
   static global is rejected (`TGL-E2033`). A `weak` binding supports only
   `upgrade()`, which returns a nullable temporary strong reference; the temporary may
   only be compared with `null` in its enclosing expression. Wider uses of an upgrade
   result (initializer, return value, call argument, assignment value, field access) are
   rejected (`TGL-E2033`). These restrictions keep the slice conservative until shared
   types, parameters, fields, and destructor-on-zero semantics are designed.
4. **HIR and MIR.** `tegal-ast`/`tegal-hir` record `OwnershipKind::{Shared, Weak}` on
   local bindings. MIR adds:
   - `NewSharedObject { dest, type_id, size }` — runtime reference-counted allocation
     with strong count one;
   - `RetainShared { dest, source }` — increment the strong count and copy the payload
     pointer;
   - `WeakDowngrade { dest, source }` — create a weak handle and increment the weak
     count;
   - `WeakUpgrade { dest, weak }` — return a retained strong reference when the strong
     count is still positive, otherwise null;
   - `ReleaseObject { object, kind: Shared | Weak }` — release a strong or weak
     reference at scope exit or on shared assignment.
   A shared initializer or assignment from another `shared` binding emits
   `RetainShared`; assigning `new` emits `NewSharedObject`. Shared assignment evaluates
   the right-hand side (allocation or retain) first, releases the old reference, then
   copies the new value. Self-assignment therefore retains before releasing. Weak
   initialization emits `WeakDowngrade`; `weak.upgrade()` emits `WeakUpgrade` and queues
   the retained temporary for release after the enclosing statement or condition.
5. **Deterministic scope release.** Every `shared` and `weak` local is queued in its
   declaring lexical scope and released in reverse declaration order at the same
   scope-exit points as ADR 0017/ADR 0020: normal block, branch, loop-body, and function
   ends; before `return` (innermost scope first); and before `break`/`continue` for
   scopes entered inside the loop body. A shared object is freed when its strong count
   reaches zero and no weak handle remains; otherwise the block stays allocated until
   the last weak handle is released. `weak.upgrade()` returns null once the strong count
   is zero; it never resurrects an object.
6. **Runtime boundary.** `runtime/tegal_runtime.c` provides
   `tegal_shared_new(size, type_id)`, `tegal_shared_retain(reference)`,
   `tegal_shared_release(reference)`, `tegal_weak_new(reference)`,
   `tegal_weak_release(reference)`, and `tegal_weak_upgrade(reference)`. A shared
   allocation is one zero-initialized block with layout
   `[int64 strong][int64 weak][payload]`, where the payload starts with the ordinary
   8-byte type-id header so object layout and generated field access are unchanged.
   Counts are plain non-atomic integers because this subset has no thread or concurrency
   support; sharing a `shared` binding across threads is not allowed. No `Rc`, `Arc`,
   `Weak`, or atomic counter is added to the Rust compiler crates, and no Rust type
   implements reference counting for Tegal objects.
7. **AGENTS rule 6 exception.** Reference counting is permitted only as an explicit,
   opt-in exception required by this ADR: it is emitted solely for source-level
   `shared`/`weak` bindings and their `upgrade()` temporaries. It never appears on
   ordinary object allocation, copying, parameter passing, returns, field access, or
   method dispatch, so those hot paths remain free of implicit retain/release loops.
   The Rust compiler crates remain `#![forbid(unsafe_code)]`; the C runtime counters are
   the isolated unsafe boundary. A thread-safe/atomic variant would need a separate ADR
   and type-system distinction.
8. **Escape and no-heap interaction.** `NewSharedObject` is always a dynamic heap
   allocation: escape analysis never places it in a frame stack slot or inline slot, and
   `@NoHeap` rejects it because `new` is an allocation. The existing constructor escape
   summaries reject a `shared` allocation whose constructor may leak `this` (for
   example storing `this` into a field or passing it to an escaping parameter),
   reporting `TGL-E2032`; otherwise a leaked reference could outlive the automatic
   release and dangle.
9. **Limitations (explicitly not implemented).**
   - No shared/weak fields, parameters, return types, arrays, generics, or interface
     types; only local class bindings.
   - No destructor invocation when a shared object's strong count reaches zero; classes
     with `drop()` are rejected for `shared` allocation (`TGL-E2032`).
   - Strong cycles leak; there is no cycle collector. Weak handles keep the control block
     and payload memory alive until released, but upgraded references see null after the
     last strong release.
   - Non-atomic counts only; no thread-safe shared ownership, data-race checking, or
     concurrency support.
   - `upgrade()` results are temporaries usable only in null comparisons; binding,
     returning, passing, or storing an upgraded reference is rejected.
   - No runtime double-release or use-after-release detection beyond simple runtime
     count checks that terminate with a runtime error.

## Consequences

- `shared` and `weak` declarations parse, format, type-check, lower to explicit MIR
  operations, and run natively through the C runtime. Retain/release operations appear
  in MIR dumps and are covered by parser, formatter, type-checker, MIR, and native CLI
  tests.
- Ordinary objects remain completely unaffected: no reference counts, no implicit
  retains/releases, no GC, and no change to existing deterministic storage/destructor
  paths.
- Invalid declarations, initializers, and assignments report `TGL-E2032`; unsupported
  shared/weak uses and ephemeral upgrade results report `TGL-E2033`; a leaking shared
  constructor reports `TGL-E2032` from escape analysis.
- The roadmap item stays partial: shared ownership across struct-like boundaries,
  destructors at zero strong count, thread-safe ARC, and cycle handling beyond weak
  references remain Phase 5/7 work, and no full memory-safety claim is made.
