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
| Build/package manager implementation | Tegal, after self-hosting (Phase 9; deferred from Phase 6; ADR 0014) |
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
   `tegal_alloc` (zero-initialized, no GC or implicit reference counting; ADR 0021 adds
   opt-in `shared`/`weak` runtime helpers only for explicit bindings; ADR 0016 adds
   `tegal_free` for deterministic release of non-escaping explicit `heap` locals and
   ADR 0017 releases them at every lexical scope exit, while escaping heap objects are
   still never freed) and receiver
   null checks through `tegal_null_check` (terminates with exit status 1 on a null reference;
   ADR 0011). The runtime is not verified no-heap and does not justify memory-safety claims;
   the initial Phase 5 subset (ADR 0012) is a static analysis only and does not change the
   runtime, allocations, or deallocation; ADR 0013 later selects frame stack slots for
   `new` objects that provably cannot outlive their frame, so `tegal_alloc` is called only
   for escaping allocations.
9. **Multi-file builds use explicit source lists, not source paths.** Each source file passed
   to a `tegalc` command is a module; type identity is `<package>.<Name>`, imports are
   single-type, and non-public top-level types cannot be referenced across modules
   (`docs/adr/0006-multi-file-modules.md`). Member-level visibility is enforced in the
   type checker: `private` is limited to the declaring type, the default level
   to the declaring source module, `protected` to the declaring module and subclasses in
   any module (ADR 0011), and `public` to any module where the type is accessible
   (`TGL-E2019`, `docs/adr/0008-member-visibility.md`). Source-set and dependency
   discovery from project layout belongs to Gresik.
10. **Proposed ecosystem primitives are coverage-first and unimplemented.** The Phase 7
   primitives recorded in `docs/LANGUAGE_SPEC.md` §15, `docs/ROADMAP.md`, and proposed ADR
   0007 (layout/allocators, packet/networking, window/graphics, numeric and formal-proof
   math, general ecosystem basics) are **proposed / planned**, not implemented, mature, or
   audited. They preserve the no-GC, no-implicit-reference-counting, explicit-`unsafe`/C-ABI
   boundary, and `@NoHeap` rules and must stay labelled proposed/planned in every document.
11. **Explicit ARC is an opt-in exception narrowed by ADR 0021.** `docs/LANGUAGE_SPEC.md`
   §11 and `docs/PRD.md` FR-MEM-004 describe explicit `shared`/`weak` ARC as a design
   target, while `AGENTS.md` rule 6 forbids implicit or hot-path reference-counting
   overhead. ADR 0021 reconciles them with a narrow exception: only `shared`/`weak`
   local bindings of non-nullable class types emit retain/release/downgrade/upgrade
   operations and non-atomic C runtime counts; ordinary objects are never referenced
   and those hot paths stay count-free. It is partial: shared fields/parameters/returns,
   destructors at zero strong count, cycle collection, and thread-safe atomic ownership
   require further design and a new ADR for the atomic/thread-safe variant.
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
   runtime, enum payloads, exceptions, and GC/reference counting remain
   unimplemented (user-defined destructors are covered by the Phase 5 `drop()` protocol,
   ADR 0020). Non-nullable reference fields without initializers are zero-initialized
   to null and caught by the runtime null check, not statically; Phase 4 is not a
   memory-safety claim.
15. **Phase 5 begins with a static memory-safety analysis subset (ADR 0012).** Locals with
   an explicit type may be declared without an initializer and are checked for definite
   assignment (`TGL-E2022`); `var` and `final` still require initializers. Explicit `move`
   on a local invalidates the source until reassignment (`TGL-E2023`, `TGL-E2024`), and
   `borrow`/`borrow mut` declarations create shared/exclusive borrow bindings of local
   class/interface values whose active regions are inferred from last use within the
   declaring block (ADR 0018), with overlapping or conflicting use rejected
   (`TGL-E2025`, `TGL-E2026`). `@NoHeap` is verified transitively for concrete methods
   and preserved by overrides (`TGL-E2027`), and whole-program inference covers
   unannotated concrete helpers (ADR 0019) plus abstract/interface declarations whose
   effective concrete implementations are all proven (ADR 0023). The analysis runs in `tegal-typeck::safety`
   after HIR lowering and does not change MIR or code generation: `move` and borrow
   bindings remain ordinary references at runtime. Escape analysis in `tegal-mir` adds
   interprocedural parameter escape summaries and selects frame stack storage instead of
   `tegal_alloc` for `new` objects that provably cannot outlive their frame (ADR 0013).
   Abstract/interface `@NoHeap` contracts are accepted and must be preserved by
   overrides, implementations, and interface refinements (`TGL-E2027`). Methods annotated
   `@Unsafe` (including abstract/interface contract declarations) require call sites to
   be inside an `unsafe { ... }` block or another `@Unsafe` method (`TGL-E2028`);
   overrides, implementations, and interface refinements must preserve `@Unsafe`,
   `@Unsafe` cannot be combined with `@NoHeap`, and `@NoHeap` methods reject `unsafe`
   blocks. Raw-pointer and C ABI FFI operations exist in the initial ADR 0022 subset:
   `ptr<T>`/`ptr<const T>` types, `&`/`&mut` address-of on locals, `*` dereference read
   and write, pointer null assignment/comparison, `ptr<T>` to `ptr<const T>` conversion,
   and bodyless static class methods annotated `@Extern("symbol")` with C ABI-compatible
   signatures, linked from native objects passed with `tegalc build --object`. Every
   raw-pointer operation and `@Extern` call requires an `unsafe` block or `@Unsafe`
   method (`TGL-E2028`); `@Extern` is implicitly `@Unsafe` and cannot be combined with
   `@NoHeap`. ADR 0024 extends that subset with explicit `as` casts (integer
   narrowing/widening in safe code, and C ABI-compatible pointer casts between C
   ABI-compatible pointees or to `isize`/`usize` in `unsafe`), scaled pointer
   arithmetic and compound pointer assignment,
   `ptr<T> - ptr<T>` element distance, and unsigned pointer ordering comparisons, all
   pointer-related forms gated by `unsafe` (`TGL-E2028`, `TGL-E2034`). ADR 0025 adds
   `p[i]` raw-pointer indexing, which desugars to a dereference of pointer addition and
   is usable as a read or an assignment target in `unsafe` code (`TGL-E2028`,
   `TGL-E2034`). ADR 0026 adds address-of a pointer index (`&p[i]`/`&mut p[i]` producing
   `ptr<const T>`/`ptr<T>` element addresses without a load or store, gated by `unsafe`;
   `&mut` through `ptr<const T>` rejected with `TGL-E2034`). ADR 0027 adds address-of an
   instance field (`&obj.field`/`&mut obj.field` producing `ptr<const T>`/`ptr<T>` via a
   new `FieldAddress` MIR instruction, gated by `unsafe`; implicit `this`
   fields rejected with `TGL-E2034` and `&mut` on `final` fields rejected with
   `TGL-E2008`). ADR 0028
   adds address-of a dereference (`&*p`/`&mut *p` yielding the pointer value itself as
   `ptr<const T>`/`ptr<T>` with no load or store and no new MIR instructions, gated by
   `unsafe`; `&mut` through `ptr<const T>` and non-pointer dereference operands rejected
   with `TGL-E2034`). ADR 0029 adds explicit floating-point casts between the integer
   family and `float`/`double` and between `float` and `double` in safe code, with
   float-to-integer casts truncating toward zero and saturating (pointer-to-float and
   float-to-pointer casts stay rejected). ADR 0030 adds address-of a static field
   (`&Type.field`/`&mut Type.field` producing `ptr<const T>`/`ptr<T>` through a new
   `GlobalAddress` MIR instruction, gated by `unsafe`; `&mut` on `final` static fields
   rejected with `TGL-E2008`). ADR 0031 adds extern data globals: `@Extern("symbol")`
   static class fields with C ABI-compatible scalar/pointer types and no initializer are
   declared as imported C data symbols (`Linkage::Import`, never defined by the Tegal
   object) and read, written, and addressed through the existing static-field global
   path under the `unsafe` gate (`TGL-E2028`; `final` writes and `&mut` rejected with
   `TGL-E2008`; non-static/initialized/non-class/non-C-ABI fields rejected with
   `TGL-E2034`). ADR 0032 rejects returning the direct address of a local variable
   (`&local`/`&mut local`, optionally through a value cast) with `TGL-E2034` even inside
   `unsafe`; ADR 0033 extends that rejection to a local address held in local variables,
   copies, casts, and pointer arithmetic with a flow-insensitive per-function taint that
   never clears on reassignment and does not cross calls; ADR 0036 extends that taint
   through field, static-field, extern-global, dereference, and pointer-index stores
   (per-`FieldId` field set and per-unit indirect flag, never clearing), so loading and
   returning a stored local address is rejected with `TGL-E2034` too. ADR 0034
   adds opaque `ptr<void>`/`ptr<const void>` C `void *` raw pointers: accepted as
   copyable, comparable, castable, and C ABI-compatible pointer types, while dereference,
   indexing, address-of a dereference or index, and pointer arithmetic on them are
   rejected with `TGL-E2034` until cast to a typed pointer, and no implicit conversion
   between `ptr<void>` and typed pointers is added. Boolean and
   reference casts, function pointers,
   variadic declarations, extern data beyond C ABI-compatible scalar/pointer static
   fields, inline assembly, C layout/struct rules, array
   types, and pointer lifetime/validity tracking beyond those returned-local-address rejections remain
   unimplemented; raw pointers are unchecked boundary
   values that can dangle or go out of bounds, so this subset is not a full
   memory-safety claim. Full lifetime/region inference beyond last-use borrow regions,
   reclamation of escaping heap objects, inline aggregate
   embedding and static object storage, and complete ARC/weak coverage remain
   unimplemented. Deterministic
   deallocation of non-escaping explicit `heap` locals is implemented through the runtime
   `tegal_free` helper (ADR 0016), released at every lexical scope exit (nested blocks,
   loops, `return`, `break`, and `continue`) when the allocation cannot escape the
   function or its declaring scope (ADR 0017). Explicit local
   `stack`/`heap`/`inline` storage modifiers on `new` declarations are implemented in
   ADR 0015: `heap` pins dynamic allocation, while `stack`/`inline` pin frame storage and
   are rejected when escaping or repeating (`TGL-E2029`, `TGL-E2030`). Whole-program
   `@NoHeap` inference (ADR 0019) proves unannotated allocation-free helpers from
   `@NoHeap` bodies, and ADR 0023 extends it to unannotated bodyless abstract/interface
   declarations with at least one concrete implementation when every effective concrete
   implementation is proven; declarations with no concrete implementation remain unproven,
   and explicit contracts on abstract/interface declarations remain unchanged.
   A deterministic user-defined destructor protocol (ADR 0020) lets a class declare
   compiler-invoked `void drop()`: non-escaping allocations run the derived-first
   destructor chain at scope exit before any `tegal_free` release, while invalid
   declarations and direct calls are rejected (`TGL-E2031`). Every destructor in the
   chain must keep its receiver (`this`) from escaping; a destructor that stores,
   returns, or passes `this` to an escaping helper or virtual call disqualifies the
   allocation from destruction, release, and frame placement (ADR 0035).
   Explicit `shared`/`weak` local bindings (ADR 0021) add an opt-in ARC subset: `shared`
   local bindings retain on aliasing and release at scope exit, `weak` bindings downgrade
   from shared and support `upgrade()` null checks, counts are non-atomic runtime
   integers confined to explicit bindings, and ordinary objects remain unreferenced
   (`TGL-E2032`, `TGL-E2033`). Shared fields/parameters/returns, destructors at zero
   strong count, cycle collection, and thread-safe atomic ownership remain unimplemented.
16. **Gresik is deferred to the end of the roadmap and implemented in Tegal (ADR 0014).**
   Gresik was originally Phase 6 immediately after memory safety and planned as a Rust
   workspace tool (`tools/gresik/`). It is now Phase 9, after Tegal self-hosting (Phase 8),
   so the build system and package manager are written in Tegal itself instead of depending
   on a Rust bootstrap implementation. Intervening phases were renumbered: incremental
   compilation is Phase 6, advanced language and ecosystem is Phase 7, and Tegal
   self-hosting is Phase 8. No Gresik implementation exists yet in any language; Rust
   `tegalc` remains the compiler bootstrap.

## Open decisions

- Final grammar and exact keywords.
- Inline aggregate embedding (fields stored inside an enclosing object's layout) and
  storage classes beyond `new`-initialized local declarations (ADR 0015 fixes the current
  declaration-modifier subset). Static object initialization syntax/order is decided and
  planned (not implemented): `static Class name = new Class(...);` is a class field
  initialized in declaration order at program start before `main` (S1 in
  [PHASE5_PLAN.md](PHASE5_PLAN.md)).
- Final object representation and ABI beyond the Phase 4 subset in ADR 0011 (including
  virtual tables, calling convention, and symbol mangling).
- Raw-pointer and C ABI FFI rules beyond the ADR 0022/ADR 0024/ADR 0025/ADR 0026/ADR 0027/ADR 0028/ADR 0029/ADR 0030/ADR 0031/ADR 0032/ADR 0033/ADR 0034/ADR 0036 subsets: function
  pointers, variadic extern declarations, extern data beyond C ABI-compatible
  scalar/pointer static fields, C struct/layout ABI
  across FFI, pointer lifetime/validity tracking beyond the ADR 0032/ADR 0033/ADR 0036
  returned-local-address rejections, and inline assembly.
- Destructor details beyond the ADR 0020 subset. Decided and planned (not implemented):
  reference fields are owning (storing a reference into a field transfers ownership;
  the source local becomes unusable), an owner's own `drop()` chain runs first and then
  its reference fields are dropped in reverse declaration order and derived-before-base;
  panic/abort behavior is abort-only (`tegal runtime error: ...` and `exit(1)`, no
  unwinding and no destructor calls on abort); partially initialized objects are never
  dropped and null/uninitialized fields are skipped.
- Nullability representation and flow narrowing.
- Generic constraints, variance, and specialization.
- Exception/result model, including proposed composable `Result`/error values rather than
  hidden null/panic (not implemented).
- Thread-safe/atomic ARC variant design (ADR 0021 implements only local non-atomic
  reference counts). Decided: deferred to Phase 7 threads; existing `shared`/`weak`
  counts stay documented single-thread-only until then.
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
  `tegal_null_check` boundary (ADR 0011) and the explicit `shared`/`weak` runtime helpers
  (ADR 0021), and how the C runtime evolves for destructors at zero strong count and
  escaping-object reclamation.
- Explicit ARC/weak extension beyond ADR 0021: shared fields/parameters/returns,
  destructors at zero strong count, cycle handling, and thread-safe atomic ownership
  (see clarification 11).
- Struct value construction syntax (positional `new Point(x, y)`, field-wise literal, or
  both), struct layout/ABI, and whether structs gain methods later (ADR 0009 currently
  allows fields only).
- Enum payload-carrying variants, explicit discriminant values, `switch`/pattern matching,
  enum helper operations, and enum printing/formatting (representations today are bare
  ordinals; ADR 0009).

### Open decisions for proposed ecosystem primitives (Phase 7)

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
