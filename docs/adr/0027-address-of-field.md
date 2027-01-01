# 0027 — Address-of an instance field (`&obj.field` / `&mut obj.field`)

- **Status:** Accepted (Phase 5 partial slice; extends ADR 0022 and ADR 0026 with
  address-of on instance fields; implicit `this` fields, array types, and pointer
  lifetime tracking beyond the ADR 0032/ADR 0033 returned-local-address rejections remain
  unimplemented, `&*p` is specified separately in ADR 0028,
  address-of static fields is added by ADR 0030, and extern data globals by ADR 0031;
  no full memory-safety claim)
- **Date:** Phase 5
- **Related:** [0022](0022-raw-pointers-and-c-abi-ffi.md),
  [0026](0026-address-of-pointer-index.md),
  [0011](0011-oop-object-model.md),
  [0012](0012-initial-memory-safety-analysis.md),
  [0013](0013-escape-analysis-and-stack-placement.md),
  [0005](0005-mir-cranelift-codegen-and-linker.md),
  [`../LANGUAGE_SPEC.md`](../LANGUAGE_SPEC.md),
  [`../MEMORY_MODEL.md`](../MEMORY_MODEL.md),
  [`../COMPILER_ARCHITECTURE.md`](../COMPILER_ARCHITECTURE.md),
  [`../DECISIONS.md`](../DECISIONS.md), [`../ROADMAP.md`](../ROADMAP.md)
- **Roadmap milestone:** Phase 5 — Memory safety (item "Raw-pointer operations and C ABI
  FFI rules", partial)

## Context

ADR 0022 restricted `&`/`&mut` to local variables and parameters, and ADR 0026 extended
it to raw-pointer indices `&p[i]`. There was no way to form the address of an instance
field, so C APIs taking a pointer to a single scalar (for example an out-parameter
`int *`) could not receive `&obj.field` directly; the expression was rejected with
`TGL-E2034`.

This ADR accepts `&obj.field` and `&mut obj.field` as the address of an instance field of
a class object. The result is the field's storage address, not a field read: the field is
neither loaded nor stored when the address is formed.

## Decision

1. **Syntax and result type.** In `unsafe` code, `&obj.field` produces `ptr<const T>` and
   `&mut obj.field` produces `ptr<T>`, where `T` is the declared field type. The receiver
   may be any instance receiver expression: `this.field`, `super.field`, or a
   parameter/local/field access of a class type. The operand is parsed with the existing
   unary address-of operator applied to the existing member access expression, so no
   lexer, grammar, AST, or formatter change is needed.
2. **Validation and diagnostics.** The operand goes through ordinary member access first
   (field lookup `TGL-E2007`, accessibility `TGL-E2006`/`TGL-E2008`, instance field
   through type name `TGL-E2015`), and then:
   - only instance fields can be addressed in this ADR (address-of a static field is
     added by ADR 0030); other member expressions such as enum constants report
     `TGL-E2034` ("taking the address of '...' in this subset requires a field access");
   - `&mut` on a `final` field reports `TGL-E2008` ("cannot take a mutable address of
     final field '...'"); `&` on a `final` field is allowed and produces
     `ptr<const T>`;
   - the receiver must be explicit: `&this.field` and `&obj.field` are accepted, while a
     bare field name (`&field`) reports `TGL-E2034` ("taking the address of field '...'
     requires an explicit receiver such as 'this.field'"), and parenthesized or other
     arbitrary operands (`&(obj.field)`) keep reporting `TGL-E2034`;
   - the address-of safety gate runs first: `&obj.field` and `&mut obj.field` outside an
     `unsafe` block or `@Unsafe` method report `TGL-E2028`.
3. **HIR.** Type checking lowers the form to the existing
   `HirExprKind::Unary { operator: AddressOf | AddressOfMut, operand: HirExprKind::Field { receiver: Some(..), field } }`
   shape, so no new HIR node is introduced and the existing safety analysis walks the
   receiver through the field operand.
4. **MIR.** Lowering emits a new `MirInstruction::FieldAddress { dest, object, offset }`:
   - `object` is the receiver's `MirType::Reference` local, after the same `CheckNonNull`
     check that a normal field access performs;
   - `offset` is the static layout offset of the field from `MirContext::field_offsets`
     (the same offset used by `LoadField`/`StoreField`, i.e. the 8-byte slot after the
     8-byte type-id header);
   - `dest` is a `MirType::Pointer` local holding the computed address;
   - no `LoadField`, `StoreField`, `LoadIndirect`, or `StoreIndirect` is emitted for the
     address-of expression itself. Field types that code generation does not support
     (for example struct-typed fields) still report `TGL-E3001` as ordinary field access
     does.
5. **Cranelift backend.** `FieldAddress` adds the constant field offset to the object
   reference pointer (`iadd` with an `iconst` delta) and defines the destination local;
   the object must be a reference and the destination must be a raw pointer, otherwise
   code generation reports a backend error. The resulting value is an ordinary
   pointer-width value usable with `*p`, `p[i]`, pointer arithmetic, casts, and `@Extern`
   calls.
6. **Escape analysis.** Taking the address of a field exposes part of an object's
   storage, so a function containing any `FieldAddress` falls under the conservative
   ADR 0022 `uses_reference_pointer` rule: reference parameters and allocations in that
   function are treated as escaping and receive no automatic stack placement, drop
   calls, or `tegal_free` release. Explicit `heap` objects in such functions therefore
   leak in this subset, even when the addressed field is a primitive scalar.
7. **Extern interaction.** `&mut obj.field` can be passed directly to an `@Extern`
   function taking a C ABI-compatible `T *`; writes performed by C through that pointer
   are visible through the Tegal object afterwards. No C struct layout is implied: the
   pointer addresses one scalar field inside the Tegal object layout, and C code must not
   treat it as a pointer into a C aggregate.

## Limitations (explicitly not implemented)

- No address-of static fields in this ADR (`&Type.field` is added by ADR 0030) and no
  extern data/globals (added by ADR 0031); static object storage remains unimplemented.
- No address-of an implicit `this` field through a bare name (`&field`); write
  `&this.field`. No address-of arbitrary expressions (`&(a + b)`, `&call()`), which
  still report `TGL-E2034`; `&*p` is specified in ADR 0028.
- No array types (`T[]`); `&p[i]` applies only to raw-pointer indices (ADR 0026), and
  indexing an address-of result (`(&mut obj.field)[i]`) would step by the pointee size
  inside the object's 8-byte field slots, which is unchecked and undefined behavior.
- No bounds, null, alignment, aliasing, provenance, or lifetime/validity checks for the
  computed pointer: the pointer may dangle after the object is freed or after a return,
  and `unsafe` code owns the invariant.
- No field drop order, partial initialization, C struct/union layout rules, function
  pointers, variadics, extern data, inline assembly, or boolean/reference casts
  (floating-point casts added by ADR 0029); no
  ARC/weak interaction beyond the conservative escape treatment in decision 6.
- This slice is not a full memory-safety claim.

## Tests

- Type-checker test `address_of_field_lowers_to_field_pointer` covers `&mut this.value`,
  `&this.value`, `&mut box.value`, `&box.value`, and `&mut super.value`, asserting the
  `ptr<T>`/`ptr<const T>` result types and the `Unary { AddressOf*, Field { receiver } }`
  HIR shape.
- Type-checker test `address_of_field_validates_safety_context_modifiers_and_target`
  covers safe-code `TGL-E2028` for instance and static fields, `&mut` on a `final`
  static field `TGL-E2008`, enum constants, parenthesized operands, and bare implicit
  `this` field names `TGL-E2034`, plus a positive case for `&` on a `final` field.
- Formatter test `formats_address_of_field` round-trips `&mut box.value`,
  `&box.value`, and `*&mut box.value`.
- MIR test `address_of_field_lowers_to_field_address_without_indirect_access` checks the
  `FieldAddress` operand/result types, that its offset equals the `LoadField` offset of
  the same field, and that no indirect load or store is emitted.
- The CLI integration test `build_runs_field_address_with_extern_c_object` prints
  `*slot`, writes through `*slot`, reads a second field through `&box.other`, and passes
  `&mut box.value` to an `@Extern` C function taking `int *`; it is skipped when no
  native linker or C compiler is available.

## Consequences

- Tegal code can hand native C APIs a pointer to a single instance field instead of
  copying the value into a local; the operation stays inside the existing `unsafe` gate
  and keeps the compiler crates free of `unsafe` Rust, hidden allocation, and reference
  counting.
- The new `FieldAddress` MIR instruction is the first raw-pointer operation whose
  address arithmetic is folded into MIR lowering rather than emitted as `Binary::Add`;
  it reuses the ADR 0024 pointer representation and needs no new runtime support.
- The roadmap item stays partial/unchecked: function pointers, variadics, extern data,
  inline assembly, C layout rules, array types, and pointer lifetime tracking remain
  open, and no full memory-safety claim is made.
