# 0029 — Explicit floating-point casts (`int`-family to/from `float`/`double`)

- **Status:** Accepted (Phase 5 partial slice; extends ADR 0024 with explicit
  floating-point casts; boolean/reference casts, function pointers, variadics, extern
  data, inline assembly, C layout rules, array types, and pointer lifetime tracking
  beyond the ADR 0032/ADR 0033 returned-local-address rejections remain
  unimplemented; no full memory-safety claim)
- **Date:** Phase 5
- **Related:** [0022](0022-raw-pointers-and-c-abi-ffi.md),
  [0024](0024-casts-and-pointer-arithmetic.md),
  [0012](0012-initial-memory-safety-analysis.md),
  [0005](0005-mir-cranelift-codegen-and-linker.md),
  [`../LANGUAGE_SPEC.md`](../LANGUAGE_SPEC.md),
  [`../MEMORY_MODEL.md`](../MEMORY_MODEL.md),
  [`../COMPILER_ARCHITECTURE.md`](../COMPILER_ARCHITECTURE.md),
  [`../DECISIONS.md`](../DECISIONS.md), [`../ROADMAP.md`](../ROADMAP.md)
- **Roadmap milestone:** Phase 5 — Memory safety (item "Raw-pointer operations and C ABI
  FFI rules", partial)

## Context

ADR 0024 added explicit `as` casts for integer-to-integer conversions and for
C ABI-compatible raw-pointer casts, but rejected floating-point casts with
`TGL-E2034`. `float` and `double` values, literals, arithmetic, comparisons, printing,
`@Extern` signatures, and implicit widening conversions already existed, and the
Cranelift backend already converted integers to floating point, but there was no way to
write `value as int`, `value as double`, or `value as float`. Programs could not
truncate a computed floating-point result to an integer or narrow `double` to `float`
without switching to C.

This ADR accepts explicit `as` casts between numeric primitive types: the integer
family (`byte`, `short`, `int`, `long`, `u8`, `u16`, `u32`, `u64`,
`isize`, `usize`) and `float`/`double`. Integer-to-integer casts keep the ADR 0024
rules.

## Decision

1. **Syntax and allowed casts.** The syntax is unchanged: `expression as Type`, parsed
   exactly as in ADR 0024. Both the operand and the target must be non-nullable,
   non-array numeric primitive types. The allowed numeric pairs are:
   - every integer type to every integer type (unchanged from ADR 0024);
   - every integer type to and from `float` and `double`;
   - `float` to `double` and `double` to `float`.
2. **Safety context.** Numeric casts, including floating-point casts, do not require an
   `unsafe` block or an `@Unsafe` method. Only casts involving raw pointers keep the
   ADR 0024 `unsafe` gate (`TGL-E2028`).
3. **Rejected casts.** All non-numeric casts remain rejected with `TGL-E2034`:
   `boolean`, `char`, casts involving classes, interfaces, `String`, structs, enums,
   or arrays, casts from `null`, and pointer casts whose pointee is not C ABI-compatible.
   Pointer-to-floating-point and floating-point-to-pointer casts are also rejected with
   `TGL-E2034` even in `unsafe` code: raw pointers may only be cast to and from raw
   pointers or pointer-width integers under the ADR 0024 rules. A cast result is a value,
   not an lvalue.
4. **Conversion semantics.** All conversions are emitted directly as Cranelift
   operations with no runtime helper and no companion runtime check:
   - integer to `float`/`double`: `fcvt_from_sint` for signed sources and
     `fcvt_from_uint` for unsigned sources (already present in the backend);
   - `float` to `double`: `fpromote`, exact (already present);
   - `double` to `float`: `fdemote`;
   - floating point to signed integers: `fcvt_to_sint_sat`;
   - floating point to unsigned integers: `fcvt_to_uint_sat`.
   Floating-point-to-integer casts truncate toward zero and saturate on out-of-range or
   NaN inputs to the target type's range (NaN converts to 0) instead of trapping or
   invoking undefined behavior. No cast allocates, frees, or touches reference counts.
5. **HIR and MIR.** Type checking produces the existing `HirExprKind::Cast` node with the
   resolved target type; no new HIR shape is introduced. MIR `explicit_cast` extends its
   scalar check to include `float`/`double` and still rejects pointer-to-float and
   float-to-pointer pairs (internal `TGL-E3003`). It emits the existing
   `MirInstruction::Cast` between typed locals, always materialising a destination local
   of the target type unless source and target types are identical. No new MIR
   instruction is introduced.
6. **Backend.** `cast_value` in the Cranelift backend adds the `double` to `float`
   demotion and the two saturating float-to-integer conversions; integer-to-float and
   `float` to `double` paths were already present. Locals keep `MirType::Float` as
   `f32` and `MirType::Double` as `f64`.
7. **Analysis and extern interaction.** Safety, borrow/ownership summary, and
   `@NoHeap` analysis visit cast operands as before and treat casts as non-allocating
   and non-escaping. `@Extern` signatures already accept `float` and `double`
   argument/return types (ADR 0022); their results can now be converted explicitly with
   `as` and their arguments can be computed from integer values.

## Limitations (explicitly not implemented)

- No `boolean`, `char`, class, interface, `String`, struct, enum, or array casts; no
  casts from `null`; no user-defined conversion operators and no checked casts.
- No pointer-to-floating-point or floating-point-to-pointer casts, pointer arithmetic
  over `ptr<float>`/`ptr<double>` element sizes beyond the existing C ABI scalar sizes,
  or C struct/union layout rules.
- No function-pointer types, variadic `@Extern` declarations, extern data/globals
  (added by ADR 0031), inline assembly, or array types.
- No floating-point remainder (`%`) lowering (still rejected by code generation), no
  floating-point to decimal formatting beyond the existing `%g` runtime printing, and no
  compile-time constant folding guarantee for casts.
- No bounds, null, alignment, aliasing, provenance, or pointer lifetime/validity checks;
  `unsafe` code owns pointer invariants, and this slice is not a full memory-safety
  claim.
- No ownership/drop/ARC interaction beyond the conservative ADR 0022 escape treatment.

## Tests

- Type-checker test `floating_point_casts_lower_to_hir_and_validate_operand_types`
  covers `double as int`, `int as double`, `double as float`, `double as u8`,
  `float as double`, and the literal `1.5 as int`, asserting target types and the
  `HirExprKind::Cast` shape; it rejects `boolean as double`, `double as boolean`,
  class, `String`, `null`, array, `ptr<int> as double`, and `double as ptr<int>`
  with `TGL-E2034`.
- MIR test `floating_point_casts_lower_to_typed_cast_instructions` checks that
  `int as double`, `double as int`, `double as float`, `float as double`, and
  `float as u8` each lower to a typed `MirInstruction::Cast` between the expected
  source and destination local types.
- Formatter test `formats_floating_point_casts` round-trips casts between integer
  primitives, `float`, and `double`.
- The CLI integration test `build_runs_floating_point_casts_with_extern_c_object`
  builds a program that widens `int` to `double`, narrows `double` to `float`,
  truncates negative and positive floating-point values to `int`, wraps a value through
  `u8`, and calls C `@Extern` functions taking and returning `double`, `float`, and
  `int`; it is skipped when no native linker or C compiler is available.
- Existing type-checker negative coverage keeps rejecting boolean and pointer casts
  with `TGL-E2034`.

## Consequences

- Floating-point values can be converted explicitly to and from integer types and
  between `float` and `double` in safe code without C glue.
- The slice adds no new MIR instructions, runtime helpers, hidden allocation, reference
  counting, or `unsafe` Rust; it reuses `MirInstruction::Cast` and the existing
  Cranelift instruction set.
- The roadmap item stays partial/unchecked: boolean/reference casts, function pointers,
  variadics, extern data, inline assembly, C layout/struct rules, array types, and
  pointer lifetime/validity tracking remain open, and no full memory-safety claim is
  made.
