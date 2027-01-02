<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="../resources/assets/icons/svg/tegal-logo-latar-gelap.svg">
    <source media="(prefers-color-scheme: light)" srcset="../resources/assets/icons/svg/tegal-logo-latar-terang.svg">
    <img src="../resources/assets/icons/svg/tegal-logo-latar-terang.svg" alt="Tegal" height="56">
  </picture>
  &nbsp;&nbsp;
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="../resources/assets/icons/svg/gresik-logo-latar-gelap.svg">
    <source media="(prefers-color-scheme: light)" srcset="../resources/assets/icons/svg/gresik-logo-latar-terang.svg">
    <img src="../resources/assets/icons/svg/gresik-logo-latar-terang.svg" alt="Gresik" height="56">
  </picture>
</p>

# Tegal and Gresik Roadmap

**Status:** Proposed sequence; milestones are gates, not calendar promises. Phase 0 is
complete, Phase 1 is implemented for the initial grammar subset, Phase 2 is implemented
for the initial typed subset (ADR 0004, ADR 0009), and Phase 3 is implemented for the
initial native code-generation subset with multi-file builds (ADR 0005, ADR 0006). Phase 4
implements an initial OOP subset (ADR 0008, ADR 0011), and Phase 5 implements an initial
static memory-safety analysis subset with the `@Unsafe`/`unsafe` boundary gate (ADR 0012),
last-use borrow regions (ADR 0018), escape analysis and automatic stack placement for
frame-confined allocations (ADR 0013), explicit `stack`/`heap`/`inline` storage modifiers
(ADR 0015), deterministic deallocation of non-escaping explicit `heap` locals
(ADR 0016, ADR 0017), explicit casts and pointer arithmetic (ADR 0024), pointer indexing
(ADR 0025), address-of a pointer index (ADR 0026), address-of an instance field
(ADR 0027), address-of a dereference (ADR 0028), explicit floating-point casts
(ADR 0029), address-of a static field (ADR 0030), extern data globals (ADR 0031),
rejection of directly returned local addresses (ADR 0032), rejection of local
addresses returned through local variables (ADR 0033), opaque `ptr<void>` raw pointers
(ADR 0034), the destructor receiver (`this`) escape check (ADR 0035), rejection of
local addresses returned after memory stores (ADR 0036), and the initial raw-pointer and C ABI
FFI subset (ADR 0022). Phase 6 has initial building blocks only (ADR 0037, and proposed
ADR 0038–0040). The rest of Phases 5 and 6, Phases 7–8, and Phase 9 (Gresik) have no
implementation yet. Gresik was originally sequenced as Phase 6 immediately after memory safety; it is
deferred to the end of the roadmap (Phase 9, after self-hosting) so it can be implemented
in Tegal itself instead of depending on a Rust bootstrap implementation (ADR 0014).
Phase 7's ecosystem primitives are **proposed / planned** coverage-first scope: not
implemented, not mature, and not audited. This file is the canonical roadmap; there is no
separate root `ROADMAP.md`.

## Phase 0 — Design and repository foundation

- [x] Approve language identity and file extensions.
- [x] Freeze initial grammar subset (ADR 0002; the full language grammar remains open).
- [x] Define source spans, diagnostics, and stable IDs.
- [x] Create Rust workspace and CI.
- [x] Add architecture decision records.
- [x] Establish benchmark harness (ADR 0003, results in `docs/BENCHMARKS.md`).

**Exit gate:** repository builds, tests, formats, and publishes a documented compiler skeleton.

## Phase 1 — Frontend

Implemented for the initial grammar subset in ADR 0002:

- [x] Lexer for `.tgl` (initial lexical subset).
- [x] Parser for packages, imports, declarations, expressions, and statements (initial
  subset).
- [x] AST with source spans.
- [x] Error recovery.
- [x] Pretty-printer/formatter baseline (`tegalc fmt`, ADR 0003; comments are not preserved
  and line wrapping is not implemented).
- [x] Golden parser tests (`crates/tegal-parser/tests/golden/`, ADR 0003).

**Exit gate:** valid source parses; invalid source produces stable diagnostics.

## Phase 2 - Typed language core

Implemented for the initial typed subset in ADR 0004, with `struct`/`enum` declarations
and integer-ordinal enums added by ADR 0009:

- [x] Primitive types and literals.
- [x] Local variables and type inference.
- [x] Functions and calls (intra-unit methods, constructors, `print`/`println` builtins).
- [x] Control flow (`if`/`else`, `while`, `return`, `break`, `continue`).
- [x] Name and module resolution (initial cross-file modules, imports, and type
  visibility; ADR 0006).
- [x] Type checker.
- [x] Basic enums/struct-like value types (grammar, type checking, and enum ordinals only;
  struct layout/construction is still open; ADR 0009).
- [x] Typed HIR (`tegal-hir`, `tegalc hir`).

**Exit gate:** compile-time type errors are detected without code generation.

## Phase 3 — First native executable

Implemented for the initial code-generation subset in ADR 0005 and ADR 0006:

- [x] Define Tegal ABI and entry point (initial subset; object layout and final ABI are
  still open).
- [x] Define backend-neutral MIR subset (`tegal-mir`, `tegalc mir`).
- [x] Cranelift backend (`tegal-backend-cranelift`).
- [x] Object file emission.
- [x] Native linker integration (`tegal-linker`, system C compiler driver).
- [x] Debug symbols and source mapping (DWARF 4 line table and subprogram DIEs for
the initial subset; ADR 0010; no local-variable, type, or PDB information yet).
- [x] Hello World and arithmetic integration tests.
- [x] Multi-file builds (`tegalc build <FILE>...`; ADR 0006).

**Exit gate:** a multi-file Tegal program builds and runs as a native executable with no VM or GC.

## Phase 4 — OOP

Implemented for the initial OOP subset in ADR 0008 and ADR 0011 (exit gate met for that
subset; generics, nested types, method/constructor overloading, arrays, runtime structs,
enum payloads, exceptions, and GC/reference counting remain unimplemented; user-defined
destructors are covered by the Phase 5 `drop()` protocol, ADR 0020):

- [x] Classes and object layout (8-byte type-id header plus 8-byte field slots; no arrays
  or structs in objects yet; ADR 0011).
- [x] Fields and constructors (synthetic default constructors, `super(...)`, field
  initializers; overloading is unsupported).
- [x] Methods and access control (member-level visibility enforced; `protected` also
  covers subclasses in any module; ADR 0008 amended by ADR 0011).
- [x] Static members (constant-only static initializers; no runtime `<clinit>`).
- [x] Single inheritance (`extends`, `super.member`, `abstract`/`final` rules).
- [x] Interfaces and abstract classes (implementation completeness checks; no interface
  default/static methods).
- [x] Static and dynamic dispatch (direct calls plus generated compare/branch dispatchers;
  no virtual tables yet).
- [x] Object layout and ABI tests (type-checking, MIR, backend symbol, and native
  execution tests, including cross-module programs and null-reference termination).

**Exit gate:** documented OOP subset works across modules and native linking.

## Phase 5 — Memory safety

Initial static analysis subset and `@Unsafe`/`unsafe` boundary gate implemented in
ADR 0012, last-use borrow regions in ADR 0018, whole-program `@NoHeap` inference in
ADR 0019 with abstract/interface inference in ADR 0023, escape analysis with stack placement implemented in ADR 0013, explicit local
storage modifiers implemented in ADR 0015, deterministic deallocation of non-escaping
explicit `heap` locals implemented in ADR 0016 with scope-exact destruction in ADR 0017,
the deterministic `drop()` destructor protocol in ADR 0020, explicit `shared`/`weak`
local bindings with opt-in ARC in ADR 0021, and the initial raw-pointer/C ABI FFI
subset in ADR 0022, extended with casts and pointer arithmetic in ADR 0024, pointer
indexing in ADR 0025, address-of a pointer index in ADR 0026, address-of an instance
field in ADR 0027, address-of a dereference in ADR 0028, explicit floating-point
casts in ADR 0029, address-of a static field in ADR 0030, extern data globals in
ADR 0031, rejection of directly returned local addresses in ADR 0032, rejection of
local addresses returned through local variables in ADR 0033, opaque `ptr<void>`
raw pointers in ADR 0034, the destructor receiver (`this`) escape check in
ADR 0035, and store-propagated returned-local-address rejection in ADR 0036 (partially
complete: the
exit gate is not yet met; full lifetime/region inference beyond last-use borrow regions,
reclamation of escaping heap objects, inline aggregate embedding and static object
storage, complete ARC/weak coverage (fields, parameters, returns, destructor-at-zero, and
thread-safe variants), and the remaining raw-pointer/FFI rules beyond
ADR 0022/ADR 0024/ADR 0025/ADR 0026/ADR 0027/ADR 0028/ADR 0029/ADR 0030/ADR 0031/ADR 0032/ADR 0033/ADR 0034/ADR 0035/ADR 0036 remain unimplemented):

- [x] Initialization and definite-assignment analysis (locals with an explicit type may be
  declared without an initializer and are tracked to definite assignment across branches
  and loops; `TGL-E2022`).
- [x] Ownership model and move semantics (explicit `move` on a local invalidates the source
  until reassignment; implicit moves and destruction are not implemented; `TGL-E2023`,
  `TGL-E2024`).
- [x] Shared and exclusive borrow checking (`borrow`/`borrow mut` bindings of local
  class/interface values; overlapping or conflicting use is rejected; field splitting and
  reborrowing are not implemented; `TGL-E2025`, `TGL-E2026`; last-use borrow regions in
  ADR 0018).
- [ ] Lifetime/region inference (partial: borrow regions are inferred from last use at
  statement granularity within the declaring block, and a loop that uses a borrow keeps
  the region live across the loop; interprocedural, field-sensitive, explicit-annotation
  regions, field splitting, and runtime borrow tracking are not implemented; ADR 0018).
- [x] Escape analysis and stack placement (interprocedural parameter escape summaries to a
  fixed point over the unit; `NewObject` in a non-cyclic block whose reference cannot
  escape is emitted as a zero-initialized frame slot instead of a `tegal_alloc` call;
  escaping, returned, escaping-argument, and loop-allocated objects stay on the heap;
  region inference and partial escape are not implemented; ADR 0013).
- [ ] Heap allocation and deterministic destruction (partial: non-escaping explicit
  `heap` locals are released through `tegal_free` at their lexical scope exit,
  including nested blocks, loops, `return`, `break`, and `continue` (ADR 0016,
  ADR 0017); classes may declare `void drop()`, and non-escaping allocations run the
  derived-first destructor chain at scope exit before any release (ADR 0020;
  `TGL-E2031`), with the destructor receiver escape check in ADR 0035; escaping heap
  objects and automatic heap placements that escape are
  still never freed, and field drop order, panic/unwind behavior, and partial
  initialization cleanup remain unimplemented).
- [ ] Inline and static storage (partial: explicit `stack`/`heap`/`inline` local storage
  modifiers are implemented with escape and repeat-execution rejection in ADR 0015;
  `inline` uses a zero-initialized frame slot with no field embedding, and static object
  initialization/order remains unimplemented; `TGL-E2029`, `TGL-E2030`).
- [ ] Explicit ARC and weak references (partial: `shared` and `weak` local bindings of
  non-nullable class types are implemented in ADR 0021 as an opt-in ARC subset with
  non-atomic C runtime counts, deterministic scope-exit release, retain-on-alias,
  weak downgrade, and `upgrade()` null checks; ordinary objects are never
  reference-counted; `TGL-E2032`, `TGL-E2033`; shared fields/parameters/returns, arrays,
  interfaces, destructors at zero strong count, cycle collection, and thread-safe atomic
  ownership remain unimplemented).
- [x] Unsafe boundary annotation and call gate (`@Unsafe` methods, including
  abstract/interface declarations, require callers to be inside an `unsafe` block or
  another `@Unsafe` method; overrides, implementations, and interface refinements must
  preserve `@Unsafe`; `@Unsafe` cannot be combined with `@NoHeap`; `TGL-E2028`).
  `unsafe` blocks gate raw-pointer operations, pointer `as` casts, pointer arithmetic,
  pointer indexing, address-of a pointer index, address-of an instance field, address-of a
  dereference, address-of a static field, extern data access, and `@Extern` C ABI calls since
  ADR 0022/ADR 0024/ADR 0025/ADR 0026/ADR 0027/ADR 0028/ADR 0030/ADR 0031; integer and floating-point `as`
  casts (ADR 0029) do not need
  `unsafe`, and inline assembly is still not implemented.
- [ ] Raw-pointer operations and C ABI FFI rules (partial: ADR 0022 adds `ptr<T>` and
  `ptr<const T>` types, `&`/`&mut` address-of on locals, `*` read/write dereference,
  pointer null assignment/comparison, `ptr<T>` to `ptr<const T>` conversion, and bodyless
  static class methods annotated `@Extern("symbol")` with C ABI-compatible signatures,
  gated by `unsafe`/`@Unsafe` and linked from native objects passed with
  `tegalc build --object`; `TGL-E2028`, `TGL-E2034`. ADR 0024 adds explicit `as` casts
  (integer narrowing/widening in safe code; C ABI-compatible pointer casts between
  C ABI-compatible pointees or to `isize`/`usize` in `unsafe`), scaled pointer arithmetic and compound
  pointer assignment, `ptr<T> - ptr<T>` element distance, and unsigned pointer ordering
  comparisons (`TGL-E2028`, `TGL-E2034`, `TGL-E2006`). ADR 0025 adds postfix `p[i]`
  indexing as `*(p + i)` for reads, writes, and compound assignments (`TGL-E2028`,
  `TGL-E2034`). ADR 0026 adds address-of a pointer index: `&p[i]` yields `ptr<const T>`
  and `&mut p[i]` yields `ptr<T>` as the computed element address `p + i` with no load or
  store (`TGL-E2028`, `TGL-E2034`). ADR 0027 adds address-of an instance field:
  `&obj.field` yields `ptr<const T>` and `&mut obj.field` yields `ptr<T>` from the field
  layout offset through a `FieldAddress` MIR instruction with no field load or store;
  bare implicit `this` names report `TGL-E2034` and `&mut` on a `final`
  field reports `TGL-E2008` (`TGL-E2028`). ADR 0028 adds address-of a dereference:
  `&*p` yields `ptr<const T>` and `&mut *p` yields `ptr<T>` as the pointer value itself
  with no load or store and no new MIR instructions (`TGL-E2028`; `&mut` through
  `ptr<const T>` and non-pointer dereference operands report `TGL-E2034`). ADR 0029 adds
  explicit floating-point casts: integer-to-`float`/`double`, `float` to `double`,
  `double` to `float`, and floating-point-to-integer casts that truncate toward zero and
  saturate (`TGL-E2034` for boolean/reference, pointer-to-float, and float-to-pointer
  casts). ADR 0030 adds address-of a static field: `&Type.field` yields `ptr<const T>`
  and `&mut Type.field` yields `ptr<T>` through a `GlobalAddress` MIR instruction on the
  static field's global slot with no load or store (`TGL-E2028`; `&mut` on a `final`
  static field reports `TGL-E2008` and non-field member operands report `TGL-E2034`).
  ADR 0031 adds extern data globals: `@Extern("symbol")` static class fields with C
  ABI-compatible scalar/pointer types and no initializer are imported as undefined C
  data symbols and read, written, and addressed under the `unsafe` gate (`TGL-E2028`;
  `final` writes and `&mut` report `TGL-E2008`; invalid declarations report
  `TGL-E2034`). ADR 0032 rejects returning the direct address of a local variable
  (`&local`/`&mut local`, including parameters and value casts of the address) with
  `TGL-E2034` even inside `unsafe`. ADR 0033 extends that rejection to a local address
  held in local variables, copies, casts, pointer arithmetic, and address-of a
  dereference or index over such a pointer, using a flow-insensitive per-function taint
  that never clears on reassignment and does not cross calls. ADR 0036 extends that
  taint through field, static-field, extern-global, dereference, and pointer-index
  stores (per-`FieldId` field set and per-unit indirect flag, never clearing), so
  loading and returning a stored local address is rejected with `TGL-E2034` too. ADR 0034
  adds opaque C `void *` raw pointers: `ptr<void>`/`ptr<const void>` are copyable,
  comparable, castable, and C ABI-compatible pointer types used in locals, fields, and
  `@Extern` declarations, while dereference, address-of a dereference, indexing,
  address-of an index, and pointer arithmetic on them are rejected with `TGL-E2034`
  until cast to a typed pointer (no implicit `ptr<void>` ↔ typed pointer conversion;
  extern static pointer fields require `unsafe`). Function
  pointers, variadic declarations, extern data beyond C ABI-compatible scalar/pointer
  static fields, inline assembly, C
  layout/struct FFI rules, boolean/reference casts, array types, and pointer
  lifetime/validity tracking beyond those returned-local-address rejections are not implemented; address-of a
  reference-typed local and
  address-of an instance field conservatively disable release/drop for reference
  allocations in that function and can leave explicit `heap` objects unfreed (a
  documented leak in this slice)).
- [x] No-heap transitive call-graph verification (`@NoHeap` on concrete methods rejects
  allocation, constructor/builtin calls, and calls to functions not proven allocation-free;
  abstract/interface `@NoHeap` contracts and preservation by overrides and implementations
  are checked; whole-program inference over the source call graph including dispatch
  closures is implemented in ADR 0019, and ADR 0023 extends inference to unannotated
  bodyless abstract/interface declarations with at least one concrete implementation when
  every effective concrete implementation is proven, while declarations with none remain
  unproven; separate-compilation summaries and runtime/library verification are not
  implemented; `TGL-E2027`).
- [x] Positive and negative safety test suites (static subset per ADR 0012; runtime
  ownership, deterministic release/destructor, and explicit shared/weak ARC tests
  added; remaining runtime rejection tests remain future work).

**Exit gate:** safety claims are backed by a written formal-ish rule set and extensive rejection tests.

## Phase 6 — Incremental and parallel compiler

Definition identity implemented in ADR 0037, with stable content hashing (proposed ADR
0038), a direct dependency graph (proposed ADR 0039), and signature hashes (proposed ADR
0040) in the `tegal-incremental` crate (partially complete: the exit gate is not met;
`tegalc` uses none of these yet, and no result is cached or reused):

- [x] Definition identity model (`DefPath` names types, fields, methods, and constructors
  by package and name, independent of file and declaration order; duplicate paths are
  rejected; ADR 0037; not yet consumed by a cache).
- [ ] Stable content hashing (partial: SHA-256 over each definition's source tokens,
  excluding comments, whitespace, and position; imports, referenced definitions, compiler
  version, target, and flags are not hashed, so it is not a cache key; proposed ADR 0038).
- [ ] Query/dependency graph (partial: direct references found in typed HIR; there is no
  query engine, and implicit uses such as destructor calls and dynamic-dispatch overrides
  are not recorded; proposed ADR 0039).
- [ ] Signature vs body dependency tracking (partial: signature hashes exclude method and
  constructor bodies, and a separate graph records the types named by signatures;
  whole-program escape analysis and `@NoHeap` inference still read callee bodies, so a
  stable signature does not make reuse safe; proposed ADR 0040).
- [ ] Persistent cache.
- [ ] Cache schema versioning.
- [ ] Parallel scheduling.
- [ ] Incremental object reuse.
- [ ] Correct invalidation tests.
- [ ] Cold/warm/single-definition benchmarks.

**Exit gate:** changing a function body reuses unrelated results without stale-code correctness bugs.

## Phase 7 — Advanced language and ecosystem

Phase 7 combines the originally planned advanced-language and tooling items with the
coverage-first ecosystem primitives proposed in `docs/LANGUAGE_SPEC.md` §15 and proposed
ADR 0007. All Phase 7 items remain unchecked and **proposed / planned**, not implemented.

### Core language, tooling, and runtime (planned)

- [ ] Generics and monomorphization.
- [ ] Collections and standard library.
- [ ] Error/result model.
- [ ] Async and structured concurrency.
- [ ] Atomics and synchronization.
- [ ] SIMD.
- [ ] C ABI and native interoperability.
- [ ] LLVM backend.
- [ ] LSP and formatter.
- [ ] Package registry.
- [ ] AI context and diagnostics API.

### Staged sub-track A — Memory, layout, and I/O foundations (proposed)

- [ ] Explicit layout control (`packed`/C-compatible struct layout, alignment, `ptr + len`
  slices, non-allocating views/spans).
- [ ] Pluggable allocators (arena/bump for frame/packet workloads, pool, global allocator)
  integrated with `@NoHeap` verification.
- [ ] Explicit `unsafe` and C ABI FFI boundary for OS/hardware interop.
- [ ] Explicit endianness and bit-level views (big/little endian read/write, safe
  bitfields/masking).
- [ ] Zero-copy buffers (ring buffers, scatter-gather/vectored I/O, async-safe slices).

### Staged sub-track B — Networking, time, and ecosystem basics (proposed)

- [ ] Non-blocking sockets and evented I/O (`epoll`/`kqueue`/`IOCP`/`io_uring`), plus
  optional raw socket/`pcap`/TUN-TAP boundaries for L2/L3 packets.
- [ ] Monotonic clock, deadlines/timeouts, bounded channels, backpressure, cancellation.
- [ ] State-machine ergonomics for incremental protocol parsers (enums + pattern matching
  or coroutines/generators).
- [ ] Protocol priority: HTTP/1.1 first; TLS 1.2/1.3 and HTTP/3/QUIC via FFI/native
  bindings (no mandatory hand-rolled crypto; deprecated TLS 1.0/1.1 legacy notes only).
- [ ] Text and encoding basics (UTF-8 validation, string slices, formatting, basic
  regex/lexer helpers).
- [ ] Filesystem and process basics (file I/O, cross-OS paths, environment variables,
  process spawn, pipes).
- [ ] Concurrency and synchronization (threads/tasks, structured concurrency, atomics,
  mutexes, channels).
- [ ] Minimal reflection/derive/macros (JSON/binary serialization, debug printing,
  built-in test harness).
- [ ] Composable error/result handling (`Result`/error values rather than hidden
  null/panic).

### Staged sub-track C — Window building and graphic drawing foundations (proposed)

- [ ] Event loop and callback/message bus (keyboard/mouse/touch, resize, DPI scaling,
  redraw cycle).
- [ ] Surface/swapchain handle contract connecting OS windows to CPU framebuffers or GPU
  contexts.
- [ ] Core graphics math (2D–4D vectors, matrices, quaternions, transforms,
  viewport/clipping).
- [ ] Minimal software rasterizer (lines, polygons, blending, bitmap text) for
  fallback/testing.
- [ ] Thin FFI-backed command-buffer/shader abstractions (e.g. Vulkan/Metal/WebGPU/SDL/GLFW).

### Staged sub-track D — Advanced math and formal verification (proposed, long-term)

- [ ] Numeric/scientific track: fixed-width integers/floats, complex numbers, arbitrary
  precision (`BigInt`/`BigDecimal`/rational), operator overloading, multidimensional
  slicing/indexing, broadcasting rules, mutable-view vs copy semantics, SIMD/BLAS/GPU FFI
  hooks.
- [ ] Formal verification/proof track: dependent or refinement types (e.g. length-indexed
  vectors, predicate-constrained integers), a small deterministic proof-checker kernel,
  and a tactic/elaborator/metaprogramming DSL; a later post-core track because it
  significantly changes the type checker.

**Exit gate:** a usable developer preview supports real projects and has documented
limitations. The Phase 7 ecosystem sub-tracks are coverage-first **proposed / planned**
items: their checkboxes remain open until implemented, tested, audited, and documented; no
proposed primitive counts as complete merely because it is listed here.

## Phase 8 — Tegal self-hosting

- [ ] Stabilize compiler data structures and language subset.
- [ ] Implement core compiler modules in Tegal.
- [ ] Keep Rust compiler as trusted bootstrap compiler.
- [ ] Compile Tegal compiler source with Rust-hosted `tegalc`.
- [ ] Run compiler test suite on generated compiler.
- [ ] Use generated compiler to compile itself.
- [ ] Compare outputs and verify reproducibility.
- [ ] Document bootstrap trust model.
- [ ] Optionally reduce Rust implementation to platform/runtime shims.

**Exit gate:** a documented, reproducible stage-2 compiler is built by a stage-1 Tegal compiler, with tests passing. Self-hosting is not complete merely because some compiler tools are written in Tegal.

## Phase 9 — Gresik

Originally sequenced as Phase 6 immediately after Phase 5 and planned as a Rust workspace
tool under `tools/gresik/`. Deferred to the end of the roadmap so Gresik is implemented in
Tegal itself after self-hosting, without an early Rust bootstrap dependency (ADR 0014).
Not started.

- [ ] Implement Gresik in Tegal (no Rust Gresik implementation).
- [ ] `gresik.properties` parser.
- [ ] `gresik.yaml` schema.
- [ ] `settings.yaml` schema.
- [ ] Project discovery and source sets.
- [ ] Task graph.
- [ ] Development/release profiles.
- [ ] Local path dependencies.
- [ ] Dependency scopes.
- [ ] `gresik.lock` format.
- [ ] Build, run, check, test, clean, add, remove, update.
- [ ] Reproducibility tests.

**Exit gate:** Gresik can build, test, and lock a multi-module Tegal project.

## Performance workstream (continuous)

Measure:
- Cold compile.
- Warm compile.
- Single function-body edit.
- Signature edit.
- Cross-module edit.
- Parallel scaling.
- Runtime compute.
- Allocation and collection workloads.
- Binary size and startup time.

Never optimize cache hit rate at the expense of semantic correctness.
