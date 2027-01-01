# 0028 — Address-of a dereference (`&*p` / `&mut *p`)

- **Status:** Accepted (Phase 5 partial slice; extends ADR 0022 with address-of on a
  dereference; dereferencing an opaque void pointer is rejected by ADR 0034; array types
  and pointer lifetime tracking beyond the ADR 0032/ADR 0033
  returned-local-address rejections remain unimplemented, and
  address-of static fields is added by ADR 0030, and extern data globals by ADR 0031;
  no full memory-safety claim)
- **Date:** Phase 5
- **Related:** [0022](0022-raw-pointers-and-c-abi-ffi.md),
  [0025](0025-pointer-indexing.md),
  [0026](0026-address-of-pointer-index.md),
  [0027](0027-address-of-field.md),
  [0012](0012-initial-memory-safety-analysis.md),
  [0013](0013-escape-analysis-and-stack-placement.md),
  [0034](0034-void-raw-pointers.md),
  [0005](0005-mir-cranelift-codegen-and-linker.md),
  [`../LANGUAGE_SPEC.md`](../LANGUAGE_SPEC.md),
  [`../MEMORY_MODEL.md`](../MEMORY_MODEL.md),
  [`../COMPILER_ARCHITECTURE.md`](../COMPILER_ARCHITECTURE.md),
  [`../DECISIONS.md`](../DECISIONS.md), [`../ROADMAP.md`](../ROADMAP.md)
- **Roadmap milestone:** Phase 5 — Memory safety (item "Raw-pointer operations and C ABI
  FFI rules", partial)

## Context

ADR 0022 added `&local`/`&mut local` and `*p` read/write dereference, and ADR 0026 and
ADR 0027 extended address-of to pointer indices (`&p[i]`) and instance fields
(`&obj.field`). There was still no way to re-borrow a raw pointer as
`&*p` or `&mut *p`: the address-of operand was rejected because it was not a local,
index, or instance field (`TGL-E2034`). Native APIs that take an in/out pointer could
not be called through an existing `ptr<T>` without rewriting the pointer expression.

This ADR accepts `&*p` and `&mut *p` as address-of a raw-pointer dereference. The result
is the pointer value itself with the requested constness; no memory is read or written.

## Decision

1. **Syntax and result type.** In `unsafe` code, `&*p` produces `ptr<const T>` and
   `&mut *p` produces `ptr<T>`, where `p` has type `ptr<T>` or `ptr<const T>`. Both
   forms parse with the existing unary address-of operator applied to the existing
   unary dereference expression, so no lexer, grammar, AST, or formatter change is
   needed.
2. **Semantics.** `&*p` and `&mut *p` evaluate the pointer operand once and yield the
   same address value; `&*p` downgrades the result to `ptr<const T>` and `&mut *p` keeps
   `ptr<T>` (the input must be a read/write pointer). No load or store is performed: the
   pointee is neither read nor written.
3. **Validation and diagnostics.** The operand must have a raw-pointer type; taking the
   address of a dereference of a non-pointer (`&mut *value` where `value` is an `int`)
   reports `TGL-E2034`. `&mut *p` through a read-only pointer (`ptr<const T>`) reports
   `TGL-E2034`: "cannot take a mutable address through read-only pointer type '...'".
   The address-of safety gate runs first: `&*p` and `&mut *p` outside an `unsafe` block
   or `@Unsafe` method report `TGL-E2028`. A parenthesized operand such as `&(*p)`
   keeps reporting `TGL-E2034` through the existing address-of local-only rule, and
   other address-of operands are unchanged.
4. **HIR.** Type checking lowers the form to the existing
   `HirExprKind::Unary { operator: AddressOf | AddressOfMut, operand: HirExprKind::Unary { operator: Dereference, operand: p } }`
   shape with the resulting pointer type, so no new HIR node is introduced; the
   required `unsafe` check is reported once for the combined operation, not twice.
5. **MIR and backend.** MIR lowering recognizes the address-of-dereference shape and
   emits only the evaluation of the pointer operand: the result local is the pointer
   value itself, with no `LoadIndirect`, `StoreIndirect`, `AddressOfLocal`, or
   `FieldAddress` instruction and no new MIR instruction, Cranelift operation, linker
   behavior, or runtime support. The pointer operand type and the result type must both
   be `MirType::Pointer`, otherwise lowering reports an internal `TGL-E3003` error.
6. **Escape analysis and extern interaction.** Because no instruction is emitted, no
   new escape trigger is introduced; functions that form `&*p` keep the ADR 0013/0022
   escape treatment and the conservative leak behavior of any reference operations they
   already contain. The resulting pointer value is an ordinary raw-pointer value usable
   with `*p`, `p[i]`, pointer arithmetic, casts, and `@Extern` calls.

## Limitations (explicitly not implemented)

- No address-of static fields in this ADR (`&Type.field` is added by ADR 0030) and no
  extern data/globals (added by ADR 0031).
- No address-of arbitrary expressions other than locals, parameters, pointer indices,
  instance fields, and dereferences (`&(a + b)`, `&call()`, `&(*p)` still report
  `TGL-E2034`).
- No array types (`T[]`), function pointers, variadics, extern data, inline assembly, C
  layout/struct ABI rules, or boolean/reference casts (floating-point casts added by
  ADR 0029).
- No bounds, null, alignment, aliasing, provenance, or lifetime/validity checks: `&*p`
  is the pointer value itself and may be null or dangle like any raw pointer; `unsafe`
  code owns the invariant.
- No ownership/drop/ARC interaction beyond the conservative ADR 0022 escape treatment.
- This slice is not a full memory-safety claim.

## Tests

- Type-checker test `address_of_dereference_lowers_to_pointer_reborrow` covers
  `&mut *values` (`ptr<int>` to `ptr<int>`), `&*values` (`ptr<int>` to `ptr<const int>`),
  and `&*values` (`ptr<const int>` to `ptr<const int>`), asserting the result type and
  the `Unary { AddressOf*, Unary { Dereference, p } }` HIR shape.
- Type-checker test `address_of_dereference_validates_pointer_and_safety_context` covers
  safe-code `TGL-E2028` for both forms, `&mut` through `ptr<const T>` `TGL-E2034`,
  non-pointer dereference operands (`&mut *value`, `&*value`) `TGL-E2034`, a
  parenthesized operand `&(*values)` `TGL-E2034`, and a positive `&mut *slot` /
  `&*values` case.
- Formatter test `formats_address_of_dereference` round-trips `&mut *values`,
  `*values + 1`, and `&*values`.
- MIR test `address_of_dereference_lowers_without_indirect_access` checks that
  `&mut *values` and `&*values` return the pointer parameter local unchanged and emit
  no `LoadIndirect` or `StoreIndirect`.
- The CLI integration test `build_runs_address_of_dereference_with_extern_c_object`
  forms `&mut *direct`, writes through it, reads `&*alias`, and passes the re-borrowed
  pointer to an `@Extern` C function taking `int *`; it is skipped when no native
  linker or C compiler is available.

## Consequences

- Existing raw pointers can be passed to C in/out parameters as `&mut *p` without
  rewriting the pointer expression, and read-only re-borrows stay explicit as `&*p`.
- The slice adds no new MIR instructions or runtime support: it reuses the existing
  pointer representation and the existing `unsafe` gate, keeping the compiler crates
  free of `unsafe` Rust, hidden allocation, and reference counting.
- The roadmap item stays partial/unchecked: function pointers, variadics, extern data,
  inline assembly, C layout rules, array types, and pointer lifetime tracking remain
  open, and no full memory-safety claim is made.
