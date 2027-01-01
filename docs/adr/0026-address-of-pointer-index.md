# 0026 — Address-of a pointer index (`&p[i]` / `&mut p[i]`)

- **Status:** Accepted (Phase 5 partial slice; extends ADR 0022, ADR 0024, and ADR 0025
  with address-of on raw-pointer indices; address-of fields are specified in ADR 0027
  and `&*p` in ADR 0028; array types, bounds/null checks, and pointer lifetime tracking
  beyond the ADR 0032/ADR 0033 returned-local-address rejections
  remain unimplemented; no full memory-safety claim)
- **Date:** Phase 5
- **Related:** [0022](0022-raw-pointers-and-c-abi-ffi.md),
  [0024](0024-casts-and-pointer-arithmetic.md),
  [0025](0025-pointer-indexing.md),
  [0012](0012-initial-memory-safety-analysis.md),
  [0005](0005-mir-cranelift-codegen-and-linker.md),
  [`../LANGUAGE_SPEC.md`](../LANGUAGE_SPEC.md),
  [`../MEMORY_MODEL.md`](../MEMORY_MODEL.md),
  [`../COMPILER_ARCHITECTURE.md`](../COMPILER_ARCHITECTURE.md),
  [`../DECISIONS.md`](../DECISIONS.md), [`../ROADMAP.md`](../ROADMAP.md)
- **Roadmap milestone:** Phase 5 — Memory safety (item "Raw-pointer operations and C ABI
  FFI rules", partial)

## Context

ADR 0025 added postfix raw-pointer indexing `p[i]`, which desugars to `*(p + i)` and can
be used as a read or assignment target. Passing the address of an element to an
`@Extern` C function taking `T *` still had to be written as `p + i`, because address-of
(`&`/`&mut`) was restricted to local variables and parameters (ADR 0022); `&p[i]`
reported `TGL-E2034`.

This ADR accepts `&p[i]` and `&mut p[i]` as address-of a pointer index. The result is the
computed element address, not a dereference: no memory is read or written, and the
existing pointer arithmetic is reused.

## Decision

1. **Syntax and result type.** In `unsafe` code, `&p[i]` produces `ptr<const T>` and
   `&mut p[i]` produces `ptr<T>`, where `T` is the pointee type of `p`. Both forms are
   parsed as the existing unary address-of operators applied to the postfix index
   expression, so no grammar, AST, or formatter change is needed. `&mut p[i]` requires a
   read/write pointer; `&p[i]` accepts both `ptr<T>` and `ptr<const T>`.
2. **Semantics.** The value of `&p[i]`/`&mut p[i]` is the element address `p + i` under
   the ADR 0024 pointer-arithmetic rules: the index is scaled by the static byte size of
   the pointee type and the address arithmetic wraps at machine width. No load or store
   is performed; the pointee is neither read nor written.
3. **Validation and diagnostics.** Operands follow the ADR 0025 indexing rules and are
   rejected with `TGL-E2034` when the target is not a raw pointer, when the pointee is
   not C ABI-compatible (for example `ptr<Box>`), or when the index is not an integer.
   Taking a mutable address through a read-only pointer (`&mut p[i]` with `ptr<const T>`)
   is rejected with `TGL-E2034`: "cannot take a mutable address through read-only
   pointer type '...'". The existing address-of safety gate runs first: `&p[i]` and
   `&mut p[i]` outside an `unsafe` block or `@Unsafe` method report `TGL-E2028`.
4. **HIR, MIR, and backend.** Type checking lowers `&p[i]`/`&mut p[i]` to the existing
   `HirExprKind::Binary { operator: Add, left: p, right: i }` node with the pointer type
   `ptr<const T>`/`ptr<T>`. MIR lowering therefore emits the ADR 0024 scaled-offset
   multiplication and pointer-typed `Binary::Add`, and emits no `LoadIndirect` or
   `StoreIndirect`; no new MIR instructions, Cranelift operations, linker behavior, or
   runtime support are introduced.
5. **Extern interaction.** The resulting `ptr<T>` value is an ordinary raw-pointer value,
   so it can be passed directly to an `@Extern` function with a C ABI-compatible pointer
   parameter (for example `Native.bump(&mut base[1])`) or stored in a local.

## Limitations (explicitly not implemented)

- No address-of fields (`&obj.field`, later ADR 0027), no `&*p` re-borrowing form (later
  ADR 0028), and no address-of arbitrary expressions other than locals, parameters, and
  pointer indices; those reported `TGL-E2034` in this slice.
- No array types (`T[]`), array allocation, array length, or slicing; `&p[i]` only
  applies to raw-pointer indices.
- No bounds, null, alignment, aliasing, provenance, or lifetime/validity checks: `&p[i]`
  may produce an out-of-bounds or dangling pointer, and using it is undefined behavior at
  the native level; `unsafe` code owns the invariant.
- No C struct/union layout rules, function pointers, variadics, extern data, inline
  assembly, boolean/reference casts (floating-point casts added by ADR 0029), or ownership/drop/ARC interaction with indexed
  pointers beyond the conservative escape treatment inherited from ADR 0022.

## Tests

- Parser test `pointer_index_expressions_are_postfix_operators` covers `&mut values[index]`
  and `&values[index]` as address-of unary expressions over a postfix index.
- Formatter test `formats_pointer_indexing` round-trips `&mut values[index]` and
  `&values[index]`.
- Type-checker tests `address_of_pointer_index_lowers_to_pointer_addition` (result types
  `ptr<int>`/`ptr<const int>` and the pointer-addition HIR shape) and
  `address_of_pointer_index_validates_pointer_index_and_safety_context` (safe-code
  `TGL-E2028`; `&mut` through `ptr<const T>`, non-pointer targets, non-C-ABI pointees,
  and non-integer indices `TGL-E2034`).
- MIR test `address_of_pointer_index_lowers_to_scaled_addition_without_load` checks the
  scaled multiply and pointer add and that no indirect load/store is emitted.
- The CLI integration test `build_runs_pointer_indexing_with_extern_c_object` stores
  `&mut base[1]` and `&base[2]` in locals, dereferences them, and passes the slot to an
  `@Extern` C function taking `int *`; it is skipped when no native linker or C compiler
  is available.

## Consequences

- C APIs taking element pointers can be called directly with `&mut buffer[i]` instead of
  writing `buffer + i`; address-of a pointer index stays inside the existing `unsafe`
  gate and keeps the pipeline free of `unsafe` Rust, hidden allocation, and reference
  counting.
- The roadmap item stays partial/unchecked: field address-of is specified separately in
  ADR 0027 and `&*p`/`&mut *p` in ADR 0028; function pointers,
  variadics, extern data, inline assembly, C layout rules, array types, and pointer
  lifetime tracking remain open, and no full memory-safety claim is made.
