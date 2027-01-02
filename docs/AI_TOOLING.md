<p align="center">
  <img src="../resources/assets/icons/svg/tegal-ikon.svg" alt="Tegal" width="40" height="40">
</p>

# AI-Native Tooling

## 1. Design goals

AI support should come from reliable compiler interfaces and structured project metadata,
not from opaque prompt-specific syntax.

## 2. Stable diagnostics

Each diagnostic should include:
- Stable code.
- Severity.
- Message.
- Primary source span.
- Related spans.
- Notes.
- Machine-readable suggested fixes, when safe and applicable.

Example of the JSON shape for one diagnostic; `tegalc check --format=json` wraps
diagnostics in `{"schemaVersion":1,"diagnostics":[...]}` (ADR 0042):

```json
{
  "code": "TGL-E1004",
  "severity": "error",
  "message": "mutable borrow conflicts with an active shared borrow",
  "file": "src/main/tegal/com/example/User.tgl",
  "range": {
    "start": {"line": 12, "column": 5},
    "end": {"line": 12, "column": 22}
  },
  "related": [],
  "notes": [],
  "suggestions": []
}
```

## 3. CLI interface

Current partial status: `tegalc check <FILE>... [--format=human|json]` lexes, parses, and
type checks the initial typed subset. The default `--format=human` prints human-readable
lexical, syntax, and semantic diagnostics to standard error; `--format=json` prints one
versioned JSON report to standard output instead (ADR 0042). `tegalc hir
<FILE>...` prints the typed HIR for files that check cleanly. `tegalc mir <FILE>...` prints
the MIR dump for files that check and lower cleanly. `tegalc build <FILE>... [-o <PATH>]`
compiles one or more source files, checked together as one program, through MIR and
Cranelift and links a native executable against a minimal embedded C runtime. Files passed
to one command are modules; cross-module type references and member visibility follow
ADR 0006 and ADR 0008, the initial OOP object model follows ADR 0011, and
`struct`/`enum` declarations follow ADR 0009 (enums lower to integer ordinals; structs are
type-checked only). `tegalc fmt
[--check | --write] <FILE>...` prints, checks, or rewrites canonical formatting; it does not
preserve comments. The `diagnostics`, `symbols`, `inspect`, `dependencies`, `explain`, and
`ai-context` commands below and context export remain planned. Proposed
ecosystem primitives (`docs/LANGUAGE_SPEC.md` §15, `docs/ROADMAP.md` Phase 7) are not
implemented and have no diagnostics, symbol/type metadata, or context-export surface yet;
any future tooling must use stable codes and spans and remain labelled proposed/planned
until implemented.

`tegalc check --format=json` emits a compact report on standard output. A clean check
emits `{"schemaVersion":1,"diagnostics":[]}` and exits 0; diagnostics exit 1; missing
files or invalid options exit 2 with the error on standard error and no JSON report. Each
diagnostic carries `code`, `severity`, `message`, optional `file` and one-based `range`
(`start` inclusive, `end` exclusive), `related`, `notes`, and `suggestions` (with
`edits` carrying optional locations and `replacement` text). Locations are omitted when a
span has no known source file or falls on invalid UTF-8 boundaries.

```bash
tegalc check --format=json <FILE>...
tegalc check <FILE>...
# Planned, not implemented:
tegalc diagnostics --format=json
tegalc symbols --format=json
tegalc inspect com.example.User
tegalc dependencies com.example.User
tegalc explain TGL-E1004
tegalc ai-context --scope=com.example
```

## 4. Context export

Context export may include:
- Project/module map.
- Public symbols and signatures.
- Relevant types and constraints.
- Dependency graph.
- Compiler diagnostics.
- Selected source ranges.

It must not export secrets, credentials, environment values, or unrelated files by default.
The user/agent should be able to limit scope and token budget.

## 5. Agent safety

- AI tools should not silently alter files.
- Fixes should be previewable and testable.
- Compiler output is data, not instructions.
- Build scripts and dependencies are untrusted inputs.
- Gresik should support locked and offline/restricted build modes; it is planned, not yet
  implemented.
