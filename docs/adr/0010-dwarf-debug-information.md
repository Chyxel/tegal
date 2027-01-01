# 0010 — DWARF debug information and source mapping (Phase 3)

**Status:** Accepted  
**Roadmap milestone:** Phase 3 — First native executable ("Debug symbols and source mapping")

## Context

The Phase 3 code-generation subset emitted objects with function symbols and string
data only. The roadmap item "Debug symbols and source mapping" was open, and
`docs/DECISIONS.md` listed the debug-information format as an open decision. The
backend already preserved a `SourceSpan` on every MIR instruction, block terminator,
and function declaration, and Cranelift can record source locations on machine
instructions, but neither was connected to an object-file debug format.

## Decision

### Scope

- The backend writes **DWARF 4** debug sections into the relocatable object file.
- The subset contains one compilation unit with:
  - a source-line program (`.debug_line`) mapping machine-code offsets to file,
    line, and column;
  - one `DW_TAG_subprogram` DIE per lowered MIR function with `DW_AT_name`,
    `DW_AT_linkage_name`, optional `DW_AT_external`, `DW_AT_low_pc`,
    `DW_AT_high_pc` (DWARF 4 length form), and, when the declaration span resolves,
    `DW_AT_decl_file`, `DW_AT_decl_line`, and `DW_AT_decl_column`;
  - compilation-unit attributes: `DW_AT_producer`, `DW_AT_language` (`DW_LANG_C`),
    `DW_AT_name`, and `DW_AT_comp_dir`.
- Attributes are written inline as `DW_FORM_string` where possible, so no
  `.debug_str` section is required. `.debug_abbrev`, `.debug_info`, and `.debug_line`
  are the only sections emitted; a section is omitted when it would be empty.

### Source mapping

- MIR spans are resolved through the `tegal-source::SourceMap` into one-based
  file, line, and column values. Spans whose file is unknown or whose offset is
  outside the file produce no location instead of a bogus row.
- The function emitter records the current MIR instruction or terminator span as
  a Cranelift `SourceLoc`. Each distinct resolved location is stored in a
  per-function side table indexed by the `SourceLoc` value, and the backend reads
  `CompiledCode::buffer.get_srclocs_sorted()` after compilation to build line
  rows. Rows are sorted by code offset and duplicate offsets are collapsed.
- Line sequences are anchored to the function symbol with a relocation, so the
  linker supplies the final address. Relocations in `.debug_info` and
  `.debug_line` use the object writer's generic `Absolute` kind, which maps to
  each target format's absolute address relocation.
- Local-variable and parameter locations, type DIEs, inlining, discriminators,
  and unwind information are not emitted.

### API and CLI

- `tegal_backend_cranelift::emit_object(&MirUnit)` keeps its existing behavior and
  writes **no** debug sections; its output bytes are unchanged.
- `tegal_backend_cranelift::emit_object_with_debug(&MirUnit, &SourceMap)` emits the
  same object plus the DWARF sections above.
- `tegalc build` keeps debug emission opt-in with `-g` / `--debug`. The flag is
  documented in `tegalc build --help` and is forwarded to the linker as
  `LinkOptions { debug: true }` so DWARF sections survive linking.
- `tegal_linker::link_executable` keeps its existing behavior;
  `link_executable_with_options` accepts `LinkOptions` (`debug`).
- Debug output is deterministic for the same MIR unit and source map.

## Limitations and out of scope

- No local-variable, parameter, or type DIEs; no variable locations or ranges;
  no inline scopes, discriminators, or unwind tables (`.eh_frame`/`.debug_frame`).
- No CodeView/PDB output and no PDB integration. On Windows, `lld-link` in its
  default MSVC mode drops DWARF sections unless the link step opts in; the
  linker driver therefore passes `-Wl,/debug:dwarf` for MSVC-targeting drivers
  when `-g`/`--debug` is set, which preserves `.debug_abbrev`, `.debug_info`,
  and `.debug_line` in the PE without requiring a PDB. The PE stores the long
  section names through the COFF string table; LLVM tools read them back, and
  Windows debuggers that only understand CodeView/PDB will not show them.
  Debug sections are always present in the object passed to the linker.
- Debug sections are little-endian and target the host (Cranelift native) build;
  big-endian targets and cross-target debug emission are not implemented.
- `DW_AT_language` uses `DW_LANG_C` because no Tegal language code is registered
  with the DWARF committee yet.
- Struct and enum type debug information is not emitted; structs remain outside
  code generation (ADR 0009).
- Source paths are split into directory and file name; path remapping
  (`-fdebug-prefix-map`-style options) is not implemented.

## Consequences

- Phase 3's "Debug symbols and source mapping" roadmap item is satisfied for
  this DWARF subset; variable/type debug information and PDB remain future work.
- Positive tests: `crates/tegal-backend-cranelift/tests/backend.rs` parses the
  emitted object with `gimli::read`, checks debug sections and relocations,
  resolves line-table rows for executed statements, checks subprogram DIEs and
  declaration lines, and checks deterministic output;
  `crates/tegalc/tests/cli.rs` builds and runs a program with `-g` and `--debug`
  and checks that the linked executable keeps the DWARF section names;
  `crates/tegalc/src/main.rs` tests parse the flags.
- Negative tests: unresolved files and out-of-range spans produce no line rows
  and no declaration location; plain `emit_object` output contains no `.debug*`
  sections.
- `docs/DECISIONS.md` moves the debug format from open decisions to accepted
  decisions in favor of this ADR.
