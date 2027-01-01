# ADR 0013 — Escape analysis and automatic stack placement (Phase 5)

- **Status:** Accepted (implemented in MIR and the Cranelift backend)
- **Date:** Phase 5
- **Related:** [0005](0005-mir-cranelift-codegen-and-linker.md),
  [0011](0011-oop-object-model.md), [0012](0012-initial-memory-safety-analysis.md),
  [`../MEMORY_MODEL.md`](../MEMORY_MODEL.md)

## Context

ADR 0012 added a static memory-safety analysis in `tegal-typeck::safety` that rejects
invalid programs but leaves every `new` expression allocating through the runtime
`tegal_alloc` helper. Phase 5 lists "escape analysis and stack placement" as a separate
deliverable, and the accepted decision "stack/heap placement must preserve lifetimes"
requires that placement never shortens an object's observable life.

This ADR records the smallest coherent slice that moves provably frame-confined objects
out of the heap without changing source-level semantics or claiming the full Phase 5
exit gate.

## Decision

### 1. Where the analysis runs

Escape analysis lives in `tegal-mir::escape` and runs at the end of MIR lowering,
immediately before the unit is returned. It classifies every `NewObject` instruction on
the completed, typed MIR unit, so it sees exactly what code generation sees. MIR gains a
`MirObjectStorage` field on `NewObject` (`Heap`, the default chosen by lowering, or
`Stack`), and the MIR dump prints `new heap …` or `new stack …`.

### 2. Parameter escape summaries

The unit is closed: `MirCallee` only names functions defined in the same unit, so call
targets are fully known.

- For every function and each reference-typed parameter position, the analysis computes
  whether that parameter may escape.
- A parameter escapes when a value that may alias it is stored into a field
  (`StoreField`) or global (`StoreGlobal`), returned, or passed to a callee position whose
  own summary escapes.
- Aliasing is tracked flow-insensitively through `Copy`, `Cast`, and `LoadField` of a
  reference. A reference field may point back at its owner, so a loaded reference is
  treated as possibly aliasing the receiver.
- Summaries are computed to a fixed point over all functions in the unit, including
  constructors and synthetic dispatchers. An unknown callee or an out-of-range position
  is treated as escaping.

### 3. Allocation classification

A `NewObject` keeps heap storage unless both hold:

1. The allocation sits in a basic block that is not on a control-flow cycle (including
   self-loops). A frame slot is reserved once per invocation, so a site that can execute
   more than once per call would reuse one slot for several live objects.
2. The allocated reference does not escape: no local that may alias it is stored into a
   field or global, returned, or passed to an escaping parameter position.

The second condition is checked with the same alias closure (copies, casts, and
reference field loads) starting from the allocation's destination local.

### 4. Code generation

- `MirObjectStorage::Heap` keeps the existing behaviour: call `tegal_alloc` and write the
  type-id header.
- `MirObjectStorage::Stack` reserves a Cranelift explicit stack slot sized for the whole
  object, zero-initializes the slot 8 bytes at a time, and writes the same 8-byte type-id
  header. No allocator call is emitted.
- Both storage classes produce the same header, field layout, null-check behaviour, and
  dispatch behaviour; the only observable difference is that the memory is released with
  the frame instead of never being released.
- A stack object whose size is zero or not a multiple of 8, or that cannot be addressed
  with a 32-bit slot offset, is a backend error rather than silent miscompilation.

## Consequences

- Non-escaping objects no longer call the heap allocator; the CLI tests build and run a
  program that allocates an object inside a method and never stores it anywhere.
- Escaping allocations are unchanged: objects that are returned, stored into fields or
  globals, passed to functions that let them escape, or allocated in loops stay on the
  heap through `tegal_alloc`.
- Semantics are preserved because no deallocation or destructor exists yet: an object
  whose reference cannot outlive its frame behaves identically whether the frame slot or
  a never-freed heap block holds it. Once deterministic destruction is added, stack
  placement and destruction must be defined together.
- The analysis is deliberately conservative: escaping through a field stored into a
  stack object, reborrowing, region inference, and partial escape are not modelled, so
  some frame-confined objects still use the heap.
- Still unimplemented in Phase 5: deterministic destruction and heap deallocation,
  inline and static storage, explicit ARC/weak references, raw-pointer/FFI rules, and
  lifetime/region inference. No memory-safety claim beyond the ADR 0012 static subset and
  this placement optimization is made.
- Tests: `crates/tegal-mir/tests/mir.rs` covers stack selection for a non-escaping object
  and heap selection for returned, escaping-argument, and loop allocations;
  `crates/tegalc/tests/cli.rs` builds and runs a native program using stack-placed
  objects.
