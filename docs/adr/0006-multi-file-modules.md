# 0006 — Multi-file modules, imports, and visibility (Phase 3 exit gate)

**Status:** Accepted  
**Roadmap milestone:** Phase 3 — first native executable (multi-file builds)

## Context

ADR 0005 built a native executable from a single source file. The Phase 3 exit
gate requires a multi-file Tegal program to build and run natively. Phase 1
already parsed `package` and `import` declarations (ADR 0002), and Phase 2
recorded them in HIR (ADR 0004), but name resolution only saw one compilation
unit and reported qualified names as unimplemented.

## Decision

### Program model

- One command invocation is one program. Every `.tgl` file passed to `tegalc
  check`, `hir`, `mir`, or `build` is one module; the files are lexed, parsed,
  and checked together as one program.
- `tegal-typeck` exposes `check_program(&[CompilationUnit]) -> CheckResult`.
  `check(unit)` is `check_program(slice::from_ref(unit))`, so single-file checks
  run the exact same code path as multi-file checks.
- `tegal-hir` represents a program as `HirUnit { modules, types, functions }`:
  - `HirModule` records its `ModuleId`, the source `FileId`, the optional
    declared package, and import names in source order.
  - `HirType` records the declaring `module` and whether `public` was written on
    the declaration (`is_public`).
  - `HirUnit::module(id)` looks a module up by ID.

### Type identity and lookup

- A type's fully qualified name is `<package>.<Name>`, or `<Name>` when the
  module declares no package. A duplicate fully qualified type name across
  modules reports `TGL-E2003` with a "first declared here" related note.
- Simple type names resolve inside a module in this order:
  1. types declared in the module itself;
  2. explicit imports bound to that simple name;
  3. types declared in the same package in other modules.
- A qualified type name such as `app.Math` resolves against the program's fully
  qualified type table regardless of imports.
- Imports are single-type imports (`import app.Math;`). Wildcard and static
  imports remain outside the grammar (ADR 0002).
- Import diagnostics:
  - `TGL-E2016`: unresolved import, i.e. the named type is not declared by any
    module in the program.
  - `TGL-E2017`: duplicate import of the same type, two imports binding one
    simple name, or an import whose simple name collides with a type declared
    in the same module.
- A failed import is still reported once and does not cascade into
  unresolved-type errors at every use site.

### Visibility

- Top-level types are module-private unless declared `public`. Referencing a
  non-public type from another module — through an import, same-package lookup,
  a qualified name, or as a static call receiver — reports `TGL-E2018`.
- Member-level visibility (`public`, `private`, `protected`, or default on
  fields, methods, and constructors) is enforced by ADR 0008 and reported as
  `TGL-E2019`; `HirType::is_public` remains the type-level flag.

### Diagnostics and CLI behavior

- Diagnostic spans carry the `FileId` of the offending module, and `tegalc`
  renders them against one `SourceMap` containing every source file of the
  command, so related notes point at the right file.
- `check`, `hir`, `mir`, and `build` report whole-program diagnostics in one run
  instead of reporting per file.
- Entry-point validation is unchanged (ADR 0005): the program must contain
  exactly one `main` across all modules; zero or several `main` methods report
  `TGL-E3002`.
- `tegalc build <FILE>... [-o/--output PATH]` accepts one or more source files.
  Without `-o`, the default output is `build/<stem of the first file>[.exe]`.
- `tegalc check`, `hir`, and `mir` accept one or more files and print one
  combined HIR or MIR dump.

## Limitations and out of scope

- No source-path-based import resolution or package-root discovery: the caller
  lists the source files, and an import must name a type declared in one of
  them. Gresik (Phase 6) will provide source-set and dependency resolution.
- No wildcard imports, static imports, or re-exports.
- No inheritance-aware member access: `protected` is treated as module
  visibility until single inheritance exists (ADR 0008).
- MIR function display names use the simple owner type name (`User.run`), so two
  types with the same simple name in different packages produce identical
  display names in MIR dumps and diagnostics. Function symbols stay unique
  (`tegal_fn_<n>`), so code generation and linking are unaffected.
- No incremental compilation: every invocation re-parses and re-checks all
  files.
- Multi-file source ordering is caller-defined; module IDs follow argument
  order and diagnostics sort by file and span, not by module ID.
- Proposed ecosystem primitives (`docs/LANGUAGE_SPEC.md` §15, ADR 0007) are
  outside this ADR and are not implemented.

## Consequences

- The Phase 3 exit gate is met: a multi-file Tegal program (for example
  `Math.tgl` and `Main.tgl`) builds and runs as a native executable with no VM
  or GC.
- Positive tests: `crates/tegal-typeck/tests/typeck.rs` (cross-module imports
  and static calls, same-package and qualified names, duplicate simple names in
  different packages), `crates/tegal-mir/tests/mir.rs` (cross-module call
  lowering), and `crates/tegalc/tests/cli.rs` (multi-file `check`, `hir`, `mir`,
  and `build` running a two-file program that prints `42`).
- Negative tests: unresolved, duplicate, and conflicting imports
  (`TGL-E2016`, `TGL-E2017`), non-public type access across modules
  (`TGL-E2018`), unimported types from another package (`TGL-E2001`), duplicate
  qualified types (`TGL-E2003`), single-file `check` of a file whose import is
  not provided (`TGL-E2016`), and multiple `main` methods across modules
  (`TGL-E3002`).
- The "single source file per build" limitation of ADR 0005 is superseded by
  this ADR; every other part of ADR 0005 remains in force.

## Later updates

- ADR 0008 enforces member-level visibility (`TGL-E2019`) and supersedes the
  "No member-level access control" limitation above; the module and import rules
  in this ADR remain in force.
