# 0030 — Address-of a static field (`&Type.field` / `&mut Type.field`)

- **Status:** Accepted (Phase 5 partial slice; extends ADR 0022 and ADR 0027 with
  address-of on static fields; extern data/globals, function pointers, variadics,
  inline assembly, C layout rules, array types, and pointer lifetime tracking beyond the
  ADR 0032/ADR 0033 returned-local-address rejections remain
  unimplemented; no full memory-safety claim)
- **Date:** Phase 5
- **Related:** [0022](0022-raw-pointers-and-c-abi-ffi.md),
  [0027](0027-address-of-field.md),
  [0028](0028-address-of-dereference.md),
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

ADR 0027 added `&obj.field` and `&mut obj.field` for instance fields, but rejected
address-of a static field (`&Type.field`, `&mut Type.field`) with `TGL-E2034`
("cannot take the address of static field '...' in this subset"). Static fields are
already compile-time-initialized module-local 8-byte globals (`tegal_global_<index>`,
ADR 0011) that the backend addresses with `symbol_value` for `LoadGlobal`/`StoreGlobal`,
so the address of the slot exists; there was simply no way to name it. C APIs taking a
pointer to a single global scalar could not receive `&Type.field` directly, and Tegal code
could not update a static field through a pointer.

This ADR accepts `&Type.field` and `&mut Type.field` as the address of the static field's
global slot. The result is the slot address, not a field read: the slot is neither loaded
nor stored when the address is formed.

## Decision

1. **Syntax and result type.** In `unsafe` code, `&Type.field` produces `ptr<const T>` and
   `&mut Type.field` produces `ptr<T>`, where `T` is the declared type of the static field.
   The receiver may be the type name or any instance receiver expression (`counter.field`,
   `this.field`, `super.field`), because ordinary static field access through a receiver is
   already accepted. The operand is parsed with the existing unary address-of operator
   applied to the existing member access expression, so no lexer, grammar, AST, or
   formatter change is needed.
2. **Validation and diagnostics.** The operand goes through ordinary member access first
   (field lookup `TGL-E2007`, accessibility `TGL-E2006`/`TGL-E2008`, instance field through
   type name `TGL-E2015`), and then:
   - static and instance fields are addressable; other member expressions such as enum
     constants report `TGL-E2034` ("taking the address of '...' in this subset requires a
     field access");
   - `&mut` on a `final` static or instance field reports `TGL-E2008` ("cannot take a
     mutable address of final field '...'"); `&` on a `final` field is allowed and
     produces `ptr<const T>`;
   - an instance field still requires an explicit receiver: `&this.field` and `&obj.field`
     are accepted, while a bare field name (`&field`) reports `TGL-E2034`
     ("taking the address of field '...' requires an explicit receiver such as
     'this.field'"), and parenthesized or other arbitrary operands (`&(counter.field)`)
     keep reporting `TGL-E2034`;
   - the address-of safety gate runs first: `&Type.field` and `&mut Type.field` outside an
     `unsafe` block or `@Unsafe` method report `TGL-E2028`;
   - static field types that code generation does not support (for example struct-typed
     static fields) still report `TGL-E3001` at lowering, exactly as static field reads and
     writes do.
3. **HIR.** Type checking lowers the form to the existing
   `HirExprKind::Unary { operator: AddressOf | AddressOfMut, operand: HirExprKind::Field { receiver, field } }`
   shape, so no new HIR node is introduced. For `&Type.field` the field operand has no
   receiver (`receiver: None`); for `&counter.field` through an instance it keeps the
   receiver expression, matching ordinary static field access.
4. **MIR.** Lowering emits a new `MirInstruction::GlobalAddress { dest, global }`:
   - `global` is the static field's `MirGlobalId` from `LoweringContext::static_fields`,
     the same global used by `LoadGlobal`/`StoreGlobal`;
   - `dest` is a `MirType::Pointer` local holding the slot address;
   - when the HIR field carries an instance receiver (`&counter.field`, `&this.field`), the
     receiver is lowered for side effects before `GlobalAddress`, mirroring ordinary static
     field reads and writes (a `super` receiver is skipped); static fields never emit a null
     check on the receiver;
   - no `LoadGlobal`, `StoreGlobal`, `LoadIndirect`, or `StoreIndirect` is emitted for the
     address-of expression itself. The existing layout offset is not used: the address is
     the symbol address of the global slot, valid for the whole program.
5. **Cranelift backend.** `GlobalAddress` resolves the global's data id, declares the data
   in the function with `declare_data_in_func`, takes the symbol address with
   `symbol_value(pointer_type, data_ref)`, and defines the destination local; a
   non-pointer destination is rejected by the backend value-type check. No runtime helper,
   load, or store is emitted. The resulting value is an ordinary pointer-width value usable
   with `*p`, `p[i]`, pointer arithmetic, casts, and `@Extern` calls.
6. **Escape analysis.** A function containing any `GlobalAddress` falls under the
   conservative ADR 0022 `uses_reference_pointer` rule, exactly like `FieldAddress`:
   reference parameters and allocations in that function are treated as escaping and
   receive no automatic stack placement, drop calls, or `tegal_free` release. Explicit
   `heap` objects in such functions therefore leak in this subset, even when the addressed
   static field is a primitive scalar.
7. **Extern interaction.** `&mut Type.field` can be passed directly to an `@Extern`
   function taking a C ABI-compatible `T *`; writes performed by C through that pointer are
   visible through subsequent `Type.field` reads. Static slots remain module-local 8-byte
   globals (`tegal_global_<index>`); this ADR does not declare or import extern data
   symbols (added by ADR 0031), and no C struct layout is implied.

## Limitations (explicitly not implemented)

- No extern data/globals (added by ADR 0031), no function-pointer types, no variadic `@Extern` declarations, no
  inline assembly, no C struct/union layout rules, and no array types; `&Type.field`
  applies only to supported scalar/pointer/reference static field types, and
  struct-typed static fields report `TGL-E3001`.
- No address-of an enum constant (`&Enum.Variant` reports `TGL-E2034`), no address-of an
  implicit `this` field through a bare name (`&field`), and no address-of arbitrary
  expressions (`&(a + b)`, `&call()`); `&*p` is specified in ADR 0028.
- No bounds, null, alignment, aliasing, provenance, or lifetime/validity checks for the
  computed pointer: the slot lives for the whole program, but the pointer is unchecked and
  may be corrupted or used after C frees or redefines it; `unsafe` code owns the invariant.
- No boolean/reference casts and no pointer-to-floating-point or floating-point-to-pointer
  casts (ADR 0024, ADR 0029); no field drop order, partial initialization cleanup, or
  runtime static initialization order (`<clinit>`); static initializers remain compile-time
  constants only.
- No ARC/weak interaction beyond the conservative escape treatment in decision 6; this
  slice is not a full memory-safety claim.

## Tests

- Type-checker test `address_of_static_field_lowers_to_field_pointer` covers
  `&mut Counter.count`, `&Counter.total`, `&mut Counter.count` from another class,
  `&Counter.limit` on a `static final` field, and `&mut counter.total` through an instance
  receiver, asserting the `ptr<T>`/`ptr<const T>` result types and the
  `Unary { AddressOf*, Field { receiver } }` HIR shape (`receiver: None` through the type
  name, `Some` through an instance).
- Type-checker test `address_of_field_validates_safety_context_modifiers_and_target` covers
  safe-code `TGL-E2028` for both instance and static fields, `&mut` on a `final` static
  field `TGL-E2008`, enum constants, parenthesized operands, and bare implicit `this` field
  names `TGL-E2034`, plus a positive case for `&` on a `final` field.
- Formatter test `formats_address_of_static_field` round-trips `&mut Counter.count` and
  `&Counter.count`.
- MIR test `address_of_static_field_lowers_to_global_address_without_load` checks that
  `&mut Counter.count` and `&Counter.total` each emit `GlobalAddress` with a
  `MirType::Pointer` destination and the static field's global ID, that no global or
  indirect load/store is emitted, and that the dump renders `globaladdr`.
- The CLI integration test `build_runs_static_field_address_with_extern_c_object` prints a
  static field through `&mut Counter.count`, writes through the pointer and reads
  `Counter.count`, reads through `&Counter.count`, reads a `static final` field through
  `&Counter.limit`, and passes `&mut Counter.count` to an `@Extern` C function taking
  `int *`; it is skipped when no native linker or C compiler is available.

## Consequences

- Tegal code can hand native C APIs a pointer to a static-field slot and can mutate static
  state through that pointer without copying into a local; the operation stays inside the
  existing `unsafe` gate and keeps the compiler crates free of `unsafe` Rust, hidden
  allocation, and reference counting.
- The new `GlobalAddress` MIR instruction mirrors `FieldAddress` and matches the backend's
  existing `symbol_value` global addressing; it needs no new runtime support.
- The roadmap item stays partial/unchecked: extern data/globals, function pointers,
  variadics, inline assembly, C layout/struct rules, array types, and pointer
  lifetime/validity tracking remain open, and no full memory-safety claim is made.
