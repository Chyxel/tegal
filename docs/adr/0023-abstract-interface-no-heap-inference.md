# 0023 — Abstract/interface no-heap inference

- **Status:** Accepted (Phase 5 partial slice; separate-compilation summaries,
  runtime/library verification, allocator-aware effects, and the remaining Phase 5
  memory-safety work remain unimplemented)
- **Date:** Phase 5
- **Related:** [0012](0012-initial-memory-safety-analysis.md),
  [0019](0019-whole-program-no-heap-inference.md), [`../LANGUAGE_SPEC.md`](../LANGUAGE_SPEC.md),
  [`../MEMORY_MODEL.md`](../MEMORY_MODEL.md), [`../ROADMAP.md`](../ROADMAP.md)
- **Roadmap milestone:** Phase 5 — Memory safety (item "No-heap transitive call-graph
  verification", partial)

## Context

ADR 0019 added whole-program `@NoHeap` inference for unannotated concrete methods and
functions, but left bodyless abstract and interface declarations unproven unless they
carried an explicit `@NoHeap` contract. That rejected a `@NoHeap` caller of an allocation-free
abstract/interface method even when every concrete implementation in the compilation unit
was allocation-free, and it did not describe how effective concrete implementations,
including inherited methods, should be resolved. This ADR extends the ADR 0019 proof to
those declarations without changing explicit contracts or source-level HIR annotations.

## Decision

1. The safety analysis in `tegal-typeck::safety` extends the unit-wide `proven_no_heap` set
   to include an unannotated bodyless abstract or interface method declaration only when:
   - at least one concrete class (`TypeDeclKind::Class`, `!is_abstract`) in the current
     compilation unit is assignable to the declaration's owning type through the transitive
     `extends`/`implements` graph; and
   - every effective concrete implementation resolved for that method name in every such
     concrete class is proven no-heap (explicitly `@NoHeap` or inferred by ADR 0019/0023).
2. Effective implementation resolution walks every concrete class assignable to the
   declaration's owning type and resolves the effective method for the declaration's name
   through that class's superclass chain, skipping inherited private methods and requiring a
   concrete, non-static method. An inherited concrete method satisfies an interface (for
   example, `class Base { public int value() { ... } }` implemented by
   `class A extends Base implements I {}`), while abstract intermediate declarations and
   concrete methods on abstract classes that are not effective for any concrete class do not
   count independently. Implementation IDs are deduplicated and sorted for deterministic
   analysis.
3. A declaration with no concrete implementation in the compilation unit remains unproven
   (unknown is not no-heap and inference is not vacuous), so a `@NoHeap` caller still
   receives `TGL-E2027` unless the declaration carries an explicit `@NoHeap` contract.
4. Bodyless `is_abstract` methods are candidates when they are non-static,
   non-constructor, non-`@Unsafe`, non-`@Extern`, not explicitly `@NoHeap`, and have a
   non-empty effective concrete implementation set. Each such candidate is seeded with a
   synthetic summary requiring all its effective concrete implementation IDs, and the
   existing greatest-fixed-point loop removes candidates with a direct violation or any
   unproven dependency. A mutually recursive abstract/interface dispatch cycle with no
   allocation therefore remains proven. Abstract/interface call dependencies and call-site
   checks use these effective concrete implementations rather than relying only on the
   generic same-name dispatch closure, which can miss an inherited implementation.
5. This change is proof-only. `HirFunction::is_no_heap` continues to record explicit
   `@NoHeap` annotations only; inference does not promote a declaration to an override or
   interface-conformance contract. Explicit `@NoHeap` contracts, preservation by
   overrides/implementations/interface refinements, and `TGL-E2027` diagnostics are
   unchanged. No HIR annotation mutation, MIR, Cranelift backend, linker, runtime, or
   standard-library change is made.
6. The proof remains whole-program and closed-world within one compiler invocation, matching
   ADR 0019. Separate compilation and interprocedural summaries across independently compiled
   units remain out of scope and unimplemented.
7. This ADR explicitly amends ADR 0019 decisions 2, 4, and 7: bodyless abstract/interface
   declarations may be inferred under the non-empty effective-implementation rule above;
   abstract/interface call dependencies resolve through those effective implementations; and
   abstract/interface inference is no longer listed as future Phase 5 work, while
   separate-compilation summaries, runtime/library verification, allocator-aware effects,
   constructors, and the other Phase 5 limitations remain unimplemented.

## Consequences

- A `@NoHeap` method may call an unannotated allocation-free abstract or interface method
  when the unit contains at least one concrete implementation and every effective concrete
  implementation is proven no-heap, including inherited superclass implementations and pure
  recursive dispatch cycles.
- A declaration with an allocating effective implementation, a mixture of allocation-free
  and allocating implementations, or no concrete implementation remains rejected from
  `@NoHeap` callers unless it carries an explicit `@NoHeap` contract.
- HIR `is_no_heap`, generated MIR, and native code are unchanged, so existing build and
  override-contract behavior does not change; only diagnostics and acceptance of no-heap
  proof paths change.
- Separate-compilation summaries, runtime/library verification, allocator-aware effects, and
  the remaining Phase 5 memory-safety work remain unimplemented; the roadmap item stays
  partial and no full memory-safety claim is made.
