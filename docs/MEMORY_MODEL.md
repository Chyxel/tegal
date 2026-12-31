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

Unknown is not equivalent to no-heap.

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
