<p align="center">
  <img src="../resources/assets/icons/svg/tegal-ikon.svg" alt="Tegal" width="40" height="40">
  <img src="../resources/assets/icons/svg/gresik-ikon.svg" alt="Gresik" width="40" height="40">
</p>

# Architecture and Product Decisions

This document records the current design baseline. Items marked “proposed” remain open until
validated by implementation and tests.

## Accepted identity decisions

| Decision | Current value |
|---|---|
| Language name | Tegal |
| Language source extension | `.tgl` |
| Compiler binary | `tegalc` |
| Build/package manager | Gresik |
| Properties file | `gresik.properties` |
| Structured build config | `gresik.yaml` |
| Project settings | `settings.yaml` |
| Lockfile | `gresik.lock` |
| `.grsk` extension | Explicitly rejected |
| `gradle.properties` | Not used |
| Brand assets | `resources/assets/icons/` — SVG masters and PNG exports (`docs/BRANDING.md`) |

## Language decisions

| Topic | Decision |
|---|---|
| Paradigm | OOP + structured + systems |
| Inheritance | Hybrid: single class inheritance, interfaces, composition |
| Ownership | Both implicit inference and explicit controls |
| Allocation | Stack and heap, plus inline and static storage |
| Shared ownership | Borrowing and explicit ARC |
| Syntax | Java-inspired plus systems extensions |
| Target | General-purpose plus AI/HPC |
| GC | None |
| VM | None |
| Compiler implementation | Rust first |
| Development backend | Cranelift |
| Release backend | LLVM |
| Compilation | Incremental, definition-oriented, parallel |

## Important clarifications

1. **No-heap is a guarantee, not a fifth physical memory region.** Stack, inline, and static
   storage can be used without dynamic heap allocation.
2. **ARC is not cycle-collecting.** Strong cycles require weak references or explicit cycle breaking.
3. **Implicit ownership is not permission to guess.** Ambiguous cases must produce diagnostics or
   require explicit syntax.
4. **Stack/heap placement must preserve lifetimes.** Escape analysis cannot override safety.
5. **Function-level compilation is dependency-aware.** Signature, layout, generic, or inline-body
   changes may invalidate dependents.
6. **Native runtime is allowed.** No VM means no bytecode interpreter; small runtime support for
   allocation, ARC, platform calls, or concurrency may still exist.
7. **Performance parity is a goal, not a guarantee.** Benchmark evidence is required.
8. **The runtime boundary is not memory safety.** The code-generation subset links a minimal
   C runtime. Phase 3 used no heap allocation; Phase 4 adds explicit `new` allocation through
   `tegal_alloc` (zero-initialized, never freed, no GC or reference counting) and receiver
   null checks through `tegal_null_check` (terminates with exit status 1 on a null reference;
   ADR 0011). The runtime is not verified no-heap and does not justify memory-safety claims
   until Phase 5.
9. **Multi-file builds use explicit source lists, not source paths.** Each source file passed
   to a `tegalc` command is a module; type identity is `<package>.<Name>`, imports are
   single-type, and non-public top-level types cannot be referenced across modules
   (`docs/adr/0006-multi-file-modules.md`). Member-level visibility is enforced in the
   type checker: `private` is limited to the declaring type, the default level
   to the declaring source module, `protected` to the declaring module and subclasses in
   any module (ADR 0011), and `public` to any module where the type is accessible
   (`TGL-E2019`, `docs/adr/0008-member-visibility.md`). Source-set and dependency
   discovery from project layout belongs to Gresik.
10. **Proposed ecosystem primitives are coverage-first and unimplemented.** The Phase 8
   primitives recorded in `docs/LANGUAGE_SPEC.md` §15, `docs/ROADMAP.md`, and proposed ADR
   0007 (layout/allocators, packet/networking, window/graphics, numeric and formal-proof
   math, general ecosystem basics) are **proposed / planned**, not implemented, mature, or
   audited. They preserve the no-GC, no-implicit-reference-counting, explicit-`unsafe`/C-ABI
   boundary, and `@NoHeap` rules and must stay labelled proposed/planned in every document.
11. **Explicit ARC needs an ADR before implementation.** `docs/LANGUAGE_SPEC.md` §11 and
   `docs/PRD.md` FR-MEM-004 describe explicit `shared`/`weak` ARC as a design target, while
   `AGENTS.md` rule 6 forbids implicit or hot-path reference-counting overhead. These are
   not yet reconciled by an accepted ADR: no runtime ARC/refcounting implementation is
   authorized, and any future exception requires an explicit ADR that keeps refcounting off
   hot paths (still subject to Phase 5 safety verification).
12. **Value-type grammar is front-end only; enum values are ordinals.** `struct` and `enum`
   declarations are parsed and type-checked (ADR 0009), but structs have no construction,
   layout, or runtime field access yet: `new` on a struct or enum is rejected (`TGL-E2009`)
   and struct-typed values fail MIR lowering (`TGL-E3001`). Enums are nominal types whose
   runtime representation is an integer ordinal in declaration order; they are not
   interchangeable with `int` (`TGL-E2006`). Enum payloads, explicit discriminants,
   `switch`/pattern matching, and enum printing are not implemented.
13. **Native debug information is DWARF 4 in the object file.** `tegalc build -g` /
   `--debug` emits `.debug_abbrev`, `.debug_info`, and `.debug_line` with a source-line
   program and one `DW_TAG_subprogram` DIE per lowered function (ADR 0010). Local-variable
   and parameter locations, type DIEs, inline scopes, unwind tables, and CodeView/PDB
   output are not implemented; on Windows the default MSVC-style linker may drop the DWARF
   sections from the final PE although they are present in the object.
14. **Phase 4 implements an initial OOP object model (ADR 0011).** Classes support single
   inheritance (`extends`), interfaces (`implements`/`interface extends`), `abstract`
   classes/methods, `final` classes/methods, `protected` subclass access, constructors
   with `super(...)`/field initializers and synthetic default constructors, instance
   fields/methods, static fields/methods with constant-only initializers, `this`, `super`,
   and `new`. Objects have an 8-byte type-id header at offset 0 and 8-byte field slots
   laid out base-first (`8 + 8 * index`). Static/dynamic dispatch uses deterministic
   generated compare/branch dispatchers keyed by declared receiver type and method; no
   virtual tables are emitted yet. Concrete classes must implement inherited abstract and
   interface methods (`TGL-E2021`); invalid inheritance/override/`super`/dispatch rules
   report `TGL-E2020`. Generics, nested types, overloading, varargs, interface default or
   static methods, `@Override` annotations, `instanceof`, casts, arrays, structs at
   runtime, enum payloads, exceptions, and destructors/GC/reference counting remain
   unimplemented. Non-nullable reference fields without initializers are zero-initialized
   to null and caught by the runtime null check, not statically; Phase 4 is not a
   memory-safety claim.

## Open decisions

- Final grammar and exact keywords.
- Whether `stack`, `heap`, and `inline` are declaration modifiers or allocation expressions.
- Final object representation and ABI beyond the Phase 4 subset in ADR 0011 (including
  virtual tables, calling convention, and symbol mangling).
- Destructor protocol and panic behavior.
- Nullability representation and flow narrowing.
- Generic constraints, variance, and specialization.
- Exception/result model, including proposed composable `Result`/error values rather than
  hidden null/panic (not implemented).
- Thread-safe versus local ARC types.
- Async state allocation model.
- YAML schema and configuration precedence finalization.
- Package registry protocol and trust/security model.
- Supported platforms and linker policy.
- Whether a leading UTF-8 byte order mark in `.tgl` source is accepted or rejected (it is
  currently rejected as `TGL-E0001`).
- How the formatter preserves comments, doc comments, and original line breaks once those
  are represented in the syntax tree (the current baseline drops comments and refuses
  in-place rewrites of commented files).
- Whether LLVM is mandatory or an optional backend in initial releases.
- How the initial standard library exposes `String` and the `print`/`println` builtins
  (they are currently resolved as external names and checker builtins respectively).
- Final object layout, symbol mangling, and calling convention beyond the Phase 3 subset ABI
  documented in `docs/adr/0005-mir-cranelift-codegen-and-linker.md` and the Phase 4 object
  subset in `docs/adr/0011-oop-object-model.md`.
- Platform newline policy and standard library print formatting (the Phase 3 runtime
  currently writes `\n` deterministically on every platform and uses C `%g` for floats).
- Import path resolution from project layout and package roots (Gresik source sets; the
  compiler currently resolves imports against the source files listed on the command line).
- Re-exports, package-level visibility, and remaining inheritance-aware member access beyond
  ADR 0011's `protected` subclass rule.
- Runtime allocation/ownership interface beyond the provisional Phase 4 `tegal_alloc` /
  `tegal_null_check` boundary (ADR 0011) and how the C runtime evolves once ownership and
  ARC exist.
- Explicit ARC/weak runtime design and hot-path refcount budget (see clarification 11).
- Struct value construction syntax (positional `new Point(x, y)`, field-wise literal, or
  both), struct layout/ABI, and whether structs gain methods later (ADR 0009 currently
  allows fields only).
- Enum payload-carrying variants, explicit discriminant values, `switch`/pattern matching,
  enum helper operations, and enum printing/formatting (representations today are bare
  ordinals; ADR 0009).

### Open decisions for proposed ecosystem primitives (Phase 8)

All topics below are **proposed / planned**; none is implemented or audited.

- Struct layout controls (`packed`/C-compatible layout), alignment rules, and `ptr + len`
  slice/view syntax and safety rules.
- Pluggable allocator interfaces (arena/bump, pool, global) and how `@NoHeap` verification
  treats allocator calls.
- Endianness and bit-level view syntax plus safe bitfield/masking rules.
- Zero-copy buffer model: ring buffers, scatter-gather/vectored I/O, and async-safe slices.
- Evented I/O abstraction across `epoll`/`kqueue`/`IOCP`/`io_uring`, and raw socket/`pcap`/
  TUN-TAP boundary policy.
- Monotonic clock, deadlines/timeouts, bounded channels, backpressure, and cancellation APIs.
- Enum + pattern matching versus coroutines/generators for incremental protocol state
  machines.
- Protocol and TLS policy: HTTP/1.1 first; TLS 1.2/1.3 and HTTP/3/QUIC may use FFI/native
  bindings rather than hand-rolled crypto; deprecated TLS 1.0/1.1 is legacy-note only.
- Numeric/scientific track semantics: complex numbers, arbitrary precision (`BigInt`,
  `BigDecimal`, rational), operator overloading, multidimensional slicing/indexing,
  broadcasting, mutable-view vs copy, and SIMD/BLAS/GPU FFI hooks.
- Formal verification/proof track scope (dependent or refinement types, small deterministic
  proof-checker kernel, tactic/elaborator/metaprogramming DSL) and its impact on the type
  checker; long-term post-core track.
- Window event loop/message bus, surface/swapchain handle contract, core graphics math, and
  layered rasterizer versus FFI-backed graphics (Vulkan/Metal/WebGPU/SDL/GLFW).
- Text/UTF-8 validation, string slices, formatting, regex/lexer helpers, filesystem/process
  APIs, concurrency/tasks/structured concurrency, and minimal reflection/derive/macros.
- Standard-library packaging and ownership per ecosystem track (bundled stdlib versus
  Gresik packages).
