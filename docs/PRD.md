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

# Detailed Product Requirements — Tegal and Gresik

**Status:** draft requirements baseline. The executable subset currently implemented is
described in `../README.md` and ADR 0001–0006 and ADR 0008–0036; the root `../PRD.md` is the top-level
product summary. Features marked proposed/planned (including the ecosystem primitives in
§3) are not implemented, mature, or audited.

## 1. Product overview

Tegal is a new programming language, not a Rust wrapper and not a Java VM language. Rust is
the implementation language for the initial compiler. Tegal source is compiled ahead of time
to native machine code.

Gresik is the build and package management ecosystem. It takes inspiration from the usability
of established build tools but has its own name, configuration format, dependency model, and
implementation.

## 2. Personas and primary workflows

### Java-oriented application developer
Wants familiar packages, classes, constructors, interfaces, and project layout, but native
binaries and deterministic resource management.

### Systems developer
Wants explicit allocation control, no-heap guarantees, native interop, predictable object
layout, and compile-time safety.

### AI/HPC developer
Wants native performance, predictable memory behavior, SIMD and concurrency foundations,
and efficient numerical workloads.

### AI coding agent
Needs stable syntax, machine-readable diagnostics, symbol/type metadata, dependency graphs,
and explicit repository instructions.

## 3. Functional requirements

### FR-LANG-001 Source files
All Tegal source files use `.tgl`. Package path mapping is deterministic and documented.

### FR-LANG-002 OOP
Support classes, constructors, fields, methods, access control, single inheritance, interfaces,
abstract classes, overriding, and composition.

### FR-LANG-003 Structured programming
Support blocks, conditionals, loops, functions, pattern/enum constructs as they are specified,
and predictable control flow.

### FR-LANG-004 Type system
Static strong typing, inference for local declarations, generics, explicit nullability, and
well-defined numeric conversions.

### FR-MEM-001 Storage modes
Support stack, heap, inline, and static storage with documented lifetime semantics.

### FR-MEM-002 Ownership
Support inferred ownership where unambiguous and explicit move/borrow syntax for control.

### FR-MEM-003 Borrowing
Allow multiple immutable borrows or one exclusive mutable borrow, with lifetime validity checked
statically.

### FR-MEM-004 Shared ownership
Provide explicit ARC and weak references. Strong-reference cycles are not automatically collected.

### FR-MEM-005 No-heap contracts
Provide a function-level no-heap contract. The compiler must inspect transitive calls and reject
or diagnose paths that can allocate dynamically.

### FR-COMP-001 Native compilation
Generate native code without a VM. Initial targets: Linux x86-64, followed by Linux ARM64.

### FR-COMP-002 Backends
Cranelift is the initial development backend. LLVM is the optimized release backend, introduced
after the IR and ABI are stable.

### FR-COMP-003 Incremental compilation
Track definitions and dependencies. Reuse cached semantic and object-code results when valid.

### FR-COMP-004 Parallel compilation
Compile independent definitions/modules concurrently while preserving deterministic output.

### FR-COMP-005 Diagnostics
Provide stable diagnostic identifiers, source spans, explanations, and machine-readable JSON.

### FR-BUILD-001 Gresik project model
Gresik understands source sets, modules, resources, dependencies, tasks, targets, and profiles.

### FR-BUILD-002 Configuration formats
Use `gresik.properties` for simple engine properties, `gresik.yaml` for structured build and
dependency configuration, and `settings.yaml` for project/module settings. Do not use `.grsk`.

### FR-BUILD-003 Lockfile
`gresik.lock` pins dependency resolution, content integrity, and relevant source/registry metadata.

### FR-AI-001 Context export
Export selected project context: definitions, types, dependencies, diagnostics, and relevant code.
Do not include secrets or entire environment variables by default.

### Proposed ecosystem primitive requirements (coverage-first, not implemented)

The following requirements are **proposed / planned** Phase 7 scope (see
`docs/LANGUAGE_SPEC.md` §15 and `docs/ROADMAP.md`). They preserve the no-GC,
no-implicit-reference-counting, explicit-`unsafe`/C-ABI-boundary, and `@NoHeap` rules and
must not be represented as implemented or audited.

- **FR-MEM-006 Layout control (proposed):** support explicit `packed`/C-compatible struct
  layout, alignment control, `ptr + len` slices, and non-allocating views/spans.
- **FR-MEM-007 Pluggable allocators (proposed):** support arena/bump, pool, and global
  allocator interfaces without violating `@NoHeap` verification.
- **FR-FFI-001 Unsafe and C ABI boundary (proposed):** provide an explicit `unsafe` and C
  ABI FFI boundary for OS/hardware interop, with safe wrappers documenting invariants.
- **FR-NET-001 Endianness and bit views (proposed):** provide explicit big/little endian
  read/write and safe bitfields/masking.
- **FR-NET-002 Zero-copy buffers (proposed):** support ring buffers, scatter-gather/vectored
  I/O, and async-safe slices without hidden copies.
- **FR-NET-003 Evented I/O (proposed):** provide non-blocking sockets and evented I/O
  abstractions over `epoll`/`kqueue`/`IOCP`/`io_uring`, plus optional raw socket/`pcap`/
  TUN-TAP boundaries for L2/L3 packets.
- **FR-NET-004 Time and backpressure (proposed):** provide monotonic clocks, deadlines and
  timeouts, bounded channels, and cancellation.
- **FR-NET-005 Protocol state machines (proposed):** support incremental protocol parsers
  through enums + pattern matching or coroutines/generators.
- **FR-NET-006 Protocol priority (proposed):** prioritize HTTP/1.1 first; allow TLS 1.2/1.3
  and HTTP/3/QUIC to use FFI/native bindings rather than requiring hand-rolled crypto;
  deprecated TLS 1.0/1.1 is an isolated legacy note only.
- **FR-NUM-001 Numeric/scientific track (proposed):** fixed-width integers/floats, complex
  numbers, arbitrary precision (`BigInt`/`BigDecimal`/rational), operator overloading,
  multidimensional slicing/indexing, broadcasting, mutable-view vs copy semantics, and
  SIMD/BLAS/GPU FFI hooks.
- **FR-NUM-002 Formal verification track (proposed, long-term):** dependent or refinement
  types (e.g. length-indexed vectors, predicate-constrained integers), a small
  deterministic proof-checker kernel, and a tactic/elaborator/metaprogramming DSL; this
  is a later post-core track because it significantly changes the type checker.
- **FR-GFX-001 Window and surface stack (proposed):** event loop/callback/message bus for
  keyboard/mouse/touch, resize, DPI scaling, and redraw cycles; surface/swapchain handle
  contract connecting OS windows to CPU framebuffers or GPU contexts; core graphics math
  (2D–4D vectors, matrices, quaternions, transforms, viewport/clipping).
- **FR-GFX-002 Layered drawing primitives (proposed):** a minimal software rasterizer
  (lines, polygons, blending, bitmap text) for fallback/testing and thin FFI-backed
  command-buffer/shader abstractions (e.g. Vulkan/Metal/WebGPU/SDL/GLFW).
- **FR-ECO-001 Text and encoding (proposed):** UTF-8 validation, string slices,
  formatting, and basic regex/lexer helpers.
- **FR-ECO-002 Filesystem and process (proposed):** file I/O, cross-OS paths, environment
  variables, process spawn, and pipes.
- **FR-ECO-003 Concurrency and sync (proposed):** threads/tasks, structured concurrency,
  atomics, mutexes, and channels.
- **FR-ECO-004 Reflection and derive/macros (proposed):** minimal reflection/derive/macros,
  JSON/binary serialization, debug printing, and a built-in test harness.
- **FR-ECO-005 Error/result model (proposed):** composable `Result`/error values rather
  than hidden null or panic.

## 4. Configuration precedence

The initial proposed precedence, highest first:

1. Explicit CLI arguments.
2. Explicit task/profile values in `gresik.yaml`.
3. `settings.yaml` project/module values.
4. `gresik.properties` engine defaults.
5. Built-in defaults.

The final schema must define which file owns each key. Duplicate keys should be rejected or
reported rather than silently merged when semantics are ambiguous.

## 5. Quality attributes

- Safety: all safe programs satisfy the language's memory and concurrency safety rules.
- Performance: native output and low overhead; benchmark rather than promise parity.
- Incrementality: dependency-aware reuse at definition granularity.
- Usability: Java-familiar surface and helpful diagnostics.
- Portability: target-specific backends and ABI layers.
- Reproducibility: lockfile and deterministic build inputs.
- Extensibility: backend abstraction and versioned IR/cache formats.

## 6. MVP and release gates

### MVP-0: frontend
Lexer, parser, AST, diagnostics, and syntax tests.

**Status:** met for the initial grammar subset (ADR 0002, ADR 0003).

### MVP-1: native hello world
Functions, primitive types, entry point, Cranelift output, linker integration.

**Status:** met for the initial code-generation subset (ADR 0005, ADR 0006); multi-file
builds use explicit source lists and system C compiler driver linking.

### MVP-2: multi-file OOP
Packages, imports, classes, methods, constructors, basic static dispatch.

**Status:** met for the initial OOP subset (ADR 0006, ADR 0008, ADR 0009, ADR 0011):
multi-file modules, imports, type and member visibility, classes/objects with fields,
constructors, single inheritance, interfaces, abstract/final rules, static members, and
static/dynamic dispatch work across native builds. Structs remain type-checked only
(ADR 0009); generics, overloading, arrays, exceptions, and GC are not implemented yet
(user-defined destructors are covered by the Phase 5 `drop()` subset, ADR 0020).

### MVP-3: safe memory core
Ownership, move, borrow, lifetime checking, deterministic destruction, and negative tests.

**Status:** partially met (Phase 5 subset, ADR 0012, ADR 0013, ADR 0015, ADR 0016,
ADR 0017, ADR 0018, ADR 0019, ADR 0020, ADR 0021, ADR 0022, ADR 0023, ADR 0024,
ADR 0025, ADR 0026, ADR 0027, ADR 0028, ADR 0029, ADR 0030, ADR 0031, ADR 0032, ADR 0033,
ADR 0034, ADR 0035, ADR 0036):
definite assignment, explicit `move` of locals, lexically scoped `borrow`/`borrow mut`
with last-use regions, transitive and whole-program-inferred `@NoHeap` verification
including unannotated abstract/interface declarations whose effective concrete
implementations are all proven, the
`@Unsafe`/`unsafe` call and override boundary gate, escape analysis with stack placement
of frame-confined allocations, explicit `stack`/`heap`/`inline` storage modifiers with
escape rejection, scope-exact deterministic `tegal_free` release of non-escaping explicit
`heap` locals, the deterministic `drop()` destructor protocol for non-escaping
allocations, local `shared`/`weak` ARC bindings, and the initial raw-pointer/C ABI FFI
subset (`ptr<T>`/`ptr<const T>`, `&`/`&mut`/`*`, gated by `unsafe`, and `@Extern`
declarations linked with `--object`), the explicit cast and pointer-arithmetic subset
(`value as T`, floating-point casts between the integer family and `float`/`double` (ADR 0029),
`ptr + int`/`ptr - int`/`ptr - ptr`, pointer relational comparisons, all
gated by `unsafe`), raw-pointer indexing `p[i]`, address-of a pointer index
(`&p[i]`/`&mut p[i]`), address-of an instance field (`&obj.field`/`&mut obj.field`),
address-of a dereference (`&*p`/`&mut *p`), address-of a static field
(`&Type.field`/`&mut Type.field`), extern data globals (`@Extern("symbol")` static
class fields imported from C objects), rejection of directly returned local
addresses (`&local`/`&mut local`, `TGL-E2034`), rejection of local addresses
returned through local variables, copies, casts, and pointer arithmetic (`TGL-E2034`,
flow-insensitive per-function taint), rejection of local addresses returned after
being stored in a field, static/extern global, dereference, or pointer index
(`TGL-E2034`, flow-insensitive per-unit taint, ADR 0036), opaque
`ptr<void>`/`ptr<const void>` C `void *` raw pointers (copyable, comparable,
castable, and C ABI-compatible, with memory access and arithmetic rejected
`TGL-E2034` until cast), and the destructor receiver (`this`) escape check
(`TGL-E2030`, ADR 0035) are implemented and
covered by positive/negative tests. Full
lifetime/region inference, runtime ownership checks, reclamation of escaping heap
objects, inline aggregate embedding and static object storage, complete ARC/weak
coverage, and the remaining raw-pointer/FFI rules (function pointers, variadics, extern
data beyond C ABI-compatible scalar/pointer static fields, inline assembly, C
layout/struct FFI, array types, and
pointer lifetime tracking beyond those returned-local-address rejections) are not implemented.

### MVP-4: Gresik local builds
Project config, source discovery, build tasks, lockfile format, local path dependencies.

**Status:** planned (Phase 9; deferred to the end of the roadmap from the original Phase 6
slot); Gresik has not been started and will be implemented in Tegal itself after
self-hosting (ADR 0014).

### MVP-5: incremental builds
Definition cache, dependency invalidation, parallel compilation, persistence.

**Status:** planned (Phase 6); not implemented.

### MVP-6: ecosystem
Generics, interfaces, ARC/weak references, LSP, standard library, package registry.

**Status:** planned (Phase 7); not implemented. The coverage-first ecosystem primitives
above are proposed Phase 7 scope and are not mature or audited.

### MVP-7: self-hosting
Tegal compiler components are implemented in Tegal and can build a reproducible compiler using
a previously bootstrapped compiler.

**Status:** planned (Phase 8); not implemented.

## 7. Risks

- Implicit ownership can make diagnostics difficult; keep explicit escape hatches.
- Java-like inheritance complicates object layout and dynamic dispatch; keep single inheritance.
- ARC can leak cycles; require weak references and clear documentation.
- Stack placement requires escape/lifetime analysis; never guess when safety cannot be proven.
- Fast incremental compilation is constrained by semantic dependencies; correctness wins over cache hits.
- Cranelift and LLVM differ in capabilities; define a backend-neutral IR and feature matrix.
- Self-hosting increases maintenance burden; do it only after the Rust compiler is stable.
