<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="resources/assets/icons/svg/tegal-logo-latar-gelap.svg">
    <source media="(prefers-color-scheme: light)" srcset="resources/assets/icons/svg/tegal-logo-latar-terang.svg">
    <img src="resources/assets/icons/svg/tegal-logo-latar-terang.svg" alt="Tegal" height="56">
  </picture>
  &nbsp;&nbsp;
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="resources/assets/icons/svg/gresik-logo-latar-gelap.svg">
    <source media="(prefers-color-scheme: light)" srcset="resources/assets/icons/svg/gresik-logo-latar-terang.svg">
    <img src="resources/assets/icons/svg/gresik-logo-latar-terang.svg" alt="Gresik" height="56">
  </picture>
</p>

# Product Requirements Document — Tegal and Gresik

**Status:** Draft pre-alpha-0.00.1  
**Product:** Tegal programming language and Gresik build/package ecosystem

**Related documents:** detailed functional requirements and release gates are in
`docs/PRD.md`; accepted decisions are in `docs/DECISIONS.md`; phased implementation is in
`docs/ROADMAP.md`; current workspace status and commands are in `README.md`. Phases 0–4
implement initial subsets (ADR 0001–0006, ADR 0008–0011), and Phase 5 adds initial subsets:
static memory-safety analysis and the `@Unsafe`/`unsafe` boundary gate (ADR 0012), escape
analysis with automatic stack placement (ADR 0013), raw-pointer/C ABI FFI rules
(ADR 0022), explicit casts and pointer arithmetic in `unsafe` (ADR 0024),
raw-pointer indexing (ADR 0025), address-of a pointer index (ADR 0026), address-of an
instance field (ADR 0027), address-of a dereference (ADR 0028), explicit
floating-point casts (ADR 0029), address-of a static field (ADR 0030), extern data
globals (ADR 0031), rejection of directly returned local addresses (ADR 0032),
rejection of local addresses returned through local variables (ADR 0033), opaque
`ptr<void>`/`ptr<const void>` C `void *` raw pointers (ADR 0034), the destructor
receiver (`this`) escape check (ADR 0035), and rejection of local addresses returned
through field, static/extern-global, dereference, and pointer-index stores (ADR 0036). The
ecosystem primitives in §9 are **proposed / planned** and are not
implemented, mature, or audited.

## 1. Vision

Create a general-purpose, AI-friendly native programming language that combines Java-like
developer ergonomics and object-oriented programming with compile-time memory safety,
deterministic resource management, fast incremental compilation, and low-level performance.

Tegal should feel familiar to Java developers while giving systems developers explicit control
over memory placement and native execution.

## 2. Product principles

1. **Native first:** compile ahead of time to native machine code.
2. **No VM:** generated programs do not require a language virtual machine.
3. **No GC:** memory is reclaimed deterministically through ownership and explicit shared ownership.
4. **Safe by default:** safe Tegal code prevents use-after-free, double-free, invalid lifetime use,
   uninitialized reads, and data races.
5. **Java-inspired:** packages, imports, classes, constructors, interfaces, access modifiers,
   generics, and familiar project layout.
6. **Systems extensions:** explicit move/borrow, allocation placement, `unsafe`, no-heap contracts,
   and native interoperability.
7. **Incremental-first:** cache and rebuild at definition granularity where semantic dependencies allow.
8. **AI-friendly:** stable structured diagnostics, machine-readable symbol/type/dependency data,
   deterministic formatting, and scoped context export.
9. **Honest performance:** performance parity with Rust/C/C++ is a benchmark goal, not a guarantee.
10. **Bootstrap deliberately:** start with a Rust compiler, then migrate compiler components to Tegal.

## 3. Users

- Java developers who want native binaries and deterministic memory.
- Systems programmers who need low-level control without default manual memory management.
- Backend, CLI, desktop, networking, and infrastructure developers.
- AI/HPC developers who need predictable allocation and native performance.
- AI coding agents that need structured diagnostics and discoverable project metadata.

## 4. Scope

### In scope

- Statically typed language with type inference.
- Classes, single class inheritance, interfaces, composition, generics.
- Stack, heap, inline, and static storage.
- Implicit ownership/borrowing where inference is unambiguous.
- Explicit `move`, `borrow`, `borrow mut`, `shared`, and `weak` constructs.
- Deterministic destruction.
- Native AOT compilation.
- Cranelift development backend and LLVM optimized backend.
- Incremental compilation and parallel work scheduling.
- Gresik build system and package manager.
- LSP and structured compiler diagnostics.
- Eventual self-hosting compiler.
- Coverage-first, staged ecosystem primitives (proposed; §9): layout/allocators,
  networking, graphics, numeric and verification tracks, and general ecosystem basics.

### Not in initial scope

- JVM compatibility or Java bytecode execution.
- A managed garbage collector.
- Multiple class inheritance.
- Mandatory lifetime annotations in ordinary code.
- Reflection requiring a VM.
- A promise that every program is allocation-free or as fast as Rust.
- Full async/HPC ecosystem in the first compiler milestone.
- Hand-rolled TLS/crypto, the formal-proof track, or mature graphics/GPU stacks in early
  milestones; TLS/QUIC may use FFI/native bindings, and HTTP/1.1 is prioritized first.

## 5. Product requirements

### Language

- Tegal source files use `.tgl`.
- Packages and imports are explicit.
- Static typing is mandatory; local type inference is supported.
- Nullability is explicit using nullable/optional types.
- Class inheritance is single inheritance; multiple interfaces are supported.
- Composition is a first-class design option.
- Generics should compile primarily through monomorphization.
- `unsafe` operations are explicitly marked.

### Memory

- No GC.
- Stack, heap, inline, and static allocation/storage are supported.
- Compiler enforces ownership and borrowing in safe code.
- Heap allocation is explicit or inferable only where the allocation contract allows it.
- `@NoHeap` (or an equivalent finalized syntax) must be verified across the reachable call graph.
- Shared ownership is explicit and uses ARC; weak references are supported.
- Cycles must be handled through weak references or explicit cycle-breaking. ARC alone does not
  collect strong-reference cycles.
- Destructors run deterministically and exactly once for owned resources.

### Compiler

- Compiler implementation begins in Rust.
- Frontend is independent of code-generation backends.
- Development builds use Cranelift.
- Optimized release builds use LLVM.
- Compilation units are definitions, with dependency-aware invalidation.
- Persistent cache keys include compiler version, target, options, semantic inputs, and relevant
  dependency hashes.
- Parallel compilation must preserve deterministic results.
- Native object files are linked into executables or libraries.

### Gresik

- Gresik is a distinct build system and package manager, not Gradle.
- Gresik is deferred to the end of the roadmap (Phase 9, after self-hosting) and will be
  implemented in Tegal itself rather than as an early Rust tool (ADR 0014).
- Configuration uses `gresik.properties`, `gresik.yaml`, and `settings.yaml`.
- There is no `.grsk` extension.
- `gresik.lock` records resolved dependency versions and integrity information.
- Build scripts/configuration must be deterministic and safe; arbitrary scripting is not required
  for the first release.
- Gresik supports development/release profiles, tests, dependency scopes, caching, and native targets.

### AI developer experience

- Diagnostics have stable codes and source ranges.
- JSON diagnostic output is supported.
- Compiler can inspect symbols, types, definitions, and dependency edges.
- AI context export is scoped and excludes secrets by default.
- Suggested fixes must be validated edits or clearly marked suggestions, not silently applied.

## 6. Non-functional requirements

- Memory safety must be enforced by compiler semantics, not merely convention.
- Compiler must provide useful error recovery and diagnostics.
- Build outputs should be reproducible given locked dependencies and the same toolchain/target.
- Cache corruption must be detectable and recoverable.
- Compiler should support Linux x86-64 first, then Linux ARM64; other platforms follow.
- Performance targets must be tracked using public reproducible benchmarks.
- No hidden allocation may occur inside a function verified as no-heap.

## 7. MVP acceptance criteria

The first meaningful MVP is complete when it can:

**Current status (ADR 0001–0006, ADR 0008–0012):** items 1–6 are implemented for the documented initial
subset (including multi-file builds with explicit source lists); item 7 (incremental cache
reuse) is not implemented; item 8 has unit, integration, and golden tests but no separate
language conformance suite yet. Do not claim more than the tested subset.

1. Parse `.tgl` files with packages, imports, primitive types, functions, and basic classes.
2. Type-check the supported subset.
3. Compile a `main` function to a native executable through Cranelift.
4. Run a Tegal Hello World program without a VM or GC.
5. Report stable diagnostics with file, line, column, code, and message.
6. Build a small multi-file project.
7. Reuse cached compilation results when an unchanged definition is rebuilt.
8. Run compiler tests and language conformance tests.

Full ownership/lifetime checking and deterministic destruction, LLVM, Gresik (local builds and
registry), and self-hosting are subsequent milestones; they must not be represented as MVP
capabilities until implemented and tested. Phase 4 inheritance and the Phase 5 static
memory-safety subset with the `@Unsafe`/`unsafe` boundary gate, stack placement, and
raw-pointer/C ABI FFI rules are only the initial subsets recorded in ADR 0011, ADR 0012,
ADR 0013, and ADR 0015–0036.

## 8. Success metrics

- Correctness: conformance tests pass on supported platforms.
- Safety: negative tests reject invalid ownership, borrowing, and lifetime programs.
- Incrementality: changing one function body does not rebuild unrelated definitions when signatures
  and dependencies are unchanged.
- Reproducibility: clean builds with identical inputs produce equivalent outputs.
- Developer experience: diagnostics identify the cause and relevant source locations.
- Performance: cold, warm, and single-definition rebuilds are benchmarked against documented baselines.

## 9. Proposed ecosystem primitives (coverage-first, not implemented)

All items in this section are **proposed / planned**, coverage-first scope from the
ecosystem design direction. None is implemented, mature, or audited; see
`docs/LANGUAGE_SPEC.md` §15 and `docs/ROADMAP.md` Phase 7. They must keep Tegal's
no-GC, no-implicit-reference-counting, explicit-`unsafe`/C-ABI-boundary, and `@NoHeap`
constraints intact.

### 9.1 Memory management and layout foundations (proposed)

- Compile-time ownership/move, shared/exclusive borrowing, and region/lifetime inference.
- Explicit layout control: `packed`/C-compatible struct layout, alignment, `ptr + len`
  slices, and non-allocating views/spans.
- Pluggable allocators (arena/bump for frame/packet workloads, pool, global allocator)
  that compose with `@NoHeap` verification.
- Explicit `unsafe` and C ABI FFI boundary for OS/hardware interop.

### 9.2 Packet and networking primitives (proposed)

- Explicit endianness and bit-level views (big/little endian read/write, safe
  bitfields/masking).
- Zero-copy buffers: ring buffers, scatter-gather/vectored I/O, async-safe slices.
- Non-blocking sockets and evented I/O (`epoll`/`kqueue`/`IOCP`/`io_uring`), plus optional
  raw socket/`pcap`/TUN-TAP boundaries for L2/L3 packets.
- Time and backpressure primitives: monotonic clock, deadlines/timeouts, bounded channels,
  cancellation.
- State-machine ergonomics: enums + pattern matching or coroutines/generators for
  incremental protocol parsers.
- Protocol priority: HTTP/1.1 first in Tegal; TLS 1.2/1.3 and HTTP/3/QUIC may use
  FFI/native bindings instead of hand-rolled crypto. Deprecated TLS 1.0/1.1 is only an
  isolated legacy note.

### 9.3 Advanced math tracks (proposed)

- **Numeric/scientific track:** fixed-width integers/floats, complex numbers, arbitrary
  precision (`BigInt`/`BigDecimal`/rational), operator overloading, multidimensional
  slicing/indexing, broadcasting rules, mutable-view vs copy semantics, and SIMD/BLAS/GPU
  FFI hooks.
- **Formal verification / proof track (long-term):** dependent or refinement types
  (length-indexed vectors, predicate-constrained integers), a small deterministic
  proof-checker kernel, and a tactic/elaborator/metaprogramming DSL. This is a later
  post-core track because it significantly changes the type checker.

### 9.4 Window building and graphic drawing foundations (proposed)

- Event loop and callback/message bus: keyboard/mouse/touch, resize, DPI scaling, redraw
  cycle.
- Surface/swapchain handle contract connecting OS windows to CPU framebuffers or GPU
  contexts.
- Core graphics math: 2D–4D vectors, matrices, quaternions, transforms,
  viewport/clipping.
- Layered drawing primitives: a minimal software rasterizer (lines, polygons, blending,
  bitmap text) for fallback/testing, and thin FFI-backed command buffer/shader
  abstractions (e.g. Vulkan/Metal/WebGPU/SDL/GLFW).

### 9.5 General ecosystem basics (proposed)

- Text and encoding: UTF-8 validation, string slices, formatting, basic regex/lexer
  helpers.
- Filesystem and process: file I/O, cross-OS paths, environment variables, process
  spawn, pipes.
- Concurrency and synchronization: threads/tasks, structured concurrency, atomics,
  mutexes, channels.
- Minimal reflection/derive/macros: serialization (JSON/binary), debug printing, built-in
  test harness.
- Composable error/result handling: `Result`/error values rather than hidden null/panic.
