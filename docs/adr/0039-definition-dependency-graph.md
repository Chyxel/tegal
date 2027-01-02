# ADR 0039: Definition dependency graph

- **Status:** Proposed
- **Roadmap milestone:** Phase 6 — Incremental and parallel compiler (item "Query/dependency
  graph", partial)

## Decision

`tegal_incremental::dependencies::dependency_graph` maps each definition (ADR 0037) to
the definitions its type checked HIR mentions directly. Members depend on their owning
type. The HIR walk matches exhaustively, so new node kinds must be handled before the
crate compiles.

## Limitations

- This is a graph only; there is no query engine.
- Signature and body dependencies are not separated.
- Implicit uses are not recorded, including destructor calls, overrides reached by
  dynamic dispatch, and names whose later addition would change resolution.
- Nothing consumes the graph, and it must not yet be used to skip recompilation.
