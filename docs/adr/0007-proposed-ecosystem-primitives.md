# 0007 — Proposed ecosystem primitives (coverage-first, Phase 7)

**Status:** Proposed (not implemented)  
**Roadmap milestone:** Phase 7 — Advanced language and ecosystem (proposed)

## Context

The accepted baseline covers Phases 0–3 (ADR 0001–0006): an initial frontend, typed
core, multi-file modules, MIR/Cranelift backend, and native linking. Ownership,
OOP code generation, Gresik, incremental compilation, and the standard library remain
unimplemented. This ADR records the long-term coverage-first ecosystem scope so the
boundary is explicit without implying that any of it exists.

## Decision (proposal only)

Record the following as **proposed / planned**, coverage-first scope in
`docs/LANGUAGE_SPEC.md` §15, `docs/ROADMAP.md` Phase 7, and the open decisions in
`docs/DECISIONS.md`. None is implemented, mature, audited, or part of the current
grammar (ADR 0002) or compiler pipeline.

- **Memory management and layout foundations:** compile-time ownership/move,
  shared/exclusive borrowing, and region/lifetime inference; explicit
  `packed`/C-compatible struct layout, alignment, `ptr + len` slices, and
  non-allocating views/spans; pluggable allocators (arena/bump, pool, global)
  that compose with `@NoHeap` verification; explicit `unsafe`/C ABI FFI boundary
  for OS/hardware interop.
- **Packet and networking primitives:** explicit endianness and bit-level views
  (big/little endian read/write, safe bitfields/masking); zero-copy buffers (ring
  buffers, scatter-gather/vectored I/O, async-safe slices); non-blocking sockets
  and evented I/O (`epoll`/`kqueue`/`IOCP`/`io_uring`) plus optional raw socket,
  `pcap`, and TUN-TAP boundaries for L2/L3 packets; monotonic clock,
  deadlines/timeouts, bounded channels, backpressure, and cancellation;
  state-machine ergonomics (enums + pattern matching or coroutines/generators for
  incremental protocol parsers). Protocol priority: HTTP/1.1 first; TLS 1.2/1.3
  and HTTP/3/QUIC may use FFI/native bindings rather than hand-rolled crypto;
  deprecated TLS 1.0/1.1 is an isolated legacy note only.
- **Advanced math:** numeric/scientific track (fixed-width integers/floats,
  complex numbers, arbitrary precision `BigInt`/`BigDecimal`/rational, operator
  overloading, multidimensional slicing/indexing, broadcasting rules, mutable-view
  vs copy semantics, SIMD/BLAS/GPU FFI hooks); formal verification/proof track as
  a later post-core track (dependent or refinement types such as length-indexed
  vectors or predicate-constrained integers, a small deterministic proof-checker
  kernel, and a tactic/elaborator/metaprogramming DSL).
- **Window building and graphic drawing foundations:** event loop and
  callback/message bus; surface/swapchain handle contract; core graphics math;
  layered drawing with a minimal software rasterizer and thin FFI-backed
  command-buffer/shader abstractions.
- **General ecosystem basics:** UTF-8/text/encoding, filesystem/process,
  concurrency and synchronization, minimal reflection/derive/macros and test
  harness, and composable `Result`/error handling rather than hidden null/panic.

Constraints preserved: native AOT, no VM, no GC, zero implicit/hot-path reference
counting, explicit `unsafe` boundaries, no hidden allocation in verified
`@NoHeap` functions, and honest status labels.

## Consequences

- Every item remains an unchecked Phase 7 item labelled proposed/planned; nothing
  here is an implementation claim.
- Each sub-track requires its own accepted ADR, syntax/ABI specification,
  positive and negative tests, diagnostics, and audit before leaving proposed
  status.
- `docs/DECISIONS.md` records the open decisions and clarification 11, which
  flags the unresolved tension between explicit `shared`/`weak` ARC in the
  language design and the zero-hot-path-reference-counting rule.
