# 0019 — Whole-program no-heap inference

- **Status:** Accepted (Phase 5 partial slice; abstract/interface inference amended by
  [ADR 0023](0023-abstract-interface-no-heap-inference.md); constructors, runtime/library
  verification, allocator-aware effects, and separate-compilation summaries remain
  unimplemented)
- **Date:** Phase 5
- **Related:** [0012](0012-initial-memory-safety-analysis.md),
  [0017](0017-scope-exact-heap-destruction.md),
  [0023](0023-abstract-interface-no-heap-inference.md),
  [`../LANGUAGE_SPEC.md`](../LANGUAGE_SPEC.md),
  [`../MEMORY_MODEL.md`](../MEMORY_MODEL.md), [`../ROADMAP.md`](../ROADMAP.md)
- **Roadmap milestone:** Phase 5 — Memory safety (item "No-heap transitive call-graph
  verification", partial)

## Context

ADR 0012 implemented `@NoHeap` verification by accepting calls only to functions that
explicitly carried `@NoHeap`. That rejected any call from a verified no-heap method to an
ordinary allocation-free helper unless the helper was annotated too, and left the
whole-program inference part of the no-heap roadmap item unimplemented. The language
specification requires the compiler to reject a call path that may allocate unless a valid
proof or an explicitly specified exception exists; lack of an annotation is not itself a
proof that allocation occurs.

## Decision

1. The safety analysis in `tegal-typeck::safety` computes a unit-wide
   `proven_no_heap` set after type checking and HIR lowering. Explicit `@NoHeap`
   declarations remain trusted contracts: concrete method bodies are still verified
   individually, and override/implementation/interface-refinement preservation rules are
   unchanged.
2. Every unannotated concrete method or function with a body is a candidate when it is
   not a constructor and not marked `@Unsafe`. Constructors are excluded because object
   creation and `super(...)` are already direct allocation violations at the caller.
   Bodyless abstract and interface declarations may be inferred under the non-empty
   effective concrete implementation rule added by
   [ADR 0023](0023-abstract-interface-no-heap-inference.md) (amended).
3. A candidate is rejected as not proven if its body contains:
   - `new` or `super(...)`;
   - a builtin call (`print`/`println`);
   - an `unsafe { ... }` block; or
   - a call whose target function (or required dynamic-dispatch target) is not proven.
4. Calls are resolved as follows:
   - A call without a receiver requires the target function itself to be proven.
   - An instance call requires the target function and every potentially overriding
     implementation to be proven. The dispatch closure includes non-static, non-private
     instance methods with the same name declared in the target's owning type or in any
     declared subtype (including classes implementing an interface). Private methods do
     not dispatch. This closure is deliberately conservative and does not use
     whole-program points-to or final-method analysis.
   - Abstract/interface declarations without a body are inferred as amended by
     [ADR 0023](0023-abstract-interface-no-heap-inference.md): an unannotated declaration
     is proven only when at least one concrete class in the unit resolves an effective
     concrete implementation and every effective concrete implementation is proven. With no
     concrete implementation it remains unproven and requires an explicit `@NoHeap`
     contract. Abstract/interface call dependencies use those effective implementations
     rather than relying only on the generic same-name dispatch closure. Explicit
     `@NoHeap` contracts and their preservation rules remain unchanged.
5. Inference is the greatest fixed point over the call graph: all candidates start
   provisionally proven and candidates with a direct violation or a call to an unproven
   function are removed repeatedly until stable. A recursive or mutually recursive cycle
   that contains no allocation or other direct violation therefore remains proven.
6. The result is used only for the `@NoHeap` diagnostic check (`TGL-E2027`). HIR
   `is_no_heap` continues to record explicit annotations only; inference does not turn an
   unannotated declaration into a `@NoHeap` contract for overrides or interface
   conformance. An unannotated method may still be overridden by an allocating method
   (outside a `@NoHeap` contract), and a `@NoHeap` caller of the base declaration is
   rejected because the allocating override is in the dispatch closure.
7. No MIR, code-generation, runtime, or standard-library change is made. The proof covers
   all source functions in one compiler invocation, including abstract/interface
   declarations under [ADR 0023](0023-abstract-interface-no-heap-inference.md); the minimal
   C runtime and standard library remain unverified, and separate
   compilation/interprocedural summaries across independently compiled units are not
   implemented.

## Consequences

- A `@NoHeap` method may call an unannotated helper that is shown allocation-free,
  including through a pure recursive cycle, without weakening the contract.
- Calls through unannotated abstract/interface declarations are accepted only when the
  inference conditions in [ADR 0023](0023-abstract-interface-no-heap-inference.md) hold;
  calls with an allocating or missing concrete implementation, or with an allocating
  override in the dispatch closure, remain rejected. Direct allocation, builtins, and
  `unsafe` blocks remain rejected.
- HIR `is_no_heap`, generated MIR, and native code are unchanged, so no existing build
  behavior changes; only diagnostics and acceptance of no-heap proof paths change.
- Separate-compilation summaries, runtime/library verification, and allocator-aware
  effects remain future Phase 5 work; the roadmap item stays partial and no full
  memory-safety claim is made.
