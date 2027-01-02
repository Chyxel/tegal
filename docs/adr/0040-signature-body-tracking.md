# ADR 0040: Signature and body tracking

- **Status:** Proposed
- **Roadmap milestone:** Phase 6 — Incremental and parallel compiler (item "Signature vs
  body dependency tracking", partial)

## Decision

`tegal_incremental::signature` adds a signature hash, which is the ADR 0038 token hash
without method and constructor bodies, and a graph of the types each signature names.
Field initializers stay in the signature. The ADR 0039 graph still covers all uses.

## Limitations

A stable signature does not make a caller safe to reuse. Escape analysis and `@NoHeap`
inference read callee bodies across the whole program, so those results depend on bodies
even when no signature changes. A query engine must record that per query. Nothing
consumes these results yet.
