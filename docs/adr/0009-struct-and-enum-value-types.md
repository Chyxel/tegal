# 0009 — Struct and enum value-type grammar slice (Phase 2)

**Status:** Accepted  
**Roadmap milestone:** Phase 2 — Typed language core (grammar, type-checking, and enum lowering slice)

## Context

Phase 2 listed "Basic enums/struct-like value types (not in the parser grammar yet)"
as the last unchecked item. `struct` and `enum` were not keywords, declarations with
them could not be parsed, and the type checker knew only `class` and `interface`
declarations (`TypeDeclKind::{Class, Interface}`).

Object layout, runtime field storage, constructor execution, and value-type
layout/ABI are not implemented (Phase 4 and the proposed layout work in
`docs/LANGUAGE_SPEC.md` §15.1). MIR lowering and the Cranelift backend still reject
class and struct types (`TGL-E3001`, `TGL-E3002`).

This ADR covers only the front-end and enum-representation slice: grammar,
AST/HIR nodes, type-checking rules, formatter support, and lowering enum
constants/values to integers.

## Decision

### Grammar

- `struct` and `enum` are keywords (`tegal-lexer`).
- `struct Name { field* }` declares a value type. Modifiers, annotations, type
  parameters, `extends`, and `implements` positions are parsed the same way as
  for `class`/`interface`, but only field declarations are allowed in the body;
  any other member (constructor, method) reports `TGL-E1000`
  (`struct members must be field declarations`) and is not recorded in the AST.
- `enum Name { CONST (, CONST)* [,|;] }` declares an enum. Constants are bare
  identifiers in declaration order. A trailing comma or trailing semicolon is
  accepted; an empty body (`enum Empty {}`) is valid. Duplicate constants
  report `TGL-E1000` (`duplicate enum constant 'NAME'`) and the first
  occurrence is kept. The enum body cannot contain fields or methods.
- Both declarations are recognized by `is_type_decl_starter`, so top-level
  recovery and `public`/`abstract` modifier parsing behave like other type
  declarations.

### AST and HIR

- `TypeDeclKind` gains `Struct` and `Enum`.
- `TypeDecl` gains `variants: Vec<EnumVariant>`; `EnumVariant` carries the
  constant name and span. `variants` is empty for non-enum declarations.
- `HirType` gains `variants: Vec<HirEnumVariant>`; `HirType::kind` records the
  declaration kind.
- `HirExprKind::EnumConstant { type_def, variant }` represents `Color.RED`.
- `tegal-ast::dump` prints `variant NAME` lines; `tegal-hir::dump` prints
  `variant NAME` lines and `enum-const(Color #0, RED)` for enum constant
  expressions.

### Type checking

- Structs register their fields like classes; type names, imports, and
  visibility follow ADR 0006 and ADR 0008.
- `static` fields in a `struct` and `abstract struct` / `abstract enum`
  declarations report `TGL-E2004`.
- Constructing a struct or enum with `new` reports `TGL-E2009` (value
  construction is not part of the grammar/type-check slice yet).
- Enum constants are implicitly declared as members of the enum type: `Color.RED`
  resolves through the enum type name. An unknown constant reports `TGL-E2007`
  (`enum 'Color' has no constant 'PURPLE'`).
- Accessing an enum constant through a value (`color.RED`) reports `TGL-E2009`
  (`enum constant 'RED' must be accessed through enum type name 'Color'`).
- Enums are nominal types: assignment between an enum and `int` (in either
  direction) reports `TGL-E2006`, and `==`/`!=` are allowed between values of
  the same enum declaration only.
- `println`/`print` do not accept enum values yet (`TGL-E2006`: cannot pass a
  value of type 'Color' to `System.out.println`).

### MIR lowering and runtime representation

- An enum type maps to `MirType::Int`; enum parameters, returns, locals, and
  fields (once structs are lowered) use the integer representation.
- Enum constants lower to `MirConst::Integer(ordinal)` where `ordinal` is the
  zero-based declaration order. `==`/`!=` lower to integer equality.
- Struct types are not mapped by `map_type` and keep reporting `TGL-E3001`
  when used in code generation; no struct layout, field access at runtime, or
  struct construction exists.
- Because enums are integers at runtime, no backend, linker, or runtime change
  is needed.

### Formatter

- `tegal-fmt` prints struct declarations like classes (fields with modifiers
  and annotations in source order) and prints enum declarations with one
  constant per line, comma-separated, without a trailing comma.

## Limitations and out of scope

- Struct value construction, field-wise literals, struct methods, layout, and
  ABI are not implemented. `Point p = new Point();` and struct-typed
  parameters/locals still fail in MIR with `TGL-E3001`/`TGL-E2009`.
- Enum payloads (data-carrying variants), explicit discriminant values,
  `switch` statements or pattern matching, `values()`/`ordinal()`-style
  helpers, and enum printing are not implemented.
- Enum representation as `i64` is an implementation detail of this slice and
  may change when generic layout rules and `packed`/C-compatible layout
  (ADR 0007) are designed.
- Structs and enums have no inheritance or interface implementation
  (`extends`/`implements` are parsed but not checked for these declarations).
- Generic structs/enums are parsed (type parameters are allowed by the shared
  declaration parser) but type checking does not instantiate them beyond the
  existing `TGL-E2002` rejection path.
- The generated formatter does not preserve comments inside enum constant
  lists.
- Proposed ecosystem primitives (`docs/LANGUAGE_SPEC.md` §15, ADR 0007) are
  not advanced by this ADR.

## Consequences

- Phase 2's "Basic enums/struct-like value types" roadmap item is satisfied
  for the grammar, type-checking, and enum-value slice.
- Positive tests: parser tests and the `struct_enum` golden in
  `crates/tegal-parser/tests/golden/valid`; formatter fixture in
  `crates/tegal-fmt/tests/format.rs`; typeck tests for struct field resolution,
  enum constants, cross-module enums, and HIR visibility; MIR tests in
  `crates/tegal-mir/tests/mir.rs` for ordinals, `MirType::Int` mapping, and
  integer equality; end-to-end `tegalc build` test in
  `crates/tegalc/tests/cli.rs` that runs a native executable printing enum
  comparison results.
- Negative tests: struct methods (parser `TGL-E1000`), duplicate constants
  (`TGL-E1000`), `static` struct fields and `abstract` struct/enum
  (`TGL-E2004`), unknown constant (`TGL-E2007`), instance constant access and
  `new` on struct/enum (`TGL-E2009`).
- Future Phase 4 OOP work that introduces object layout can reuse the enum
  ordinal representation or replace it with an explicit discriminant once
  layout is specified; this ADR should be amended then.
