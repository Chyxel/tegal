# Architecture Decision Records

Architecture Decision Records (ADRs) capture implementation and architecture
decisions that are narrower than the product decisions in
[`../DECISIONS.md`](../DECISIONS.md).

## Naming

ADRs are numbered sequentially in the form `NNNN-short-title.md`.

## Status values

- **Proposed** — under discussion; not binding.
- **Accepted** — implemented or actively being implemented.
- **Superseded** — replaced by a later ADR; link the replacement.

## Index

- [0001 — Rust workspace foundation](0001-rust-workspace-foundation.md)
- [0002 — Initial grammar subset](0002-initial-grammar-subset.md)
- [0003 — Formatter baseline, golden parser tests, and benchmark harness](0003-formatter-goldens-and-benchmarks.md)
- [0004 — Typed language core (Phase 2 subset)](0004-typed-language-core.md)
- [0005 — MIR, Cranelift code generation, and native linking (Phase 3 subset)](0005-mir-cranelift-codegen-and-linker.md)
- [0006 — Multi-file modules, imports, and visibility (Phase 3 exit gate)](0006-multi-file-modules.md)
- [0007 — Proposed ecosystem primitives (coverage-first, Phase 7; proposed)](0007-proposed-ecosystem-primitives.md)
- [0008 — Member visibility enforcement (Phase 4 access-control slice)](0008-member-visibility.md)
- [0009 — Struct and enum value-type grammar slice (Phase 2)](0009-struct-and-enum-value-types.md)
- [0010 — DWARF debug information and source mapping (Phase 3)](0010-dwarf-debug-information.md)
- [0011 — OOP object model, layout, dispatch, and runtime allocation (Phase 4)](0011-oop-object-model.md)
- [0012 — Initial memory-safety analysis (Phase 5 subset)](0012-initial-memory-safety-analysis.md)
- [0013 — Escape analysis and automatic stack placement (Phase 5)](0013-escape-analysis-and-stack-placement.md)
- [0014 — Defer Gresik to the end of the roadmap and implement it in Tegal](0014-defer-gresik-and-implement-in-tegal.md)
- [0015 — Explicit storage modifiers (`stack`, `heap`, `inline`) and escape enforcement](0015-explicit-storage-modifiers.md)
- [0016 — Deterministic deallocation for non-escaping explicit heap allocations](0016-deterministic-heap-deallocation.md)
- [0017 — Scope-exact deterministic destruction for non-escaping explicit heap locals](0017-scope-exact-heap-destruction.md)
- [0018 — Last-use borrow regions](0018-last-use-borrow-regions.md)
- [0019 — Whole-program no-heap inference](0019-whole-program-no-heap-inference.md)
- [0020 — Deterministic user-defined destructors (`drop()`)](0020-deterministic-destructors.md)
- [0021 — Explicit `shared`/`weak` local bindings (opt-in ARC subset)](0021-explicit-shared-weak-ownership.md)
- [0022 — Raw pointers and C ABI FFI (`ptr<T>`, `@Extern("symbol")`)](0022-raw-pointers-and-c-abi-ffi.md)
- [0023 — Abstract/interface no-heap inference](0023-abstract-interface-no-heap-inference.md)
- [0024 — Explicit `as` casts and raw-pointer arithmetic](0024-casts-and-pointer-arithmetic.md)
- [0025 — Raw-pointer indexing (`p[i]`)](0025-pointer-indexing.md)
- [0026 — Address-of a pointer index (`&p[i]` / `&mut p[i]`)](0026-address-of-pointer-index.md)
- [0027 — Address-of an instance field (`&obj.field` / `&mut obj.field`)](0027-address-of-field.md)
- [0028 — Address-of a dereference (`&*p` / `&mut *p`)](0028-address-of-dereference.md)
- [0029 — Explicit floating-point casts (`int`-family to/from `float`/`double`)](0029-explicit-floating-point-casts.md)
- [0030 – Address-of a static field (`&Type.field` / `&mut Type.field`)](0030-address-of-static-field.md)
- [0031 — Extern data globals (`@Extern("symbol")` static fields)](0031-extern-data-globals.md)
- [0032 — Reject returning the address of a local variable](0032-reject-returned-local-address.md)
- [0033 — Reject returning a local address held in a local variable](0033-reject-returned-local-address-through-locals.md)
- [0034 — Opaque void raw pointers (`ptr<void>` / `ptr<const void>`)](0034-void-raw-pointers.md)
- [0035 — Destructor receiver escape check for deterministic destruction](0035-destructor-receiver-escape.md)
- [0036 — Reject returning local addresses stored through fields and pointer stores](0036-local-address-taint-through-memory-stores.md)
- [0037 — Definition identity model (proposed)](0037-definition-identity-model.md)

ADR 0007 is a **proposed** scope record only; none of its ecosystem primitives is implemented,
mature, or audited. ADR 0008 is accepted and covers compile-time member visibility only; it
adds no runtime object support. ADR 0009 is accepted and covers the `struct`/`enum` grammar,
type-checking, and integer-ordinal enum lowering only; struct layout and runtime construction
remain unimplemented. ADR 0010 is accepted and covers DWARF 4 line-table and subprogram
DIEs for the Phase 3 code-generation subset only; variable/type debug information, unwind
tables, and PDB output remain unimplemented. ADR 0011 is accepted and covers the initial
Phase 4 OOP subset: classes, fields, constructors, single inheritance, interfaces, abstract
classes, static members, runtime allocation/null checks, and static/dynamic dispatch.
Generics, method overloading, arrays, structs at runtime, destruction/GC, and full memory-safety
verification remain unimplemented. ADR 0012 is accepted and covers the initial Phase 5 static
analysis subset (definite assignment, explicit move, lexical borrows, transitive
`@NoHeap` checks, and the `@Unsafe`/`unsafe` boundary gate); later ADRs 0013–0022 add
escape placement, deterministic release and destructors, explicit local
`shared`/`weak` bindings, and the initial raw-pointer/C ABI FFI subset, while full
lifetime/region inference, inline aggregate and static storage, and the remaining
raw-pointer/FFI rules remain unimplemented. ADR 0013 is accepted and
covers interprocedural parameter escape summaries and automatic stack placement of
non-escaping `new` objects in MIR and the Cranelift backend; ADR 0016/0017/0020 add
deterministic release and destructors for non-escaping allocations, and ADR 0021 adds
explicit local shared/weak bindings; inline aggregate/static storage and
interprocedural or field-sensitive region inference remain unimplemented. ADR 0014 records the deferral of Gresik to Phase 9 so it is implemented in
Tegal after self-hosting. ADR 0015 is accepted and adds explicit `stack`/`heap`/`inline`
storage modifiers on local `new` declarations with escape and repeat-execution rejection;
inline aggregate embedding and static object initialization remain unimplemented. ADR 0016
is accepted and adds deterministic `tegal_free` release before `return` for explicit
`heap` allocations that are defined once in the entry block and never escape. ADR 0017
extends that to scope-exact release at lexical scope exits (nested blocks, loops,
`return`, `break`, and `continue`) for explicit `heap` allocations confined to their
function and declaring scope; escaping allocations remain unreclaimed, while
deterministic user-defined destructors are added by ADR 0020. ADR 0018 is accepted and adds last-use borrow regions: a borrow stays
active only through the last statement of its declaring block that uses it, with loops
conservatively keeping the region live across the loop; interprocedural and
field-sensitive region inference remain unimplemented. ADR 0019 is accepted and adds
whole-program `@NoHeap` inference: unannotated allocation-free helpers (including recursive
cycles) are proven and accepted from `@NoHeap` bodies, while calls whose static or dynamic
dispatch closure may allocate remain rejected; abstract/interface inference is added by
ADR 0023, and separate-compilation summaries remain unimplemented. ADR 0020 is accepted and adds the
deterministic destructor protocol: classes may declare `void drop()` (invalid
declarations and direct calls are `TGL-E2031`), and lowering/escape analysis invoke the
derived-first destructor chain at lexical scope exits for non-escaping allocations before
any `tegal_free` release; field drop order, panic/unwind behavior, and escaping-object
destruction remain unimplemented. ADR 0021 is accepted and reconciles `AGENTS.md` rule 6
with an opt-in explicit ARC subset: `shared`/`weak` local bindings of non-nullable class
types emit explicit retain/release/downgrade/upgrade operations and non-atomic C runtime
counts at scope exit, while ordinary objects remain unaffected and never reference-counted;
shared fields/parameters/returns, destructors at zero strong count, cycle collection, and
thread-safe atomic ownership remain unimplemented. ADR 0022 is accepted and adds the
initial raw-pointer/C ABI FFI subset: `ptr<T>`/`ptr<const T>` types, `&`/`&mut`/`*`
operations gated by `unsafe`/`@Unsafe`, and bodyless static `@Extern("symbol")` C ABI
declarations linked through `tegalc build --object`; pointer arithmetic, pointer/integer
casts, function pointers, variadic declarations, extern data, inline assembly, C
layout/struct rules, and pointer lifetime tracking remain unimplemented. ADR 0023 is
accepted and extends whole-program `@NoHeap` inference to unannotated bodyless
abstract/interface declarations when at least one concrete implementation exists in the
unit and every effective concrete implementation is proven; zero-implementation
declarations remain unproven, inference stays proof-only (`HirFunction::is_no_heap`
unchanged), and separate-compilation summaries remain unimplemented. ADR 0024 is
accepted and extends the raw-pointer/FFI subset with `as` scalar casts (integer
narrowing/widening, and C ABI-compatible pointer casts between C ABI-compatible
pointees or to `isize`/`usize`), scaled raw-pointer arithmetic and compound assignment,
and pointer ordering comparisons (pointer forms gated by `unsafe`/`@Unsafe`);
boolean/reference casts (floating-point casts added by ADR 0029),
function pointers, variadic declarations, extern data, inline assembly, C
layout/struct rules, and pointer lifetime tracking remain unimplemented. ADR 0025 is
accepted and adds raw-pointer indexing `p[i]` (read, assignment target, and compound
assignment through the existing assignment paths; `unsafe`-gated, C ABI-compatible
pointees, non-integer indices rejected); ADR 0026 adds address-of a pointer index
(`&p[i]`/`&mut p[i]` as `ptr<const T>`/`ptr<T>` element addresses without a load or
store, `unsafe`-gated, `&mut` through `ptr<const T>` rejected); ADR 0027 adds address-of
an instance field (`&obj.field`/`&mut obj.field` as `ptr<const T>`/`ptr<T>` field
addresses without a load or store through a new `FieldAddress` MIR instruction,
`unsafe`-gated, `&mut` on `final` fields rejected, with static-field address-of added
by ADR 0030); ADR 0028
adds address-of a dereference (`&*p`/`&mut *p` yielding the pointer value itself as
`ptr<const T>`/`ptr<T>` with no load or store and no new MIR instructions, `unsafe`-gated,
`&mut` through `ptr<const T>` and non-pointer dereference operands rejected); ADR 0029
adds explicit floating-point casts between the integer family and `float`/`double` and
between `float` and `double` in safe code (float-to-integer casts truncate toward zero
and saturate; pointer-to-float, float-to-pointer, boolean, and reference casts remain
rejected); ADR 0030 adds address-of a static field (`&Type.field`/`&mut Type.field`
yielding the static field's global slot address as `ptr<const T>`/`ptr<T>` through a
new `GlobalAddress` MIR instruction with no load or store, `unsafe`-gated, `&mut` on
`final` static fields rejected `TGL-E2008`); ADR 0031 adds extern data globals
(`@Extern("symbol")` static class fields with C ABI-compatible scalar/pointer types
declared as imported C data symbols through `MirGlobal::extern_symbol` and
`Linkage::Import`, read, written, and addressed through the existing static-field
global path, `unsafe`-gated, `final` writes and `&mut` rejected `TGL-E2008`, invalid
declarations rejected `TGL-E2034`); ADR 0032 rejects returning the direct address of a
local variable (`&local`/`&mut local`, including parameters and a value cast of the
address) with `TGL-E2034` even inside `unsafe`; ADR 0033 extends that rejection to a
local address held in local variables, copies, casts, and pointer arithmetic with a
flow-insensitive taint that never clears on reassignment and does not cross function
calls; ADR 0036 extends that taint through field, static/external-global, dereference,
and pointer-index stores with a per-`FieldId` set and a per-unit indirect flag; ADR 0034 adds opaque C `void *` raw
pointers (`ptr<void>`/`ptr<const void>` copyable, comparable, castable, and C
ABI-compatible; dereference, address-of a dereference, indexing, address-of an index,
and pointer arithmetic rejected `TGL-E2034` until cast to a typed pointer); arrays,
function pointers, variadics, inline assembly, C layout rules, and pointer lifetime
tracking beyond these returned-local-address rejections remain unimplemented.

## Phase 7 tooling ADRs

- [0042 — Versioned JSON diagnostics report for `tegalc check`](0042-versioned-json-diagnostics-report.md)
