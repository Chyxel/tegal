# 0042 — Versioned JSON diagnostics report for `tegalc check`

- **Status:** Accepted (Phase 7 partial tooling slice; only `tegalc check --format=json`
  is implemented. Context export, the `diagnostics`, `symbols`, `inspect`,
  `dependencies`, `explain`, and `ai-context` commands, and the proposed ecosystem
  primitives remain planned/unimplemented)
- **Date:** Phase 7
- **Related:** [0001](0001-rust-workspace-foundation.md),
  [0007](0007-proposed-ecosystem-primitives.md),
  [`../AI_TOOLING.md`](../AI_TOOLING.md),
  [`../PRD.md`](../PRD.md),
  [`../ROADMAP.md`](../ROADMAP.md)
- **Roadmap milestone:** Phase 7 — Advanced language and ecosystem (item "AI context
  and diagnostics API", partial)

## Context

`tegal-diagnostics` already carried stable diagnostic codes, severities, messages,
primary spans, related spans, notes, and suggested fixes, and rendered them as human
text. `tegalc check` printed only that human rendering, and ADR 0001 deferred JSON
diagnostics to a later tooling slice. Consumers such as editors and agents need a
stable machine-readable form without scraping human output or importing compiler
internals.

## Decision

1. `tegalc check <FILE>...` accepts `--format=human` (the default) or `--format=json`,
   both as `--format=value` and as `--format value` at any position among the file
   arguments. `--format` may appear at most once; an unknown or missing value exits
   with code 2 and a usage message.
2. In JSON mode, `check` writes one compact JSON object to standard output and nothing
   to standard error when it reaches analysis. The report shape is stable for
   `schemaVersion` 1:

   ```json
   {"schemaVersion":1,"diagnostics":[...]}
   ```

   A clean check still emits the report with an empty `diagnostics` array. Diagnostics
   found during lexing, parsing, or type checking exit with code 1; unreadable input
   files or invalid options exit with code 2 and keep their existing stderr message
   (no JSON is emitted for these usage/I/O errors).
3. Each diagnostic object is rendered by `Diagnostic::render_json` in this field order:
   `code`, `severity`, `message`, optional `file` and `range`, `related`, `notes`, and
   `suggestions`. `severity` is one of `error`, `warning`, `note`, or `help`. When the
   primary span names a known source file, `file` is its path as recorded in the source
   map; when both span endpoints are valid UTF-8 character boundaries, `range` gives
   one-based line and Unicode scalar column positions with an exclusive `end`.
   Diagnostics without a known location omit `file` and `range`; diagnostics whose
   offsets do not fall on valid boundaries keep `file` only.
4. `related` entries carry `message` plus optional `file`/`range`; `notes` is an array
   of strings; `suggestions` entries carry `message` and `edits`, each edit carrying
   optional `file`/`range` and a `replacement` string. Ordering follows the existing
   human rendering and is deterministic for the same diagnostics and source map.
5. String encoding is handled in `tegal-diagnostics` with JSON escaping for quotes,
   backslashes, control characters, and the standard short escapes. No new
   dependency is added.
6. `tegal-diagnostics` exposes `Diagnostic::render_json` and
   `render_json_report` as public, documented APIs; the CLI shares this code rather
   than formatting JSON itself.

## Consequences

- Tools can consume diagnostics reliably, including source locations and suggested
  edits, without parsing human output or changing human output behavior.
- The schema is explicitly versioned (`schemaVersion`); any incompatible change needs a
  new schema version and an updated ADR.
- This is a partial slice of the Phase 7 "AI context and diagnostics API" item: there
  is no context export, no diagnostic explanation command, no symbol/type metadata, and
  no change to the proposed ecosystem primitives.
