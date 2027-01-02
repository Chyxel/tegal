# ADR 0037: Definition identity model

- **Status:** Proposed
- **Roadmap milestone:** Phase 6 — Incremental and parallel compiler (item "Definition
  identity model")

## Context

HIR IDs (`TypeDefId`, `FieldId`, `FunctionId`) are positions in one compilation, so
adding or reordering a declaration renumbers unrelated definitions. A persistent cache
needs names that stay the same across compilations.

## Decision

`tegal_hir::identity::DefPath` identifies a definition by package, type name, and
optional member (field, method, or constructor). `DefinitionTable` maps each path to
the current HIR ID in deterministic order and rejects duplicate paths.

- The source file and declaration order are not part of identity.
- Signatures are not part of identity, because overloading is not supported.
- A rename, or a move to another package, creates a new definition.
- Locals, parameters, and enum variants belong to their enclosing definition.

## Limitations

Nothing consumes `DefPath` yet. Content hashing, dependency tracking, and caching are
separate Phase 6 items. Method overloading or nested types would require extending the
path.
