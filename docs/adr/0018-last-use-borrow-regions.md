# 0018 — Last-use borrow regions

- **Status:** Accepted (Phase 5 partial slice of "Lifetime/region inference";
  interprocedural and field-sensitive regions, explicit region annotations, field
  splitting, and reborrowing remain unimplemented)
- **Date:** Phase 5
- **Related:** [0012](0012-initial-memory-safety-analysis.md),
  [0013](0013-escape-analysis-and-stack-placement.md),
  [`../LANGUAGE_SPEC.md`](../LANGUAGE_SPEC.md), [`../MEMORY_MODEL.md`](../MEMORY_MODEL.md),
  [`../ROADMAP.md`](../ROADMAP.md)
- **Roadmap milestone:** Phase 5 — Memory safety (item "Lifetime/region inference",
  partial)

## Context

ADR 0012 introduced shared and exclusive `borrow` bindings of local class and interface
values. Their borrow regions were purely lexical: a borrow stayed active until the end of
its enclosing block, so the owner could not be moved, assigned, or mutated after the last
use of the borrow unless the program opened a nested block. The language specification
says the compiler infers regions/lifetimes internally, and ordinary users do not write
lifetime parameters. No region inference existed beyond those lexical scopes.

## Decision

1. The safety analysis in `tegal-typeck::safety` computes, for every block, the borrow
   bindings used by each statement of that block, including uses nested inside inner
   blocks, `if`/`else` branches, `while` bodies, and expressions evaluated as part of
   the statement. A use is any occurrence of the borrow binding as an expression
   (field receiver, method receiver, or argument).
2. Each borrow binding gets an inferred region that begins at its declaration statement
   and ends after the last statement of its declaring block that uses the binding. If the
   binding is unused after its declaration, the region ends at the declaration statement.
   Region inference works at statement granularity: a borrow is active for the whole
   statement that contains its last use, so an owner access in the same statement still
   conflicts.
3. A `while` statement whose condition or body uses a borrow counts as a use at the loop
   statement, so the borrow stays active across the entire loop and ends after the loop
   when no later statement uses it. This conservatively models the loop back edge: the
   owner still cannot be moved or mutated inside the loop after the last syntactic use
   of the borrow.
4. An `if` statement that uses a borrow in either branch counts as a use at the `if`
   statement; the borrow is active across both branches and ends afterwards if no later
   statement uses it.
5. Conflict and validity rules are unchanged (`TGL-E2025`, `TGL-E2026`); only the
   question of when a borrow is active changes. Definite assignment (`TGL-E2022`),
   explicit moves (`TGL-E2023`, `TGL-E2024`), `@NoHeap` (`TGL-E2027`), and
   `@Unsafe`/`unsafe` (`TGL-E2028`) are unaffected.
6. Borrow bindings remain visible only inside their declaring block. Region inference
   does not extend the binding's name scope; it only shortens when the borrow is
   considered active. Borrow bindings are still lowered as ordinary reference aliases:
   no MIR or code-generation change is made.
7. This supersedes the "borrow lifetimes are lexical scopes" wording of ADR 0012. It is
   a partial implementation of lifetime/region inference: regions are computed within one
   function and one declaring block, without interprocedural summaries, field-sensitive
   regions, explicit region annotations, or runtime borrow tracking.

## Consequences

- An owner can be moved, assigned, or mutated after the last use of its borrow in the
  same block, and an unused borrow no longer blocks the owner.
- The borrow check remains sound with respect to the documented rules; statement-level
  granularity and the loop/if conservatism are deliberate simplifications.
- Negative borrow tests keep the borrow live past the conflicting operation so they
  continue to exercise `TGL-E2025`; positive tests cover owner reuse after the last use,
  unused borrows, branches, returns, and loops.
- Interprocedural/field-sensitive regions, field splitting, reborrowing, explicit region
  annotations, and runtime borrow tracking remain future Phase 5 work; the roadmap items
  stay partial and no full memory-safety claim is made.
