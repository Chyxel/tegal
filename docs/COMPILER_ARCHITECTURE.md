<p align="center">
  <img src="../resources/assets/icons/svg/tegal-ikon.svg" alt="Tegal" width="40" height="40">
</p>

# Tegal Compiler Architecture

## 1. Goals

- Rust implementation first.
- Backend-independent frontend.
- Native code generation.
- Safe semantic analysis before code generation.
- Definition-granularity incremental compilation where valid.
- Parallel compilation with deterministic results.
- Eventual Tegal self-hosting.

## 2. Proposed workspace

```text
tegal/
├── Cargo.toml
├── rust-toolchain.toml
├── crates/
│   ├── tegalc/
│   ├── tegal-driver/
│   ├── tegal-source/
│   ├── tegal-lexer/
│   ├── tegal-parser/
│   ├── tegal-ast/
│   ├── tegal-resolver/
│   ├── tegal-hir/
│   ├── tegal-typeck/
│   ├── tegal-ownership/
│   ├── tegal-borrowck/
│   ├── tegal-mir/
│   ├── tegal-ir/
│   ├── tegal-incremental/
│   ├── tegal-codegen-cranelift/
│   ├── tegal-codegen-llvm/
│   ├── tegal-linker/
│   ├── tegal-diagnostics/
│   ├── tegal-metadata/
│   ├── tegal-lsp/
│   └── tegal-test/
├── tools/
│   └── gresik/
├── runtime/
├── std/
├── tests/
└── docs/
```

Crates should be introduced when they have a real boundary; do not create empty crates merely
to match this diagram. Several names above are aspirational (`tegal-driver`, `tegal-resolver`,
`tegal-ownership`, `tegal-borrowck`, `tegal-ir`, `tegal-incremental`, `tegal-codegen-llvm`,
`tegal-metadata`, `tegal-lsp`, `tegal-test`, and `tools/gresik`); the native backend crate
actually implemented in Phase 3 is `tegal-backend-cranelift`, and the formatter and benchmark
crates are `tegal-fmt` and `tegal-bench` (see §2.1). Gresik is deferred to Phase 9 and will
be implemented in Tegal instead of as a Rust crate under `tools/` (ADR 0014).

### 2.1 Current implementation

The workspace contains only crates with implemented content so far:

- Phase 0: `tegalc`, `tegal-source`, `tegal-diagnostics`, `tegal-bench` (ADR
  `docs/adr/0001-rust-workspace-foundation.md`, ADR
  `docs/adr/0003-formatter-goldens-and-benchmarks.md`).
- Phase 1 frontend subset: `tegal-lexer`, `tegal-ast`, `tegal-parser`, `tegal-fmt` (ADR
  `docs/adr/0002-initial-grammar-subset.md`, ADR
  `docs/adr/0003-formatter-goldens-and-benchmarks.md`).
- Phase 2 typed core subset: `tegal-hir`, `tegal-typeck` (ADR
  `docs/adr/0004-typed-language-core.md`).
- Phase 3 partial native backend subset: `tegal-mir`, `tegal-backend-cranelift`,
  `tegal-linker`, and `runtime/tegal_runtime.c` (ADR
  `docs/adr/0005-mir-cranelift-codegen-and-linker.md`, ADR
  `docs/adr/0006-multi-file-modules.md`, ADR `docs/adr/0010-dwarf-debug-information.md`).
- Phase 4 OOP subset: `tegal-hir`, `tegal-typeck`, `tegal-mir`,
  `tegal-backend-cranelift`, and `runtime/tegal_runtime.c` gain the initial object model
  (ADR `docs/adr/0008-member-visibility.md`, ADR `docs/adr/0011-oop-object-model.md`).
- Phase 6 partial subset: `tegal-hir::identity` and `tegal-incremental` content hashes
  (ADR `docs/adr/0037-definition-identity-model.md`, proposed ADR
  `docs/adr/0038-stable-content-hashing.md`); not yet used by `tegalc`.
- Phase 5 static memory-safety subset: `tegal-typeck` enforces `@Unsafe` method
  contracts and the `unsafe { ... }` call boundary, while `tegal-typeck::safety` checks
  definite assignment, explicit `move`, lexical `borrow`/`borrow mut`, and `@NoHeap`
  contracts (concrete methods and abstract/interface declarations), including
  whole-program inference over concrete helpers and unannotated abstract/interface
  declarations with proven effective concrete implementations, over typed HIR
  (ADR `docs/adr/0012-initial-memory-safety-analysis.md`,
  ADR `docs/adr/0019-whole-program-no-heap-inference.md`,
  ADR `docs/adr/0023-abstract-interface-no-heap-inference.md`); `tegal-mir::escape` adds
  interprocedural parameter escape summaries and selects frame stack storage for
  non-escaping `NewObject` instructions (ADR
  `docs/adr/0013-escape-analysis-and-stack-placement.md`), and the Cranelift backend emits
  those as zero-initialized stack slots without an allocator call. Raw-pointer types and
  C ABI FFI declarations (ADR `docs/adr/0022-raw-pointers-and-c-abi-ffi.md`, extended by
  ADR `docs/adr/0024-casts-and-pointer-arithmetic.md`,
  ADR `docs/adr/0025-pointer-indexing.md`,
  ADR `docs/adr/0026-address-of-pointer-index.md`,
  ADR `docs/adr/0027-address-of-field.md`,
  ADR `docs/adr/0028-address-of-dereference.md`,
  ADR `docs/adr/0029-explicit-floating-point-casts.md`,
  ADR `docs/adr/0030-address-of-static-field.md`,
  ADR `docs/adr/0031-extern-data-globals.md`,
  ADR `docs/adr/0032-reject-returned-local-address.md`,
  ADR `docs/adr/0033-reject-returned-local-address-through-locals.md`,
  ADR `docs/adr/0034-void-raw-pointers.md`,
  ADR `docs/adr/0035-destructor-receiver-escape.md`, and
  ADR `docs/adr/0036-local-address-taint-through-memory-stores.md`) are checked
  in `tegal-typeck` (`ptr<T>`/`ptr<const T>` with opaque `ptr<void>`/`ptr<const void>`,
  `&`/`&mut`/`*`, `p[i]` indexing,
  address-of a pointer index, address-of an instance field, address-of a
  dereference, address-of a static field, extern data globals, numeric `as` casts
  (including floating-point casts), and pointer arithmetic under the `unsafe` gate,
  `@Extern("symbol")` signature/symbol rules, and the direct, through-local, and
  store-propagated returned-local-address rejections), lowered to pointer MIR instructions,
  `MirUnit::externals`, and `MirGlobal` extern data symbols with conservative escape
  handling, declared as imported C ABI functions/data in Cranelift (address-taken
  locals use stack slots), and linked from native
  objects passed through `LinkOptions::extra_objects` / `tegalc build --object`.

The pipeline currently covers source loading, lexing, parsing, AST construction, canonical
formatting, structural AST dumping, whole-program name resolution across one or more
source modules (imports, same-package lookup, type visibility per ADR 0006, and member
visibility per ADR 0008; `struct`/`enum` declarations and integer-ordinal enum
values per ADR 0009), type checking, lowering to typed HIR and static memory-safety
analysis (Phase 5 subset per ADR 0012, ADR 0019, ADR 0022, ADR 0023, ADR 0024, ADR 0025, ADR 0026, ADR 0027, ADR 0028, ADR 0029, ADR 0030, ADR 0031, ADR 0032, ADR 0033, ADR 0034, ADR 0035, ADR 0036), lowering to backend-neutral MIR plus
escape analysis and automatic stack placement (Phase 5 per ADR 0013), Cranelift
object-file code generation for the implemented Phase 3/Phase 4 subset (including the
initial OOP object model per ADR 0011 and imported `@Extern` C ABI declarations per
ADR 0022), native linking with a system C compiler driver, a minimal C runtime, and
optional extra native object files (`--object`), optional DWARF 4 line-table and
function debug information for that subset (ADR 0010), and
lexical/syntax/semantic/code-generation diagnostics.
Lifetime/region inference beyond last-use borrow regions, reclamation of escaping heap
objects, runtime ownership/borrow operations, the LLVM
backend, optimization passes, incremental compilation, local-variable/type debug
information, arrays/structs at runtime, the remaining raw-pointer/FFI rules (function
pointers, variadics, extern data beyond C ABI-compatible scalar/pointer static fields,
inline assembly, C layout, and pointer lifetime tracking beyond the direct and
through-local returned-local-address rejections),
and the standard library are not yet
implemented (the Phase 5 subset covers definite assignment, explicit move, lexical
borrows with last-use regions, the `@Unsafe`/`unsafe` boundary gate, `@NoHeap` including
whole-program inference over concrete helpers and unannotated abstract/interface
declarations with proven effective concrete implementations, stack placement of
non-escaping allocations, explicit `stack`/`heap`/`inline` storage modifiers,
deterministic `tegal_free` deallocation of non-escaping explicit `heap` locals at scope
exits, the `drop()` destructor protocol for non-escaping allocations, explicit
`shared`/`weak` local bindings, and the initial raw-pointer/C ABI FFI subset,
including pointer casts, pointer arithmetic, pointer indexing, address-of a pointer
index, address-of an instance field, address-of a dereference, address-of a static
field, extern data globals, opaque `ptr<void>` raw pointers, and explicit
floating-point casts, plus the direct, through-local, and store-propagated
returned-local-address rejections and the destructor receiver escape check;
ADR 0012, ADR 0013, ADR 0015, ADR 0016, ADR 0017, ADR 0018, ADR 0019, ADR 0020,
ADR 0021, ADR 0022, ADR 0023, ADR 0024, ADR 0025, ADR 0026, ADR 0027, ADR 0028,
ADR 0029, ADR 0030, ADR 0031, ADR 0032, ADR 0033, ADR 0034, ADR 0035, ADR 0036). The remaining crates
are introduced as later roadmap phases reach them. Phase 7 ecosystem primitives
(`docs/LANGUAGE_SPEC.md` §15, `docs/ROADMAP.md`) are **proposed / planned** coverage-first
scope: no crate, runtime hook, MIR construct, or standard-library module exists for them
yet.

## 3. Pipeline

1. Source loading and span tracking.
2. Lexing.
3. Parsing to AST.
4. Name and module resolution.
5. Lowering to HIR.
6. Type checking and generic constraint solving.
7. Ownership, initialization, and borrow checking.
8. Lowering to MIR.
9. Optimization and layout decisions.
10. Backend code generation.
11. Object emission and linking.

## 4. Core data structures

Use typed IDs and stable source spans:

```rust
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct FileId(u32);

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct DefinitionId {
    pub module: ModuleId,
    pub local: u32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct ModuleId(u32);

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct SourceSpan {
    pub file: FileId,
    pub start: u32,
    pub end: u32,
}
```

IDs and serialized forms need versioning and collision-safe identity rules.

## 5. Backend abstraction

```rust
pub trait CodegenBackend {
    type Module;

    fn compile_module(
        &self,
        module: &MirModule,
        options: &CodegenOptions,
    ) -> Result<ObjectArtifact, CodegenError>;
}
```

The actual trait may evolve. Frontend crates must not depend on Cranelift or LLVM types.

Phase 3 implements concrete entry points, `tegal_backend_cranelift::emit_object(&MirUnit)` and
`tegal_backend_cranelift::emit_object_with_debug(&MirUnit, &SourceMap)` (DWARF 4 line tables and
subprogram DIEs; ADR 0010), rather than this trait. Introducing a backend-abstraction trait remains a target design and
must keep Cranelift/LLVM types out of `tegal-mir` and earlier crates.

## 6. Development and release backends

- Cranelift: fast development code generation and rapid iteration.
- LLVM: optimized release code generation and advanced optimization.

Both backends must implement the same supported language semantics and ABI. A feature matrix
must identify temporary backend limitations.

## 7. Incremental compilation

Use a query-oriented dependency graph. Candidate queries:

- `parse_file(file)`
- `resolve_module(module)`
- `type_check_definition(definition)`
- `check_ownership(definition)`
- `lower_definition(definition)`
- `codegen_definition(definition)`

Definition identity should be stable across harmless source edits where possible. Cache keys
must include compiler/schema versions, target, flags, relevant source, semantic dependencies,
and backend settings.

Distinguish:
- Body dependency: caller needs implementation details.
- Signature dependency: caller needs public type/API facts.
- Layout dependency: caller depends on object representation.
- Inline/generic dependency: caller may depend on instantiated body.

A body-only change should not invalidate callers that depend only on a stable signature.
A signature or layout change must invalidate affected dependents.

Parallelize independent queries with a scheduler (Rayon is a candidate), but ensure deterministic
diagnostics, outputs, and cache commits.

## 8. Ownership and MIR

Ownership analysis should produce explicit operations in MIR:
- Initialize.
- Move.
- Shared borrow.
- Exclusive borrow.
- End borrow.
- Allocate.
- Drop.
- ARC retain/release.
- Weak upgrade/downgrade.

The borrow checker must be control-flow aware. Do not implement ownership as a collection of
local syntax checks.

Phase 5 status: deterministic destruction emits `DropObject`/`FreeObject` markers
(ADR 0016, ADR 0017, ADR 0020), and explicit local `shared`/`weak` bindings emit
`NewSharedObject`, `RetainShared`, `WeakDowngrade`, `WeakUpgrade`, and
`ReleaseObject { Shared | Weak }` (ADR 0021). Raw-pointer operations lower to
`AddressOfLocal`, `LoadIndirect`, and `StoreIndirect`, and `@Extern` calls to
`MirCallee::External` with declarations in `MirUnit::externals` (ADR 0022). `move` and
`borrow`/`borrow mut` remain
static-only operations lowered as ordinary reference copies; Initialize/Move/Borrow/
EndBorrow MIR instructions and interprocedural region inference are not implemented.

## 9. Runtime and ABI

No VM is present. A minimal runtime may provide allocator hooks, ARC support, panic/termination,
platform functions, and concurrency primitives. Freestanding targets may omit runtime components
when the program does not require them.

Define object layout, calling convention, symbol mangling, exception/panic behavior, and FFI ABI
before promising binary compatibility.

Current Phase 3 status (`docs/adr/0005-mir-cranelift-codegen-and-linker.md`): a minimal C
runtime at `runtime/tegal_runtime.c` provides the `tegal_print_*` helpers and
`tegal_runtime_init`, embedded into `tegal-linker` and compiled by a system C compiler
driver. The initial subset ABI maps primitives to fixed-width machine types, strings to
NUL-terminated UTF-8 pointers, and exports a C-ABI `main` wrapper returning `0`. It is a
runtime boundary, not a verified no-heap or memory-safe layer, and final object layout,
symbol mangling, panic behavior, and FFI rules remain open.

Phase 4 object-model status (`docs/adr/0011-oop-object-model.md`): objects are pointer
values with an 8-byte type-id header at offset 0 and 8-byte field slots laid out
base-class first (`8 + 8 * index`); references use `MirType::Reference`. Instance methods
and constructors have an implicit first `this` parameter and are emitted as ordinary
functions with deterministic `tegal_fn_<id>` symbols; static fields are module-local
8-byte globals (`tegal_global_<index>`). Dynamic dispatch uses generated compare/branch
dispatcher functions keyed by declared receiver type and method instead of virtual
tables. The runtime adds `tegal_alloc` (calloc-based, zero-initialized, never freed for
escaping objects), `tegal_free` (deterministic release emitted at lexical scope exits for
non-escaping explicit `heap` locals; ADR 0016, ADR 0017), and `tegal_null_check` (writes
`tegal runtime error: null reference` to stderr and exits with status 1). There is no
GC or implicit reference counting; explicit `shared`/`weak` local bindings use the
isolated `tegal_shared_new` / `tegal_shared_retain` / `tegal_shared_release` /
`tegal_weak_new` / `tegal_weak_release` / `tegal_weak_upgrade` helpers with non-atomic
`int64` counts in a `[strong][weak][payload]` block (ADR 0021), and ordinary objects
never use them. `DropObject` lowers to a direct call of the derived-first
`drop()` destructor chain at scope exit for non-escaping allocations (ADR 0020); Phase 5
owns ownership semantics
and memory safety. Its static analysis subset (ADR 0012) does not change this runtime
boundary, escape analysis (ADR 0013) emits a frame stack slot instead of a `tegal_alloc`
call for `new` objects that cannot outlive their frame, and explicit storage modifiers
(ADR 0015) pin storage or reject escaping frame allocations.

Phase 5 raw-pointer/FFI status (`docs/adr/0022-raw-pointers-and-c-abi-ffi.md`):
`ptr<T>` and `ptr<const T>` erase to pointer-width `MirType::Pointer` values. Locals
whose address is taken are pre-scanned from `AddressOfLocal` and stored in explicit
stack slots (8 bytes on the supported 64-bit hosts) accessed with `stack_load`/
`stack_store` and addressed with `stack_addr`; other locals remain Cranelift SSA
variables. `LoadIndirect`/`StoreIndirect` emit Cranelift `load`/`store`, and pointer
comparisons use integer comparisons (pointer ordering uses unsigned integer
comparisons; ADR 0024). `@Extern("symbol")` methods are declared as imported
symbols (`Linkage::Import`) with a signature from `ObjectModule::make_signature()` (the
target's default C ABI calling convention); identical repeated declarations share one
imported symbol and conflicting signatures are rejected as a backend error.
`tegalc build --object <PATH>` passes extra precompiled native object files to the
system C compiler driver alongside the generated object and runtime. ADR 0024 adds
explicit `as` casts through `MirInstruction::Cast` (extended scalar conversions in the
backend), pointer arithmetic through scaled offset multiplication and pointer-typed
`Binary` add/subtract, pointer difference through pointer subtraction into `isize` with
signed division by the element size, and unsigned pointer comparisons. ADR 0025 lowers
`p[i]` indexing to the same scaled offset multiplication and pointer-typed `Binary` add
plus `LoadIndirect`/`StoreIndirect`, with no new MIR instructions. ADR 0026 lowers
`&p[i]`/`&mut p[i]` to the scaled offset addition only, with no indirect access and no
new MIR instructions. ADR 0027 adds `MirInstruction::FieldAddress`, which emits the
`CheckNonNull` of the receiver followed by the field layout offset added to the object
reference (`iadd` with an `iconst` delta in Cranelift) into a pointer local, with no
field load or store. ADR 0028 lowers `&*p`/`&mut *p` to the evaluation of the pointer
operand itself (a local copy), with no indirect access, no new MIR instructions, and no
backend change. ADR 0029 extends `MirInstruction::Cast` to floating-point casts: the
backend `cast_value` adds `fdemote` for `double` to `float` and the saturating
`fcvt_to_sint_sat`/`fcvt_to_uint_sat` conversions for floating point to signed and
unsigned integers, alongside the existing integer-to-float and `fpromote` paths, with
no new MIR instructions or runtime helpers. ADR 0030 adds `MirInstruction::GlobalAddress`,
which resolves the static field's `MirGlobalId` to its data symbol with
`symbol_value` (the same addressing as `LoadGlobal`/`StoreGlobal`) into a pointer local,
with no load, store, or runtime helper. ADR 0031 adds `MirGlobal::extern_symbol`:
extern static fields lower through the same `LoadGlobal`/`StoreGlobal`/`GlobalAddress`
instructions over the imported C symbol, and the backend declares them with
`Linkage::Import` without defining storage. ADR 0032 rejects returning the direct
address of a local variable (`&local`/`&mut local`, optionally cast) with `TGL-E2034`
in type checking only, with no MIR or backend change. ADR 0033 extends that
rejection to a local address held in local variables, copies, casts, pointer
arithmetic, and address-of a dereference or index over such a pointer, tracked with a
flow-insensitive per-function taint in type checking only, with no MIR or backend
change. ADR 0034 accepts opaque `ptr<void>`/`ptr<const void>` raw pointers in type
checking only (copyable, comparable, castable, and C ABI-compatible; dereference,
address-of dereference, indexing, address-of index, and pointer arithmetic rejected
until cast), with no MIR or backend change. ADR 0036 extends the returned-local-address
taint through field, static-field, extern-global, dereference, and pointer-index
stores in type checking only (`local_address_fields: HashSet<FieldId>` and a per-unit
`local_address_indirect` flag, both flow-insensitive and never clearing), with no MIR,
backend, or runtime change. Function
pointers, variadic declarations, extern data beyond C ABI-compatible scalar/pointer
static fields, inline assembly, C layout/struct ABI
rules, boolean/reference casts, array types, and pointer lifetime tracking beyond those
returned-local-address rejections remain
unimplemented; escape
handling is conservative, so reference-typed address-of or indirect operations keep
reference allocations on the heap and suppress `FreeObject`/`DropObject`, which can leak
explicit `heap` objects in that function. Final
object layout, symbol mangling, calling convention, and panic behavior remain open.

Module model (`docs/adr/0006-multi-file-modules.md`): each source file passed to a
`tegalc` command is a module. `tegal-hir` records modules (`HirModule`) and the declaring
module of every type; `tegal-typeck::check_program` checks all modules together. Type
identity is `<package>.<Name>`, simple names resolve through local declarations, explicit
imports, and the same package, and non-public types are rejected across modules with
`TGL-E2018`. There is no source-path-based import discovery yet; Gresik will supply
source sets in Phase 9.

Proposed ecosystem architecture (not implemented): layout/allocator control would carry
explicit layout and allocation information into HIR/MIR; OS/hardware interop beyond the
ADR 0022 C ABI FFI subset (raw sockets/`pcap`/TUN-TAP and GPU/OS bindings) would live
behind explicit `unsafe` boundaries; event loops,
time/backpressure, and SIMD/BLAS/GPU hooks would become runtime/backend interfaces. None of
this is designed into MIR or the Cranelift backend yet, and adding it must preserve the
no-GC, no-implicit-reference-counting, and `@NoHeap` rules.

## 10. Testing

- Lexer/parser golden tests (`crates/tegal-parser/tests/golden/`; `UPDATE_GOLDEN=1`
  regenerates expectations for intentional changes).
- Type-check pass/fail tests.
- Ownership and borrow-check pass/fail tests.
- MIR lowering and dump tests (`crates/tegal-mir/tests/mir.rs`).
- Backend validation and object symbol tests (`crates/tegal-backend-cranelift/tests/backend.rs`).
- Linker driver tests (`crates/tegal-linker/tests/linker.rs`).
- Backend differential tests.
- End-to-end native execution tests (`crates/tegalc/tests/cli.rs`; link and execution
  tests skip when no C compiler driver is available).
- Incremental invalidation tests.
- Reproducible build tests.
- Fuzzing for parser and metadata readers.
- Proposed ecosystem primitives (`docs/LANGUAGE_SPEC.md` §15) have no implementation or tests
  yet; each sub-track must add positive/negative tests and an ADR before its items leave
  proposed/planned status.
