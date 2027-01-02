# ADR 0038: Stable content hashing

- **Status:** Proposed
- **Roadmap milestone:** Phase 6 — Incremental and parallel compiler (item "Stable content
  hashing")

## Decision

The `tegal-incremental` crate hashes each definition (ADR 0037) with SHA-256 over its
source tokens, each length-prefixed, after a schema tag. Comments, whitespace, source
position, and HIR IDs are excluded. A type's hash excludes its fields and functions.

Tokens are used instead of HIR because HIR carries spans and per-compilation IDs. The
choice is conservative: a redundant pair of parentheses changes the hash.

SHA-256 comes from `sha2` (MIT/Apache-2.0), because the standard library hasher is not
guaranteed to be stable across Rust releases.

## Limitations

A hash covers a definition's own text only. Imports, referenced definitions, compiler
version, target, and flags are not included, so it is not a cache key. Those belong to
the dependency graph and persistent cache items. Nothing consumes the hashes yet.
