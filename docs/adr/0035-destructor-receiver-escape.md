# 0035 — Destructor receiver escape check for deterministic destruction

- **Status:** Accepted (Phase 5 partial slice; fixes a safe-code use-after-free in the
  ADR 0020 destructor subset; destructor-at-ARC-zero receiver checking remains for the
  planned ARC slice, and field drop order, partial initialization cleanup, and
  panic/unwinding behavior remain unimplemented; no full memory-safety claim)
- **Date:** Phase 5
- **Related:** [0020](0020-deterministic-destructors.md),
  [0013](0013-escape-analysis-and-stack-placement.md),
  [0015](0015-explicit-storage-modifiers.md),
  [0016](0016-deterministic-heap-deallocation.md),
  [0017](0017-scope-exact-heap-destruction.md),
  [0021](0021-explicit-shared-weak-ownership.md),
  [`../LANGUAGE_SPEC.md`](../LANGUAGE_SPEC.md),
  [`../MEMORY_MODEL.md`](../MEMORY_MODEL.md),
  [`../COMPILER_ARCHITECTURE.md`](../COMPILER_ARCHITECTURE.md),
  [`../ROADMAP.md`](../ROADMAP.md)
- **Roadmap milestone:** Phase 5 — Memory safety (item "Heap allocation and deterministic
  destruction", partial; user-prioritized use-after-free fix)

## Context

ADR 0020 rule 6 keeps a `DropObject` marker only when the allocation does not escape
the function and every local that may alias the allocation stays inside the declaring
scope. Escape analysis inspects ordinary `StoreField`, `StoreGlobal`, `Call`,
and `Return` instructions, but a `DropObject` marker is not a `Call` instruction and
its destructor's `this` parameter is never checked against the interprocedural
parameter escape summaries.

As a result a safe destructor that publishes its receiver compiles into a
use-after-free:

```tegal
class Keep {
    static Box saved;
}

class Box {
    int value;

    Box(int value) {
        this.value = value;
    }

    void drop() {
        Keep.saved = this;
    }
}

class Main {
    public static void main(String[] args) {
        {
            heap Box box = new Box(7);
        }
        System.out.println(Keep.saved.value);
    }
}
```

The fixed-point summary `E(Box.drop, 0) = true` already exists, but `Main.main`
still emits `DropObject` and `FreeObject` for `box`. The destructor stores a
dangling `this` into `Keep.saved`, then the object is freed; for a `stack`,
`inline`, or automatic frame-placed allocation the frame dies instead. Both are
safe-code memory-safety violations.

## Decision

1. **Receiver escape rule.** Parameter `0` of an instance function is `this`. The
   existing least-fixed-point parameter escape summaries `E(f, i)` in
   `crates/tegal-mir/src/escape.rs` decide whether parameter `i` of function `f`
   may escape (stored into a field or global, returned, or passed to a parameter
   position that escapes). Every `DropObject` marker for an allocation must satisfy
   `E(destructor, 0) = false`; a destructor that may let `this` escape disqualifies
   the allocation from destruction and release.
2. **Whole chain.** Lowering emits one `DropObject` marker per class in the
   allocation's destructor chain, most derived first (ADR 0020). Every marker that
   targets a local aliasing the allocation is checked independently, so any derived or
   base destructor that may let `this` escape removes destruction and release for the
   allocation.
3. **Helper and virtual calls.** The summary fixed point already propagates escapes
   through helper calls (the caller's argument position inherits the callee's
   parameter summary) and through synthetic dispatcher functions, whose summaries are
   computed over every concrete dispatch target in the unit (ADR 0011, ADR 0013). A
   call to an unknown or external callee is conservative: any reference argument
   passed to `MirCallee::External` is now treated as escaping (unknown callee means
   true), and a missing summary or parameter entry also means true.
4. **Effect on the allocation.** An allocation with an escaping destructor is treated
   as escaping for storage selection and destruction:
   - automatic (non-pinned) allocations stay on the heap instead of being placed in
     the function's frame slot;
   - explicit `heap` allocations keep heap storage, and both `DropObject` and
     `FreeObject` markers are removed, so the object leaks (no destructor runs and no
     memory is freed);
   - explicit `stack` and `inline` allocations are rejected with `TGL-E2030` and
     the reason "has a destructor that may let 'this' escape".
   Keeping the object alive and never publishing `this` preserves the conservative
   "reject or leak" rule: a free is emitted only when it is proven safe.
5. **ARC-zero destructors.** Shared allocations of classes with a destructor are still
   rejected by `TGL-E2032` (ADR 0021), and strong-count-zero destructor invocation is
   not implemented yet. When it is added, it must require `E(d, 0) = false` for every
   destructor in the chain before invoking it or releasing the block; the boolean
   summary helper and rule are reusable for that slice.
6. **Scope of the change.** MIR escape analysis only: no syntax, type checker, HIR,
   Cranelift backend, runtime, `@NoHeap`, or `@Unsafe` changes. The crates remain
   `#![forbid(unsafe_code)]`, with no GC and no implicit reference counting.

## How this change could still be unsound

- The rule is only as precise as the function-local alias model in `escape.rs`.
  `parameter_aliases` follows reference copies, casts, and reference field loads;
  any reference-typed raw-pointer operation (`FieldAddress`, `GlobalAddress`,
  address of a reference local, reference `LoadIndirect`/`StoreIndirect`) already
  marks every parameter of that function as escaping, and returning a parameter marks
  that parameter escaping in the callee summary, so a destructor that hands `this` to
  a callee that returns or stores it is caught. A future instruction that copies or
  hides references without going through these forms must extend the alias model or
  default to escaping.
- The check is attached to `DropObject` markers present in the function. If a later
  lowering or runtime path invokes a destructor without a `DropObject` marker (for
  example ARC release at strong count zero), it must apply `E(destructor, 0) = false`
  itself; the current runtime shared release does not invoke user destructors.
- Virtual dispatch summaries are hierarchy-wide booleans: a base destructor that calls
  a virtual method is treated as escaping if any concrete override in the unit lets
  its receiver escape, even when the concrete allocated class's override does not.
  That over-approximates (leaks) rather than under-approximates.
- The analysis does not track runtime reclamation, borrow liveness, field-sensitive
  places, or interprocedural return regions; those remain Phase 5 roadmap items.
  A destructor that publishes `this` still prevents destructive cleanup, so such
  objects leak deliberately.
- Unknown future call forms (function pointers, indirect calls) must fall into the
  "unknown callee means true" branch; the current `MirCallee` has only `Function`
  and `External`, both handled conservatively.

## Tests

- `crates/tegal-mir/tests/mir.rs`:
  - destructor storing `this` into a static field suppresses `DropObject` and
    `FreeObject` and keeps an automatic allocation on the heap;
  - destructor storing `this` into an instance field of another object suppresses
    destruction;
  - destructor calling a helper that stores `this` suppresses destruction;
  - destructor chain where either the derived or the base destructor escapes `this`
    suppresses the whole chain;
  - destructor calling a virtual method that an override implements to store `this`
    suppresses destruction;
  - a destructor that only reads `this` keeps the destructor chain and the
    `FreeObject` release;
  - explicit `stack` and `inline` allocations with an escaping destructor are rejected
    with `TGL-E2030`;
  - unit test of `assign_object_storage` with an `@Extern`/`External` destructor
    and an unresolved function id proves unknown callees count as escaping.
- `crates/tegalc/tests/cli.rs`: build and run a native program where a `heap`
  allocation's destructor publishes `this` into a static field and a second safe
  destructor still runs; the test asserts the unsafe destructor is suppressed
  (`Keep.saved == null`) and the ordinary destructor printed its value, so no
  dangling reference is published and the object is not freed while reachable.

## Consequences

- A safe `drop()` that stores, returns, or republishes `this` no longer leaves a
  dangling reference into a freed heap block or a dead stack frame; the allocation
  leaks instead and its destructor does not run.
- Automatic allocations with escaping destructors are never frame-placed, and explicit
  `stack`/`inline` declarations with escaping destructors are rejected with
  `TGL-E2030`.
- Existing safe destructor programs are unchanged: destructors that keep `this`
  confined still run derived-first at scope exit before any `tegal_free` release.
- The roadmap item stays partial: field drop order, partial initialization cleanup,
  panic/unwinding behavior, escaping-object reclamation, and ARC-zero destructors
  remain open.
