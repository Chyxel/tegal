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
implements an initial OOP subset (ADR 0008, ADR 0011); Phases 5–7 and
Phase 9 have no implementation yet. Phase 8's ecosystem primitives are
**proposed / planned** coverage-first scope: not implemented, not mature, and not audited.
This file is the canonical roadmap; there is no separate root `ROADMAP.md`.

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
enum payloads, exceptions, and destructors/GC/reference counting remain unimplemented):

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

- [ ] Initialization and definite-assignment analysis.
- [ ] Ownership model and move semantics.
- [ ] Shared and exclusive borrow checking.
- [ ] Lifetime/region inference.
- [ ] Escape analysis and stack placement.
- [ ] Heap allocation and deterministic destruction.
- [ ] Inline and static storage.
- [ ] Explicit ARC and weak references.
- [ ] Unsafe boundary and FFI rules.
- [ ] No-heap transitive call-graph verification.
- [ ] Positive and negative safety test suites.

**Exit gate:** safety claims are backed by a written formal-ish rule set and extensive rejection tests.

## Phase 6 — Gresik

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

## Phase 7 — Incremental and parallel compiler

- [ ] Definition identity model.
- [ ] Stable content hashing.
- [ ] Query/dependency graph.
- [ ] Signature vs body dependency tracking.
- [ ] Persistent cache.
- [ ] Cache schema versioning.
- [ ] Parallel scheduling.
- [ ] Incremental object reuse.
- [ ] Correct invalidation tests.
- [ ] Cold/warm/single-definition benchmarks.

**Exit gate:** changing a function body reuses unrelated results without stale-code correctness bugs.

## Phase 8 — Advanced language and ecosystem

Phase 8 combines the originally planned advanced-language and tooling items with the
coverage-first ecosystem primitives proposed in `docs/LANGUAGE_SPEC.md` §15 and proposed
ADR 0007. All Phase 8 items remain unchecked and **proposed / planned**, not implemented.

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
limitations. The Phase 8 ecosystem sub-tracks are coverage-first **proposed / planned**
items: their checkboxes remain open until implemented, tested, audited, and documented; no
proposed primitive counts as complete merely because it is listed here.

## Phase 9 — Tegal self-hosting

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
