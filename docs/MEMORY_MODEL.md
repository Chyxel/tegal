<p align="center">
  <img src="../resources/assets/icons/svg/tegal-ikon.svg" alt="Tegal" width="40" height="40">
</p>

# Tegal Memory Model

## 1. Goals

Tegal aims to provide safe memory management without a garbage collector or mandatory manual
allocation/deallocation. Safe code must obey statically checked ownership and lifetime rules.

## 2. Storage categories

### Stack

Frame-bound storage. Values cannot escape the lifetime of their owning frame unless moved
to a valid longer-lived storage location through an explicit, safe operation.

### Heap

Dynamically allocated storage. Allocation is reclaimed when ownership ends, using deterministic
destruction. The compiler must not silently introduce heap allocation into a verified no-heap path.

Phase 4 status (ADR 0011): `new` explicitly allocates zero-initialized heap storage through
the runtime helper `tegal_alloc`; the block is never freed, and there is no GC, reference
counting, or deterministic destruction yet. Ownership, borrowing, and destruction below are
Phase 5 targets and are not implemented. Receiver accesses run a runtime null check
(`tegal_null_check`) that terminates the process with exit status 1, so the current subset
is a runtime-checked boundary rather than a memory-safety guarantee.

### Inline

A value stored directly inside another value or aggregate, with no separate allocation for
that value. Inline does not mean “no memory”; it means no separate heap object allocation.

### Static

Program-lifetime storage. Initialization order, mutability, synchronization, and shutdown
semantics must be specified.

## 3. No-heap guarantee

A no-heap function is a transitive contract over all reachable operations, including compiler
generated code and library calls. It must exclude dynamic allocation, hidden boxing, and calls
that may allocate.

The compiler should distinguish:
- Proven no-heap.
- May allocate.
- Unknown/unverified.

Unknown is not equivalent to no-heap. `@NoHeap` and no-heap verification are not
implemented yet; in the Phase 4 subset `new` is an explicit allocation that a future
verified no-heap function must not perform.

## 4. Ownership

Every owned resource has a clear owner. Moving transfers ownership and invalidates the old
binding. Destruction occurs once when ownership ends.

Implicit inference is allowed only when semantics are unambiguous. Explicit `move` is available
to make transfers clear.

## 5. Borrowing

- Shared borrows permit read access.
- Exclusive mutable borrows permit mutation and exclude overlapping borrows.
- A borrow cannot outlive its owner.
- Reborrowing and field-sensitive borrowing require explicit rules.
- Lifetimes/regions are inferred internally; advanced annotations may be introduced only if needed.

## 6. Shared ownership

`shared` uses ARC. `weak` does not contribute to the strong count. ARC is not tracing GC:
strong cycles can leak and must be broken using weak references or explicit design.

The language must distinguish thread-safe shared ownership from non-thread-safe local shared
ownership. Atomic reference counts have different costs and semantics.

Status: explicit `shared`/`weak` ARC is a design target and is not implemented. `AGENTS.md`
rule 6 forbids implicit or hot-path reference-counting overhead, so any concrete ARC runtime
requires an explicit ADR; the hot-path budget remains open in `docs/DECISIONS.md`.

## 7. Destruction and failure

Specify drop order for fields and locals, partial initialization cleanup, destructor restrictions,
panic during destruction, and unwinding/abort behavior. A destructor must not run twice.

## 8. Unsafe code

Raw pointers, manual allocation, FFI, and operations outside static proof are confined to
`unsafe` boundaries. Safe abstractions must document and uphold invariants.

## 9. Safety test matrix

Must reject:
- Use-after-move.
- Use-after-free.
- Dangling borrow.
- Overlapping mutable/shared borrow.
- Double destruction.
- Read before initialization.
- Data race in safe code.
- Stack reference escaping its frame.
- Heap allocation in verified no-heap code.

Must accept:
- Multiple shared borrows.
- One exclusive borrow with no overlapping borrow.
- Valid move into longer-lived ownership.
- Valid inline aggregate storage.
- Valid static immutable data.
- Explicit shared ownership with weak-cycle breaking.

### Proposed additions for ecosystem primitives (not implemented)

Must reject once the corresponding proposed features exist:
- Borrowed view/span or `ptr + len` slice outliving its backing storage or escaping across an
  unsafe boundary without a documented contract.
- Access violating declared alignment or packed/C-compatible layout rules.
- Any allocating call (including through a pluggable allocator) in a verified no-heap
  function.
- Unsafe FFI call outside an explicit `unsafe` boundary.

## 10. Layout and representation foundations (proposed)

Status: **proposed / planned** — not implemented, not audited. Exact syntax and attributes are
open decisions in `docs/DECISIONS.md` and are not in the frozen grammar of ADR 0002.

- Explicit layout control: `packed` or C-compatible struct layout, alignment, and explicit
  field/object representation where it affects FFI, serialization, or code generation.
- `ptr + len` slices and non-allocating views/spans over existing storage. Safe views carry
  lifetime/region bounds, cannot outlive their backing storage, and do not silently allocate.
- Layout directives are part of the ABI and must be documented when crossing an FFI boundary.

## 11. Pluggable allocators (proposed)

Status: **proposed / planned** — not implemented, not audited.

- Allocator interfaces: arena/bump allocators for frame and packet workloads, pool
  allocators, and a global allocator.
- Allocator use is explicit and visible to `@NoHeap` verification. A verified no-heap
  function cannot call an operation that may allocate through an allocator; using
  stack/inline/static storage through a non-allocating view can remain no-heap.
- No hidden allocation and no implicit reference counting (`AGENTS.md` rules 5–6). Arena and
  pool reclamation must be deterministic and documented; allocator/OS boundaries stay inside
  `unsafe`.

## 12. Unsafe and C ABI FFI boundary (proposed)

Status: **proposed / planned** — not implemented, not audited.

- Explicit `unsafe` blocks and C ABI annotations delimit OS and hardware interop.
- Data crossing the boundary uses documented C-compatible layout and ABI; pointer validity,
  alignment, ownership, and error conventions are documented by the safe wrapper.
- Raw socket/`pcap`/TUN-TAP access, graphics command buffers, and GPU/OS bindings use this
  boundary rather than weakening safe code.
