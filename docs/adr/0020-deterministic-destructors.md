# 0020 — Deterministic user-defined destructors (`drop()`)

- **Status:** Accepted (Phase 5 partial slice; escaping allocations, field drop order,
  partially initialized objects, panic/unwinding behavior, and double-destruction runtime
  checks remain unimplemented)
- **Date:** Phase 5
- **Related:** [0011](0011-oop-object-model.md),
  [0012](0012-initial-memory-safety-analysis.md),
  [0013](0013-escape-analysis-and-stack-placement.md),
  [0015](0015-explicit-storage-modifiers.md),
  [0016](0016-deterministic-heap-deallocation.md),
  [0017](0017-scope-exact-heap-destruction.md),
  [`../LANGUAGE_SPEC.md`](../LANGUAGE_SPEC.md),
  [`../MEMORY_MODEL.md`](../MEMORY_MODEL.md), [`../ROADMAP.md`](../ROADMAP.md)
- **Roadmap milestone:** Phase 5 — Memory safety (item "Heap allocation and deterministic
  destruction", partial)

## Context

ADR 0017 releases non-escaping explicit `heap` locals at their lexical scope exit through
`tegal_free`, but the language had no user-defined destructor: a class could not run cleanup
code when an owned object's scope ended. The language specification reserves `drop()` as
the proposed user-facing destructor method and requires deterministic destruction exactly
once with well-defined ordering, restrictions, and interaction with partially initialized
objects. This ADR records the first incremental slice: the declaration rules and
scope-exact invocation for objects that cannot escape their declaring function and scope.

## Decision

1. A class may declare at most one destructor, written `void drop()`. A destructor:
   - must be a non-static, non-abstract instance method of a `class`;
   - must declare no parameters and return `void`;
   - must have a body and must not be marked `@Unsafe`;
   - is not allowed in interfaces, structs, or enums.
   Violations are reported as `TGL-E2031`. Constructors and normal methods are unchanged.
2. Destructors are compiler-invoked and cannot be called from source. A direct call,
   qualified or unqualified, through a class, abstract class, or interface receiver is
   rejected with `TGL-E2031`. Destructors do not take part in interface contracts,
   overriding contracts, or `@Override` checks beyond ordinary method declaration rules.
3. HIR records `HirFunction::is_destructor`. The body is type-checked and lowered like any
   other instance method, with an implicit `this` receiver.
4. MIR lowering resolves the destructor chain for the allocation's concrete class at each
   local `new` declaration: every class on the inheritance chain that declares its own
   `drop()` contributes one call, most derived class first. The chain is static (no virtual
   dispatch) because the allocated runtime type is known at the allocation site.
5. Lowering queues `DropObject { object, destructor }` markers in the declaring lexical
   scope's pending drop list for every local `new` whose class (or a base class) declares a
   destructor, regardless of storage class. Markers are emitted at the same scope-exit
   points as ADR 0017: normal end of block, branch, loop body, or function body; before
   `return`, innermost scope first; and before `break`/`continue` for scopes entered
   inside the loop body. Destructor calls run in reverse declaration order, and for an
   explicit `heap` allocation each `DropObject` precedes its `FreeObject` release.
6. Escape analysis keeps a `DropObject` marker only when the allocation satisfies the
   ADR 0017 confinement rules:
   - the allocation does not escape the function (not stored into a field or global, not
     returned, not passed to an escaping parameter position);
   - every local that may alias the allocation reference is declared in the allocation's
     scope or a nested scope.
   Markers for escaping or outer-aliased allocations are removed; those objects are never
   destroyed by the compiler in this slice. This conservative rule guarantees the
   destructor never runs for an object whose reference could still be live after the
   scope exit.
7. The backend lowers `DropObject` to a direct call of the destructor with the allocation
   reference as `this`. No destructor is called on null references, because allocation
   locals produced by `new` are always non-null; parameters and nullable fields remain
   unaffected. Explicit `heap` objects call `tegal_free` after the destructor chain.
   Automatic non-escaping allocations that escape analysis placed in a frame slot, and
   explicit `stack`/`inline` allocations, call the destructor without a release.
8. No field-by-field drop order, no partial-initialization cleanup, no panic or unwinding
   protocol, and no runtime double-destruction flag are added. Destruction is emitted once
   per reachable scope-exit path per allocation, and destructors cannot be called from
   source, so the compiler owns the only invocation path. Objects that escape, automatic
   heap allocations that escape analysis did not confine, and reclamation of escaping heap
   objects remain unhandled Phase 5 work.

## Consequences

- Classes can declare `void drop()`; non-escaping objects with a destructor run their
  destructor chain at lexical scope exit, including early returns, `break`, and
  `continue`, in reverse declaration order, before any `tegal_free` release.
- Derived class destructors run before base class destructors, and a base class without its
  own `drop()` contributes no call. Inherited `drop()` runs once per class that declares
  it, not once per class in the chain.
- Invalid declarations (static, parameterized, non-void, abstract, interface/struct/enum,
  `@Unsafe`) and direct calls are rejected with `TGL-E2031`.
- Escaping allocations and allocations whose reference is copied to an outer-scope local
  never run destructors, preserving the no-escape confinement guarantee; the roadmap item
  stays partial and no full memory-safety claim is made.
- MIR dumps render `drop local#N via fn#M`. Tests cover declaration validation, direct
  call rejection, scope-exit and early-return invocation, inheritance order, escape
  suppression, explicit heap release ordering, and a native program run.
