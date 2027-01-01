# 0004 — Typed language core (Phase 2 subset)

**Status:** Accepted  
**Roadmap milestone:** Phase 2 — typed language core

## Context

Phase 1 froze the initial grammar subset (ADR 0002). Phase 2 adds name resolution,
type checking, and lowering to typed HIR without code generation. The full language
(`docs/LANGUAGE_SPEC.md`) includes generics, inheritance, ownership, and annotations;
those are not yet implemented and must be rejected rather than silently accepted.

## Decision

### Crates and API

- `tegal-hir` holds the typed intermediate representation: `HirUnit`, `HirType`,
  `HirField`, `HirFunction`, `HirParameter`, `HirBlock`, `HirLocal`, `HirStatement`,
  `HirExpr`, `HirExprKind`, `CallTarget`, `BuiltinFunction`, and the typed IDs
  `TypeDefId`, `FieldId`, `FunctionId`, `LocalId`.
- `tegal-hir::dump` renders a deterministic, span-free structural dump used by tests.
- `tegal-typeck::check(&CompilationUnit) -> CheckResult` returns the `HirUnit` and
  semantic diagnostics sorted by `(file, start, end)`.
- `tegalc check <FILE>...` runs lexing, parsing, and type checking; `tegalc hir
  <FILE>...` prints the typed HIR only when the file checks cleanly.

### Types

- `Type` is `{ kind, nullable, array_dimensions }` where `kind` is a primitive,
  a named declaration (`TypeDefId` + display name), an external/unresolved name
  (e.g. `String`), `Null`, or `Error`.
- Primitives: `void`, `boolean`, `byte`, `short`, `int`, `long`, `u8`, `u16`, `u32`,
  `u64`, `float`, `double`, `char`.
- Numeric promotion follows Java-like widening rules; `char` does not implicitly
  convert to numeric types.
- `null` is assignable only to `T?`; nullable member access is rejected until a
  null-safe operator exists in the grammar.
- Array element types must match exactly on assignment.

### Resolution and checking rules

- Single compilation unit per `check` call; no cross-file module resolution yet.
- Three passes: register type declarations, register members (fields, constructors,
  methods), then lower bodies and check expressions/statements.
- Duplicate type/field/method declarations are reported.
- Locals support explicit types and `var` inference from the initializer; `final`
  bindings reject reassignment.
- Methods are resolved on `this`, on declared variables of named types, and on
  external receivers for the builtins `print` and `println` (arity 1 and 0-or-1).
  `new` requires an accessible non-abstract class with a matching constructor.
- `this` is rejected in static contexts; static members cannot be reached through
  instances and instance members cannot be reached from static contexts.
- `return` rules, `break`/`continue` outside loops, and missing returns on
  non-void, non-abstract methods are reported.
- Interfaces and abstract classes are accepted; abstract methods have no body,
  concrete class methods must have a body, and abstract methods cannot be static or
  have bodies.
- The `move` expression is preserved in HIR with the operand's type; ownership
  semantics are not yet checked.
- Out-of-subset constructs are reported as `TGL-E2002`: generic type parameters
  and generic type arguments, `extends`/`implements`, `super`, and annotations.

### Diagnostic codes

| Code       | Meaning                                                  |
| ---------- | -------------------------------------------------------- |
| `TGL-E2001` | Unresolved type                                         |
| `TGL-E2002` | Construct outside the initial typed subset              |
| `TGL-E2003` | Duplicate declaration                                   |
| `TGL-E2004` | Invalid declaration shape                               |
| `TGL-E2005` | Invalid type use (`void` variables, nullable primitives, `void[]`) |
| `TGL-E2006` | Type mismatch                                           |
| `TGL-E2007` | Unresolved name, field, or method                       |
| `TGL-E2008` | Invalid assignment target or mutation of `final`        |
| `TGL-E2009` | Invalid expression or construct use                     |
| `TGL-E2010` | Wrong number of call arguments                          |
| `TGL-E2011` | Control-flow error                                      |
| `TGL-E2012` | Nullability error                                       |
| `TGL-E2013` | Invalid or out-of-range literal                         |
| `TGL-E2015` | Static-context rule violation                           |

(`TGL-E2014` is reserved.)

### Error recovery

Checking continues after errors using an `Error` type that suppresses cascading
diagnostics. The `HirUnit` remains available with partial HIR after errors.

## Out of scope

- Generic declarations, constraints, monomorphization.
- Inheritance, interface implementation checks, virtual dispatch, `super`.
- Cross-module resolution and imports beyond recording their names.
- Ownership, borrowing, initialization analysis, move checking.
- Annotations, `unsafe`, `borrow`/`shared`/`weak`.
- Enum and struct value semantics (front-end grammar added later by ADR 0009), pattern
  matching, casts, `for`, `do`, `switch`.
- Code generation, runtime, and the standard library beyond the `print`/`println`
  builtins.

## Consequences

- `tegal-typeck/tests/typeck.rs` covers valid programs, rejection cases for every
  code above, deterministic diagnostic order, error suppression, and HIR dumps.
- Phase 2's roadmap item for enums/struct-like value types was open when this ADR was
  written because the parser grammar did not define them yet; ADR 0009 adds the
  `struct`/`enum` grammar, type-checking, and enum-ordinal lowering slice. Pattern
  matching, casts, `for`, `do`, and `switch` remain open.
- Later phases can add generics and inheritance by relaxing the `TGL-E2002` checks
  and extending `Type`/`TypeInfo`; the HIR IDs already provide stable references.

## Later updates

- ADR 0006 replaced the single-compilation-unit restriction:
  `tegal-typeck::check_program(&[CompilationUnit])` resolves modules and imports
  across explicitly listed source files and adds `TGL-E2016`, `TGL-E2017`,
  and `TGL-E2018`; `check(unit)` remains a single-file wrapper and `HirUnit`
  records `HirModule` entries and each type's declaring module.
- The implementation also supports the `isize` and `usize` primitive types
  listed in `docs/LANGUAGE_SPEC.md`; all other out-of-scope items above remain
  unimplemented (code generation is limited to the static subset in ADR 0005).
- ADR 0008 adds member-level visibility: `MemberVisibility` is recorded on
  `HirField` and `HirFunction`, access modifiers are validated (`TGL-E2004`), and
  inaccessible member accesses report `TGL-E2019`. The top-level type rules from
  ADR 0006 are unchanged.
- ADR 0009 adds `struct` and `enum` declarations: `TypeDeclKind::{Struct, Enum}`,
  `HirType::variants`, `HirExprKind::EnumConstant`, and integer-ordinal enum lowering in
  MIR. Struct layout, construction, and runtime field access remain unimplemented.
- Proposed ecosystem primitives (`docs/LANGUAGE_SPEC.md` §15, ADR 0007) do not
  change this typed core and are not implemented.
