# 0031 — Extern data globals (`@Extern("symbol")` static fields)

- **Status:** Accepted (Phase 5 partial slice; extends ADR 0022 and ADR 0030 with
  imported C data symbols (opaque `ptr<void>`/`ptr<const void>` field types are added
  by ADR 0034); function pointers, variadics, inline assembly, C layout
  rules, array types, and pointer lifetime tracking beyond the ADR 0032/ADR 0033
  returned-local-address rejections remain unimplemented; no full
  memory-safety claim)
- **Date:** Phase 5
- **Related:** [0022](0022-raw-pointers-and-c-abi-ffi.md),
  [0030](0030-address-of-static-field.md),
  [0034](0034-void-raw-pointers.md),
  [0027](0027-address-of-field.md),
  [0011](0011-oop-object-model.md),
  [0005](0005-mir-cranelift-codegen-and-linker.md),
  [`../LANGUAGE_SPEC.md`](../LANGUAGE_SPEC.md),
  [`../MEMORY_MODEL.md`](../MEMORY_MODEL.md),
  [`../COMPILER_ARCHITECTURE.md`](../COMPILER_ARCHITECTURE.md),
  [`../DECISIONS.md`](../DECISIONS.md), [`../ROADMAP.md`](../ROADMAP.md)
- **Roadmap milestone:** Phase 5 — Memory safety (item "Raw-pointer operations and C ABI
  FFI rules", partial)

## Context

ADR 0022 declared bodyless `@Extern("symbol")` static class methods that call C
functions, and ADR 0030 made the address of a Tegal static-field slot available with
`&Type.field`. C libraries also export global variables — counters, configuration
values, handles passed to C — but Tegal code could not name them. An `@Extern`
annotation on a field was rejected as an unsupported annotation (`TGL-E2002`), and
there was no way to reference an external data symbol or pass the address of C state
to a C API.

This ADR accepts `@Extern("symbol")` on `static` class fields as a declaration of an
imported C data symbol. The Tegal object references the symbol without defining
storage for it; the native linker resolves it from object files supplied through
`tegalc build --object`, exactly like `@Extern` functions.

## Decision

1. **Syntax and declaration.** A class field may be annotated with
   `@Extern("symbol")`:

   ```java
   class Native {
       @Extern("tegal_counter")
       static int counter;

       @Extern("tegal_limit")
       static final int limit;
   }
   ```

   The annotation reuses the existing method `@Extern` syntax and string-literal
   symbol argument. The field must be declared in a class, must be `static`, must not
   have an initializer, and its declared type must be a C ABI-compatible type under the
   existing ADR 0022 predicate: the integer family (`byte`, `short`, `int`, `long`,
   `u8`–`u64`, `isize`, `usize`), `float`, `double`, and raw pointers to those types
   (`ptr<T>`/`ptr<const T>`). `boolean`, `char`, `String`, class/reference types,
   nullable types, and array types remain rejected. `final` is allowed and declares the
   C symbol read-only to Tegal code.
2. **Validation and diagnostics.**
   - `@Extern` on a field requires a non-empty valid C identifier symbol argument and
     rejects missing or invalid symbols with `TGL-E2034`, matching `@Extern` methods;
     a duplicate `@Extern` annotation reports `TGL-E2003`.
   - `@Extern` on a non-static field, on a struct/interface/enum field, with an
     initializer, or with a non-C-ABI-compatible type reports `TGL-E2034` ("extern
     field '...' must be static" / "cannot have an initializer" / "cannot have type
     '...': only C ABI-compatible types are allowed").
   - Any other annotation on a field keeps reporting `TGL-E2002` ("annotation '@...'
     is not supported yet").
   - Reading, writing, compound-assigning, or taking the address of an extern field
     outside an `unsafe` block or `@Unsafe` method reports `TGL-E2028`, whether the
     field is named through the type name, an instance receiver, `super`, or an
     implicit field identifier inside the declaring class. The check is performed on
     every existing field access path, so no new access form is introduced.
   - Writing to a `final` extern field and forming `&mut` on it report `TGL-E2008`;
     reading and `&` on a `final` extern field produce `ptr<const T>`.
   - `@NoHeap` rules are unchanged: an `@NoHeap` method cannot contain an `unsafe`
     block (`TGL-E2027`) and cannot be combined with `@Unsafe` (`TGL-E2028`), so extern
     data access is not available from `@NoHeap` methods; no heap allocation is
     inserted anywhere by this slice.
3. **HIR.** `HirField` gains `extern_symbol: Option<String>`, set by type checking for
   `@Extern` static fields and `None` for every ordinary field. The HIR dump renders
   `extern(symbol)` after the existing `static`/`final` markers. `HirExprKind::Field`
   and `HirFunction` are unchanged; the field id already identifies the declaration.
4. **MIR.** `MirGlobal` gains `extern_symbol: Option<String>`. Lowering a static field
   with `extern_symbol` uses the C symbol text as the `MirGlobal` symbol instead of
   `tegal_global_<index>`, skips compile-time initializer evaluation, and stores a
   zero placeholder constant that code generation never emits. The field is registered
   in `LoweringContext::static_fields` exactly like a module-local static field, so
   `LoadGlobal`, `StoreGlobal`, and `GlobalAddress` need no new instruction or operand.
   The MIR dump prints `external` globals as `global #N <symbol> <Type.name>: <type> extern`
   without `= initializer`.
5. **Cranelift backend.** `declare_global_data` declares a global with an
   `extern_symbol` using `declare_data(symbol, Linkage::Import, true, false)`
   (imported, writable, non-TLS) and never calls `define_data`, so the object file contains an undefined data
   symbol. A mismatched or empty external symbol is rejected as a backend error.
   Module-local static fields keep their existing `Linkage::Local` 8-byte slots and
   initializer bytes. Loads, stores, and `symbol_value` addressing use the declared
   MIR type and the imported symbol address, so the C object's actual storage type,
   size, and alignment must match the Tegal declaration. A missing C symbol surfaces
   as a linker error from the platform linker, not as a Tegal diagnostic.
6. **Address-of and escape analysis.** `&Type.field`/`&mut Type.field` on an extern
   field lowers to `GlobalAddress` over the imported symbol, valid for the whole
   program. As in ADR 0022 and ADR 0030, a function containing any `GlobalAddress`
   falls under the conservative `uses_reference_pointer` rule, so reference parameters
   and allocations in that function are treated as escaping and receive no automatic
   stack placement, drop calls, or `tegal_free` release.
7. **Safety boundary.** Extern data is an unchecked `unsafe` boundary value:
   Tegal does not verify that the C object defines the symbol, that its type/layout
   matches the declaration, that the memory is initialized or still valid, or that
   concurrent C and Tegal accesses are synchronized. Reading or writing through a
   pointer to extern data obeys the same ADR 0022 raw-pointer rules. No heap
   allocation, reference counting, or runtime helper is inserted.

## Limitations (explicitly not implemented)

- No extern data arrays, structs/unions, nullable types, `boolean`/`char`/`String`
  globals, function-pointer-typed globals, or thread-local storage.
- No C type-size/alignment/layout verification against the linked object and no
  C header or symbol signature checking; a mismatched declaration is undefined
  behavior in unsafe code.
- No cross-module Tegal visibility beyond ordinary field visibility/accessibility, no
  runtime initialization order or static object initialization syntax (`<clinit>`),
  and no destructor/cleanup for C globals.
- No function pointers, variadic `@Extern` declarations, inline assembly, C
  struct/union layout ABI rules, array types, or pointer lifetime/validity tracking
  beyond the ADR 0032/ADR 0033 returned-local-address rejections;
  `@Extern` on fields of non-class types is rejected rather than given separate
  semantics.
- No full memory-safety claim; this slice extends the existing partial Phase 5
  raw-pointer/FFI subset only.

## Tests

- Type-checker test `extern_static_fields_lower_to_extern_globals` checks
  `@Extern("tegal_counter") static int counter`, a `static final` extern field,
  `double` and `ptr<int>` extern fields, unsafe reads/writes/address-of through the
  type name and through an implicit identifier inside the declaring class, the
  `HirField::extern_symbol` values, and the HIR dump `extern(symbol)` marker.
- Type-checker test `extern_static_fields_are_validated` covers missing and invalid
  symbols, duplicate `@Extern`, non-static fields, fields with initializers,
  non-C-ABI types (`String`, `boolean`, class reference), struct fields, unsupported
  field annotations (`TGL-E2002`), safe reads/writes and safe implicit identifier
  access (`TGL-E2028`), `final` field writes and `&mut` (`TGL-E2008`), and an
  `@NoHeap` method reading an extern field (`TGL-E2027`).
- MIR test `extern_static_fields_lower_to_extern_globals` checks that the extern
  globals use the C symbol text, carry `extern_symbol`, keep a zero placeholder
  initializer, lower reads/writes/address-of to `LoadGlobal`/`StoreGlobal`/
  `GlobalAddress` over the same global id, keep `@Extern` function declarations as
  external calls, and render `extern` globals in the dump.
- Backend test `extern_data_references_imported_c_symbols` checks that the emitted
  object contains one undefined `Data` symbol named `tegal_counter`.
- The CLI integration test `build_runs_extern_data_with_extern_c_object` links a C
  object defining `int tegal_counter` and `double tegal_ratio`, prints and updates the
  extern fields from Tegal, calls an `@Extern` C function that changes the C global,
  takes `&mut` of the extern field, and observes the writes; it is skipped when no
  native linker or C compiler is available.

## Consequences

- Tegal code can read, update, and address C global variables imported from native
  objects while staying inside the existing `unsafe`/`@Unsafe` gate and without adding
  heap allocation, reference counting, or new runtime support.
- The implementation reuses the existing static-field global path, `LoadGlobal`/
  `StoreGlobal`/`GlobalAddress` instructions, and `GlobalAddress` backend addressing;
  only HIR/MIR metadata, declaration validation, and `Linkage::Import` data
  declarations are new.
- The roadmap item stays partial/unchecked: function pointers, variadics, inline
  assembly, C layout/struct rules, array types, and pointer lifetime/validity tracking
  beyond the ADR 0032/ADR 0033 returned-local-address rejections
  remain open, and no full memory-safety claim is made.
