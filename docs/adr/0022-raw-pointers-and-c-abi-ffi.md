# 0022 — Raw pointers and C ABI FFI (`ptr<T>`, `@Extern("symbol")`)

- **Status:** Accepted (Phase 5 partial slice; raw-pointer types (opaque
  `ptr<void>`/`ptr<const void>` added by ADR 0034), address-of/dereference on
  locals, and bodyless `@Extern` C function declarations only; no pointer arithmetic,
  pointer/integer casts, function pointers, variadics, extern data (data globals added by
  ADR 0031), inline assembly, C
  layout/struct rules, or pointer lifetime tracking beyond the ADR 0032/ADR 0033
  returned-local-address rejections; no full memory-safety claim)
- **Date:** Phase 5
- **Related:** [0005](0005-mir-cranelift-codegen-and-linker.md),
  [0011](0011-oop-object-model.md),
  [0012](0012-initial-memory-safety-analysis.md),
  [0013](0013-escape-analysis-and-stack-placement.md),
  [0021](0021-explicit-shared-weak-ownership.md),
  [0034](0034-void-raw-pointers.md),
  [`../LANGUAGE_SPEC.md`](../LANGUAGE_SPEC.md),
  [`../MEMORY_MODEL.md`](../MEMORY_MODEL.md),
  [`../COMPILER_ARCHITECTURE.md`](../COMPILER_ARCHITECTURE.md),
  [`../DECISIONS.md`](../DECISIONS.md), [`../ROADMAP.md`](../ROADMAP.md)
- **Roadmap milestone:** Phase 5 — Memory safety (item "Raw-pointer operations and C ABI
  FFI rules", partial)

## Context

`docs/LANGUAGE_SPEC.md` §13 and `docs/MEMORY_MODEL.md` §8 require raw pointers, manual
allocation, and C ABI FFI to be confined to explicit `unsafe` boundaries. ADR 0012 added
the `@Unsafe`/`unsafe` call gate, but recorded that `unsafe` blocks were boundary markers
only: there were no raw-pointer operations, casts, inline assembly, or C ABI FFI calls to
place inside them. AGENTS.md rule 7 keeps compiler crates free of `unsafe` code, and rules
5–6 keep allocation and reference counting explicit.

This ADR records the first coherent slice that makes `unsafe` carry real operations:
typed raw pointers with local address-of/dereference, and declaration-only C ABI bindings
for external functions linked from precompiled native object files. It does not weaken
the no-GC, no-implicit-reference-counting, or `@NoHeap` rules, and it is not a full
memory-safety claim: `unsafe` code is responsible for the validity of the pointers and
for matching the C ABI signatures it declares.

## Decision

1. **Pointer types.** Source types `ptr<T>` and `ptr<const T>` parse into
   `TypeRefKind::Pointer { is_const, target }` and resolve to
   `TypeKind::Pointer { is_const, target }` in HIR. `ptr<T>` permits reads and writes
   through the pointer; `ptr<const T>` permits reads only. Pointer types may appear in
   local declarations, parameters, return types, and fields. A pointer's target cannot be
   `void`, nullable, or an array, and a pointer type itself cannot be nullable or an array
   element type (`ptr<T>?`, `ptr<int>[]`; `TGL-E2005`). There is no implicit conversion
   from an integer, class reference, or another pointee type to a pointer
   (`TGL-E2006`), and a pointer type has no members (`TGL-E2007`) and cannot be printed
   with `print`/`println` (`TGL-E2006`).
   - `ptr<T>` converts implicitly to `ptr<const T>`; the reverse conversion is rejected
     (`TGL-E2006`).
   - `null` is assignable to any pointer type and may be compared with a pointer;
     pointer-to-pointer equality accepts pointers with identical pointee types
     (top-level pointer constness does not affect equality), and other pointer
     comparisons (`<`, `>`, `+`, `-`, etc.) are rejected (`TGL-E2006`).
2. **Address-of and dereference.**
   - `&local` produces `ptr<const T>`; `&mut local` produces `ptr<T>`. Address-of
     applies only to a local variable or parameter name; fields, array elements, and
     arbitrary expressions are rejected (`TGL-E2034`). `&mut` on a `final` local is
     rejected (`TGL-E2008`), and taking the address of a `borrow`, `shared`, or `weak`
     binding is rejected (`TGL-E2034`).
   - `*p` reads the pointee as an expression and is also an assignment lvalue, so
     `*p = value` writes through the pointer. Assigning through a `ptr<const T>` is
     rejected (`TGL-E2034`); dereferencing a non-pointer or assigning through a
     non-pointer is rejected (`TGL-E2034`). Pointer values are opaque in this subset:
     there is no pointer arithmetic, no `ptr<T>` to `ptr<U>` cast, and no integer/pointer
     cast.
3. **Unsafe boundary gate.** Every address-of operation (`&` and `&mut`), every
   dereference read, every indirect write, and every `@Extern` call requires the
   operation to appear inside an `unsafe { ... }` block or inside an `@Unsafe` method;
   otherwise `TGL-E2028` is reported. `@Extern` methods are implicitly `@Unsafe` for
   call-gate purposes (`HirFunction.is_unsafe`) and cannot be combined with `@NoHeap`
   (`TGL-E2028`). Ordinary `@Unsafe` rules from ADR 0012 (override/implementation
   preservation, no `@NoHeap` combination) still apply.
4. **`@Extern("symbol")` declarations.** An annotation may carry one optional string
   literal argument (`Annotation.value`). `@Extern` is accepted only on bodyless,
   non-abstract, static methods of a class; other owners (interfaces, structs, enums),
   instance methods, abstract methods, and methods with a body are rejected
   (`TGL-E2034`). The argument is required and must be a valid C identifier
   (`[A-Za-z_][A-Za-z0-9_]*`); a missing or invalid argument is `TGL-E2034`, a duplicate
   `@Extern` annotation is `TGL-E2003`. `@NoHeap` and `@Unsafe` take no argument
   (`TGL-E2034`).
   - The declared signature must be C ABI-compatible: a return type of `void` or one of
     `byte`, `short`, `int`, `long`, `u8`, `u16`, `u32`, `u64`, `isize`, `usize`,
     `float`, `double`, or a pointer type whose target is itself C ABI-compatible
     (nested pointers are allowed). Parameters must be those C ABI types; `void` is
     allowed only as the return type. `boolean`, `char`, nullable types, arrays,
     `String`, classes, interfaces, structs, and enums are rejected (`TGL-E2034`).
   - An `@Extern` method is not a Tegal body: it never enters MIR function bodies and is
     callable like any static method, subject to the unsafe gate. The declaration carries
     `HirFunction.extern_symbol`, which MIR collects into `MirUnit.externals`.
5. **MIR representation.** `MirType::Pointer` is a pointer-width scalar; pointee
   constness is erased in MIR. Lowering emits:
   - `MirInstruction::AddressOfLocal { dest, local }` for `&`/`&mut` on a local;
   - `MirInstruction::LoadIndirect { dest, pointer }` for `*p` reads;
   - `MirInstruction::StoreIndirect { pointer, value }` for `*p = value` writes;
   - `MirCallee::External(MirExternalFunctionId)` for `@Extern` calls, resolved through
     `MirUnit::externals` (`MirExternalFunction { id, symbol, name, parameters,
     return_type, span }`).
   Null literals convert to `MirType::Pointer` at the MIR/backend boundary, and pointer
   equality lowers to ordinary `Binary` equality on pointer-width operands. Escape
   analysis from ADR 0013 is conservative around references: a function containing an
   `AddressOfLocal` of a reference-typed local, a reference-typed `LoadIndirect`
   destination, or a reference-typed `StoreIndirect` value treats all reference
   parameters/allocations as escaping, so such functions do not get automatic stack
   placement, drop calls, or deterministic `tegal_free` release in this slice.
6. **Cranelift backend.** `@Extern` declarations are declared as imported symbols
   (`Linkage::Import`) with a signature built by `ObjectModule::make_signature()`, which
   uses the target's default C ABI calling convention (the backend does not hardcode a
   platform convention). Repeated declarations of the same C symbol with identical
   signatures reuse the first declaration; conflicting signatures are rejected as a
   backend error. External calls use `declare_func_in_func` and `call`.
   - Locals whose address is taken are pre-scanned from `AddressOfLocal`; they receive
     an explicit stack slot (8 bytes on the supported 64-bit hosts) accessed with
     `stack_store`/`stack_load`, and `AddressOfLocal` emits `stack_addr`. Other locals
     remain Cranelift SSA variables.
   - `LoadIndirect`/`StoreIndirect` emit Cranelift `load`/`store` through the pointer
     value; pointer comparisons use integer comparisons; null pointer constants are
     pointer-width zero.
7. **Linker and CLI.** `LinkOptions` gains `extra_objects: Vec<PathBuf>`; the system C
   compiler driver invocation appends those object files alongside the generated object
   and the embedded runtime. `tegalc build` accepts repeatable `--object <PATH>` options
   and passes them through. A precompiled object file (for example `clang -c helper.c`)
   supplies the C symbols named by `@Extern`; the test suite compiles a small C helper at
   test time when a C compiler is available and skips otherwise.

## Limitations (explicitly not implemented)

ADR 0024 extends this slice with explicit `as` casts, scaled pointer arithmetic and
compound assignment, pointer difference, and pointer ordering comparisons. The
limitations below remain open unless noted there.

- No pointer arithmetic (`p + n`, `p[n]`, pointer difference), no `ptr<T>`/`ptr<U>`
  casts, no integer/pointer (`isize`/`usize`) casts, and no unchecked casts of any kind;
  any such expression is rejected by the current type checker or is not expressible in
  the grammar (superseded by ADR 0024 for the cast and arithmetic forms it lists;
  arrays, `p[n]` indexing, boolean/reference casts (floating-point casts added by
  ADR 0029; address-of a static field added by ADR 0030), and non-C-ABI pointee
  arithmetic remain unimplemented).
- No function-pointer types, variadic `@Extern` declarations, extern global variables or
  constants (extern data globals on static fields are added by ADR 0031), inline assembly,
  or `@Extern` annotations on types; no C struct/
  union layout, packing, alignment, or by-value aggregate FFI rules. Only scalar C ABI
  argument/return types and raw pointers are accepted.
- Raw pointers are unchecked boundary values: there is no lifetime, region, aliasing, or
  validity tracking for `ptr<T>`, no automatic null check on dereference (dereferencing
  null or a dangling pointer is undefined behavior at the native level). ADR 0032 rejects
  returning the direct address of a local variable (`return &local;`/`return &mut
  local;`), and ADR 0033 rejects returning a local address held in local variables,
  copies, casts, or pointer arithmetic; a pointer stored in a field, static field, or
  memory location may still be returned
  or stored and later dangle. The compiler does not prevent use-after-free or dangling
  raw pointers. Opaque `ptr<void>`/`ptr<const void>` pointers (ADR 0034) carry no size,
  alignment, or provenance and are rejected as dereference, indexing, and pointer
  arithmetic operands (`TGL-E2034`) until cast to a typed pointer.
- No ownership/drop/ARC interaction with FFI: C code receiving a pointer to a Tegal local
  has no type or lifetime metadata, and escaped references through raw-pointer operations
  disable automatic release/drop conservatively (see decision 5). A function that takes
  the address of a reference-typed local, or performs reference-typed indirect loads or
  stores, leaves explicit `heap` objects unfreed and leaks them in this slice; address-of
  on a primitive local does not trigger this treatment. `@Extern` methods cannot
  be `@NoHeap`, and calling one from `@NoHeap` code is rejected through the unsafe gate.
- External symbols are linked by symbol name only; there is no signature verification
  against the C object at link time. Conflicting `@Extern` signatures for the same symbol
  are caught only inside one MIR unit at backend declaration time.
- Pointer fields and pointers to class/reference types are accepted by the type checker
  and lower through the same pointer-width representation, but the documented and
  tested native FFI surface is scalar pointers and primitive locals.
- This slice is not a full memory-safety claim: safe code still relies on the static
  analysis subset, and `unsafe` code can violate pointer validity and C ABI contracts.

## Tests

- Parser tests and the golden `raw_pointers_and_extern` program cover `ptr<T>`,
  `ptr<const T>`, `&`/`&mut`, `*`, and `@Extern("symbol")` declaration parsing; the
  formatter round-trips the same forms.
- Type-checker tests cover pointer type restrictions (`TGL-E2005`), implicit
  `ptr<T>` → `ptr<const T>` conversion and rejected reverse conversion (`TGL-E2006`),
  unsafe gating of pointer operations and `@Extern` calls (`TGL-E2028`), read-only
  pointer writes, address-of restrictions, pointer printing/non-members (`TGL-E2034`,
  `TGL-E2007`), invalid `@Extern` declarations/signatures/symbols (`TGL-E2034`,
  `TGL-E2003`), HIR recording of `extern_symbol`, direct and indirect `@Extern` calls
  rejected from `@NoHeap` methods (`TGL-E2027`), and `&`/`&mut` obeying definite
  assignment, move, and borrow rules (`TGL-E2022`, `TGL-E2024`, `TGL-E2025`,
  `TGL-E2034`).
- MIR tests cover `AddressOfLocal`, `LoadIndirect`, `StoreIndirect`, and
  `MirCallee::External`/`MirUnit::externals`; backend tests cover imported extern
  declarations and pointer validation.
- The CLI integration test `build_links_and_runs_extern_c_functions_from_an_object_file`
  compiles a C helper with `clang`/`cc`/`gcc`, links it through `tegalc build --object`,
  runs the executable, and checks that pointer writes are visible to both C and Tegal
  (`42` printed twice); it is skipped when no native linker or C compiler is available.

## Consequences

- `unsafe` blocks and `@Unsafe` methods now gate real raw-pointer operations and
  `@Extern` C ABI calls instead of being pure markers; `TGL-E2028` reports violations.
- C interop works for scalar C functions and pointers to local primitive/reference
  values using `tegalc build --object <native-object>`, while compiler crates remain
  `#![forbid(unsafe_code)]` and the Rust side stays free of `unsafe`.
- The roadmap item stays partial/unchecked: pointer arithmetic, pointer/integer casts,
  function pointers, variadic declarations, extern data beyond ADR 0031 extern data
  globals, inline assembly, C layout
  rules, and pointer lifetime tracking beyond the ADR 0032/ADR 0033 returned-local-address
  rejections remain Phase 5/7 work, and no full memory-safety
  claim is made.
