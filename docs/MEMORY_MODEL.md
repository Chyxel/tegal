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

Status (Phase 5 partial, ADR 0013, ADR 0015): escape analysis automatically places
non-escaping `new` objects in a frame slot; explicit `stack` pins a local `new`
declaration to a frame slot and is rejected with `TGL-E2030` when the reference escapes
the declaring function or the allocation sits in a block that may execute more than once.

### Heap

Dynamically allocated storage. Allocation is reclaimed when ownership ends, using deterministic
destruction. The compiler must not silently introduce heap allocation into a verified no-heap path.

Phase 5 status (ADR 0011, ADR 0012, ADR 0013): `new` allocates zero-initialized storage; an
object that provably cannot outlive its frame is placed in a frame stack slot by escape
analysis (ADR 0013), and every other `new` calls the runtime helper `tegal_alloc`. Heap
blocks that escape are never freed, and there is no GC or implicit reference counting;
explicit `shared`/`weak` local bindings use opt-in counts (ADR 0021, §6).
ADR 0016 adds deterministic deallocation through
`tegal_free` for explicit `heap` locals; ADR 0017 extends this to scope-exact release at
every lexical scope exit (nested blocks, loops, `return`, `break`, and `continue`) when
the allocation cannot escape the function or its declaring lexical scope. Escaping heap
objects, automatic heap placements, and objects whose reference is copied to an
outer-scope local are still never reclaimed. ADR 0020 adds a deterministic user-defined
destructor protocol: a non-escaping allocation whose class (or a base class) declares
`void drop()` runs its derived-first destructor chain at scope exit, before any
`tegal_free` release; escaping allocations never run destructors. Explicit `heap` local
storage modifiers (ADR 0015) pin an allocation to
`tegal_alloc` so escape analysis never moves it to a frame slot; explicit `stack` and
`inline` modifiers are rejected when the reference escapes or the allocation may repeat
(`TGL-E2030`). The initial Phase 5 static analysis (ADR 0012) rejects reads before
definite assignment, use after explicit `move`, overlapping or conflicting lexical
borrows, and allocation/unverified calls inside `@NoHeap` methods. Receiver accesses still
run a runtime null check (`tegal_null_check`) that terminates the process with exit status
1, so the current subset is a runtime-checked boundary rather than a full memory-safety
guarantee.

### Inline

A value stored directly inside another value or aggregate, with no separate allocation for
that value. Inline does not mean “no memory”; it means no separate heap object allocation.

Status (Phase 5 partial, ADR 0015): `inline` is accepted as an explicit local storage
modifier for `new` declarations and currently uses the same zero-initialized frame slot
as `stack` with the same escape and repeat-execution rejection (`TGL-E2030`). Embedding a
value's fields inside another object's layout is not implemented.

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

Unknown is not equivalent to no-heap. Phase 5 (ADR 0012) implements `@NoHeap` on concrete
methods and as a contract on abstract/interface methods: the type checker verifies the
method body transitively and rejects `new`, constructor/`super(...)` calls, builtin
`print`/`println` calls, calls to methods not proven allocation-free or explicitly
annotated `@NoHeap`, overrides/implementations that drop the annotation, and interface
methods that drop an inherited `@NoHeap` contract (`TGL-E2027`). Calls through a
`@NoHeap` abstract/interface contract are accepted because implementations are required
to preserve it. Whole-program inference over concrete helpers (ADR 0019) and over
unannotated bodyless abstract/interface declarations whose effective concrete
implementations are all proven (ADR 0023; no concrete implementation remains unproven)
is implemented; separate-compilation summaries and runtime/library verification are not
implemented; the minimal C runtime remains unverified.

## 4. Ownership

Every owned resource has a clear owner. Moving transfers ownership and invalidates the old
binding. Destruction occurs once when ownership ends.

Implicit inference is allowed only when semantics are unambiguous. Explicit `move` is available
to make transfers clear.

Status (Phase 5 subset, ADR 0012, ADR 0013): explicit `move` on a local binding is parsed and
checked; using the source before reassignment reports `TGL-E2024`, and non-local move
targets report `TGL-E2023`. Escape analysis in `tegal-mir` uses interprocedural parameter
escape summaries to choose frame stack storage for `new` objects whose reference cannot
outlive the frame; objects that are returned, stored into fields or globals, passed to
escaping parameter positions, or allocated in a control-flow cycle stay on the heap.
Implicit move inference and move into longer-lived storage are not implemented;
deterministic destruction of non-escaping explicit `heap` locals is implemented in MIR
(ADR 0016, ADR 0017); code generation treats `move` as a copy.

## 5. Borrowing

- Shared borrows permit read access.
- Exclusive mutable borrows permit mutation and exclude overlapping borrows.
- A borrow cannot outlive its owner.
- Reborrowing and field-sensitive borrowing require explicit rules.
- Lifetimes/regions are inferred internally; advanced annotations may be introduced only if needed.

Status (Phase 5 partial, ADR 0012, ADR 0018): `borrow [mut] [Type|var] name = owner;`
declares a shared or exclusive borrow of a local class/interface binding, visible only
inside its declaring block. Multiple shared borrows are accepted; any overlapping exclusive
borrow or conflicting use reports `TGL-E2025`; invalid declaration or use of a borrow
binding reports `TGL-E2026`. Shared borrows permit field reads only, exclusive borrows
permit field reads/writes and method calls. Borrow regions are inferred from last use at
statement granularity: a borrow ends after the last statement of its declaring block that
uses it, and a loop that uses a borrow keeps the region live across the whole loop.
Interprocedural or field-sensitive regions, field splitting, reborrowing, explicit region
annotations, and runtime borrow tracking are not implemented.

## 6. Shared ownership

`shared` uses ARC. `weak` does not contribute to the strong count. ARC is not tracing GC:
strong cycles can leak and must be broken using weak references or explicit design.

The language must distinguish thread-safe shared ownership from non-thread-safe local shared
ownership. Atomic reference counts have different costs and semantics.

Status (Phase 5 partial, ADR 0021): explicit `shared` and `weak` local bindings of
non-nullable class types are implemented as an opt-in ARC subset. Ordinary objects are
never reference-counted, and no retain/release operations are emitted for ordinary
allocation, copying, parameter passing, returns, field access, or method calls. A
`shared` binding is initialized from `new Class(...)` or another `shared` binding
(retaining one strong reference), and `shared` assignment accepts only simple `=` from
`new` or another `shared` binding (evaluating the new value first, then releasing the old
reference). A `weak` binding is initialized from a `shared` binding, does not increment
the strong count, and supports only `upgrade()`; an upgrade returns a nullable temporary
strong reference that is released after the enclosing statement or condition and may
only be compared with `null` in this subset (`TGL-E2033` for wider uses). Invalid
declarations, initializers, and assignments report `TGL-E2032`, and classes with a
`drop()` in their inheritance chain cannot be allocated as `shared` (`TGL-E2032`).
Bindings release at their lexical scope exit in reverse declaration order (normal
blocks, branches, loops, before `return`, and before `break`/`continue`). The runtime
keeps non-atomic `int64` strong/weak counts in a `[strong][weak][payload]` heap block;
counts are plain integers because this subset has no threads. Strong cycles leak and
must be broken with weak references or explicit design; weak handles keep the block
allocated until released, and `upgrade()` returns null after the last strong release.
The `AGENTS.md` rule 6 exception is recorded in ADR 0021: reference counting is allowed
only for explicit `shared`/`weak` bindings and never on ordinary hot paths. Shared
fields/parameters/returns/arrays/interfaces, destructors at zero strong count, cycle
collection, and a thread-safe/atomic variant are not implemented.

## 7. Destruction and failure

Specify drop order for fields and locals, partial initialization cleanup, destructor restrictions,
panic during destruction, and unwinding/abort behavior. A destructor must not run twice.

Status (Phase 5 partial, ADR 0016, ADR 0017, ADR 0020): non-escaping explicit `heap`
locals are released deterministically through `tegal_free` at their lexical scope exit,
including nested blocks, loops, `return`, `break`, and `continue`; allocations that
escape the function or their declaring scope are removed from release and never freed.
A class may declare the compiler-invoked destructor `void drop()` (ADR 0020); non-escaping
objects whose class or base class declares one run the most-derived-first destructor
chain at scope exit in reverse declaration order, before any `tegal_free` release.
Every destructor in the chain must also keep its receiver (`this`) from escaping:
a destructor that stores, returns, or passes `this` to an escaping helper or virtual
call disqualifies the allocation from destruction, release, and frame placement
(ADR 0035).
Invalid destructor declarations and direct calls are rejected (`TGL-E2031`). There is no
field-by-field drop order, partial-initialization cleanup, panic/unwinding protocol, or
runtime double-destruction check beyond the static confinement rules, and escaping heap
objects remain unreclaimed. Shared objects use scope-exact reference release instead of
`drop()` in the ADR 0021 subset: a class whose inheritance chain declares `drop()` cannot
be allocated as `shared` (`TGL-E2032`), and destructors at zero strong count remain
unimplemented.

## 8. Unsafe code

Raw pointers, manual allocation, FFI, and operations outside static proof are confined to
`unsafe` boundaries. Safe abstractions must document and uphold invariants.

Phase 5 subset status (ADR 0012, ADR 0022, ADR 0024, ADR 0025, ADR 0026, ADR 0027, ADR 0028, ADR 0029, ADR 0030, ADR 0031, ADR 0032, ADR 0033, ADR 0034, ADR 0035, ADR 0036): methods may be annotated
`@Unsafe`, including as contracts on abstract and interface method declarations.
Calling an `@Unsafe` method requires the call site to be inside an `unsafe { ... }`
block or inside another `@Unsafe` method (`TGL-E2028`), and overrides,
implementations, and interface refinements must preserve `@Unsafe`. `unsafe` blocks
are lexically scoped and accepted in any method; ADR 0022 gives them raw-pointer
operations and C ABI FFI declarations: `ptr<T>`/`ptr<const T>` types, `&`/`&mut`
address-of on locals (including parameters), `*` read/write dereference, pointer null
assignment/comparison, `ptr<T>` to `ptr<const T>` conversion, and bodyless static class
methods annotated `@Extern("symbol")` with C ABI-compatible signatures. ADR 0024 adds
explicit `as` casts (integer narrowing/widening in safe code; C ABI-compatible
pointer casts between C ABI-compatible pointees or to `isize`/`usize` in `unsafe`), scaled
pointer arithmetic and compound pointer assignment, `ptr<T> - ptr<T>` element
distance, unsigned pointer ordering comparisons, and (ADR 0025) postfix raw-pointer
indexing `p[i]`, which is defined as `*(p + i)`, yields the pointee as an lvalue for
reads and writes, and rejects non-pointer targets, non-C-ABI pointees, non-integer
indices, and writes through `ptr<const T>` (`TGL-E2034`); ADR 0026 adds address-of a
pointer index (`&p[i]`/`&mut p[i]` as the computed element address `p + i`, producing
`ptr<const T>`/`ptr<T>` without loading or storing, and rejecting `&mut` through
`ptr<const T>` with `TGL-E2034`); ADR 0027 adds address-of an instance field
(`&obj.field`/`&mut obj.field` producing `ptr<const T>`/`ptr<T>` from the field's
layout offset through a `FieldAddress` MIR instruction, with no field load or store,
rejecting bare implicit `this` field names (`TGL-E2034`) and `&mut` on `final` fields
(`TGL-E2008`), with address-of static fields added by ADR 0030); ADR 0028
adds address-of a dereference (`&*p`/`&mut *p` yielding the pointer value itself as
`ptr<const T>`/`ptr<T>` with no load or store and no new MIR instructions, rejecting
`&mut` through `ptr<const T>` and non-pointer dereference operands with `TGL-E2034`);
ADR 0029 adds explicit floating-point casts between integer primitives and
`float`/`double` and between `float` and `double` in safe code, with float-to-integer
casts truncating toward zero and saturating, while pointer-to-float, float-to-pointer,
boolean, and reference casts remain rejected (`TGL-E2034`); ADR 0030 adds address-of a
static field (`&Type.field`/`&mut Type.field` producing `ptr<const T>`/`ptr<T>` as the
static field's global slot address through a `GlobalAddress` MIR instruction with no
load or store, rejecting `&mut` on `final` static fields with `TGL-E2008` and
non-field member operands with `TGL-E2034`); ADR 0031 adds extern data globals:
`@Extern("symbol")` static class fields with C ABI-compatible scalar/pointer types and
no initializer are declared as imported C data symbols (`Linkage::Import`, never
defined by the Tegal object) and read, written, and addressed through the existing
static-field global path under the `unsafe` gate, rejecting `final` writes and `&mut`
with `TGL-E2008`, and non-static, initialized, non-class, or non-C-ABI fields with
`TGL-E2034`; ADR 0032 rejects returning the direct address of a local variable
(`&local`/`&mut local`, including parameters and value casts of the address) with
`TGL-E2034` even inside `unsafe`, and ADR 0033 extends that rejection to a local
address held in local variables, copies, casts, pointer arithmetic, and address-of a
dereference or index over such a pointer with a flow-insensitive per-function taint that
never clears on reassignment and does not cross calls. ADR 0036 extends the taint
through field, static-field, extern-global, dereference, and pointer-index stores, so
loading a stored local address and returning it is rejected with `TGL-E2034` as well
(field taint is per `FieldId` declaration and indirect-store taint is per unit; both
never clear). ADR 0034 adds opaque
C `void *` raw pointers (`ptr<void>`/`ptr<const void>`): copyable, comparable,
castable, and C ABI-compatible pointer types whose dereference, address-of
dereference, indexing, address-of index, and pointer arithmetic are rejected with
`TGL-E2034` until cast to a typed pointer.
Every address-of, dereference,
pointer index read or write, indirect write, pointer cast, pointer arithmetic operation,
compound pointer assignment, pointer ordering comparison, extern field access, and
`@Extern` call requires
an `unsafe` block
or `@Unsafe` method (`TGL-E2028`); `@Extern` is implicitly `@Unsafe` and rejected with
`@NoHeap`. External symbols are linked from precompiled objects passed with
`tegalc build --object <PATH>`. Address-taken reference locals and functions that take
an instance-field address conservatively disable
automatic release/drop for reference allocations in the function, so explicit `heap`
objects there are never freed and leak in this subset (see §9). Raw pointers are
unchecked boundary values with no general lifetime or validity tracking beyond the
ADR 0032/ADR 0033/ADR 0036 returned-local-address rejections: they can be null,
dangle, be freed by C, or drift out of bounds through pointer arithmetic or indexing,
and `unsafe` code owns those invariants. Opaque `ptr<void>`/`ptr<const void>`
pointers (ADR 0034) carry no size, alignment, or provenance: they cannot be
dereferenced, indexed, or used in pointer arithmetic until explicitly cast to a typed
pointer. Boolean/reference casts (floating-point casts
added by ADR 0029), array types
and bounds-checked indexing, manual
allocation APIs, inline assembly, function pointers, variadics, extern data beyond C
ABI-compatible scalar/pointer static fields (ADR 0031), pointer lifetime/validity
tracking beyond the returned-local-address rejections of ADR 0032/ADR 0033/ADR 0036,
and C
layout/struct FFI rules remain unimplemented. `@Unsafe` cannot be combined with
`@NoHeap` (`TGL-E2028`), a `@NoHeap` method rejects `unsafe` blocks (`TGL-E2027`), and
all other semantic checks apply inside `@Unsafe` methods.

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

Phase 5 subset coverage (ADR 0012, ADR 0013): the checker currently rejects
read-before-initialization, use-after-move on locals, overlapping borrows, borrows of
moved/uninitialized owners, and heap allocation or unverified calls in `@NoHeap` methods.
It accepts multiple shared borrows, one exclusive borrow, explicit move followed by
reinitialization, shared/exclusive field access, and owner reuse after the last use of a
borrow (last-use borrow regions, ADR 0018). Escape analysis keeps references that
cannot outlive their frame inside the frame instead of the heap. The `@Unsafe`/`unsafe`
call gate and override preservation are checked statically (`TGL-E2028`, ADR 0012), and
the initial raw-pointer/C ABI FFI subset (ADR 0022) rejects every address-of,
dereference, indirect write, and `@Extern` call outside an `unsafe` block or `@Unsafe`
method (`TGL-E2028`), writes through `ptr<const T>` and invalid pointer shapes/uses
(`TGL-E2034`, `TGL-E2005`), and non-C-ABI `@Extern` signatures or symbols (`TGL-E2034`);
ADR 0034 accepts opaque `ptr<void>`/`ptr<const void>` as C ABI-compatible pointers and
rejects dereference, address-of dereference, indexing, address-of index, and pointer
arithmetic on them, plus implicit `ptr<void>` ↔ typed pointer conversions
(`TGL-E2034`, `TGL-E2006`);
ADR 0024 extends the gate to pointer casts, pointer arithmetic, compound pointer
assignment, and pointer ordering (`TGL-E2028`) and rejects invalid casts, pointer
arithmetic on non-C-ABI pointees or mismatched targets, and non-pointer-width
pointer/integer casts (`TGL-E2034`, `TGL-E2006`); ADR 0025 adds postfix `p[i]` indexing
as `*(p + i)` under the same gate and rejects indexing a non-pointer, non-C-ABI
pointees, non-integer indices, and writes through `ptr<const T>` (`TGL-E2034`), and
ADR 0026 adds address-of a pointer index (`&p[i]`/`&mut p[i]` as pointer addition with
no indirect access, `&mut` through `ptr<const T>` rejected, `TGL-E2028`, `TGL-E2034`),
and ADR 0027 adds address-of an instance field (`&obj.field`/`&mut obj.field` as a
`FieldAddress` on the object reference plus the field layout offset, with no field
access, bare implicit `this` field names rejected `TGL-E2034`, and
`&mut` on `final` fields rejected `TGL-E2008`), and ADR 0028 adds address-of a
dereference (`&*p`/`&mut *p` evaluating the pointer operand once and returning the same
pointer value with no indirect access and no new MIR instructions, `&mut` through
`ptr<const T>` and non-pointer dereference operands rejected `TGL-E2034`), and ADR 0029
adds explicit floating-point casts (`int`-family to/from `float`/`double` and `float` to
`double`/`double` to `float` in safe code, with float-to-integer truncation and
saturation, rejecting pointer-to-float and float-to-pointer casts with `TGL-E2034`),
and ADR 0030 adds address-of a static field (`&Type.field`/`&mut Type.field` as a
`GlobalAddress` on the static field's global slot with no load or store, rejecting
`&mut` on `final` static fields `TGL-E2008` and non-field member operands `TGL-E2034`),
and ADR 0031 adds extern data globals (`@Extern("symbol")` static class fields with C
ABI-compatible scalar/pointer types imported as undefined C data symbols, read, written,
and addressed under the `unsafe` gate; `final` writes and `&mut` rejected `TGL-E2008`;
invalid declarations rejected `TGL-E2034`), and ADR 0032 rejects returning the direct
address of a local variable (`&local`/`&mut local`, optionally cast) with `TGL-E2034`
even in `unsafe`; ADR 0033 extends that rejection to a local address held in local
variables, copies, casts, and pointer arithmetic (flow-insensitive per-function taint);
ADR 0036 extends it through field, static/extern-global, dereference, and pointer-index
stores (flow-insensitive per-unit taint);
escape analysis conservatively treats reference operations in pointer-using functions as
escaping. Address-taken reference locals and instance-field addresses are the current
leak case: a function that
takes the address of a reference-typed local, takes the address of an instance field,
or performs reference-typed indirect
loads/stores treats all reference allocations as escaping, so explicit `heap` objects
there keep heap storage and their `FreeObject`/`DropObject` markers are removed; they
are never freed and leak in this subset. Address-of a primitive local does not trigger
this treatment. Raw pointers remain unchecked values without lifetime tracking: use-after-free,
double destruction, dangling cross-frame borrows, dangling raw pointers, data races, and
the remaining raw-pointer/FFI rules (function pointers, variadics, extern data beyond C
ABI-compatible scalar/pointer static fields, inline assembly, C layout rules,
boolean/reference casts, and pointer lifetime tracking beyond ADR 0032/ADR 0033/ADR 0036) remain
unimplemented, so this is not full memory safety. Explicit `shared`/`weak` local bindings (ADR 0021) provide
a partial ARC subset: opt-in non-atomic reference counts for `shared`/`weak` local
bindings, deterministic release at scope exit, and `weak.upgrade()` null checks
(including after the last strong release). Shared fields/parameters/returns, destructors
at zero strong count, cycle collection, thread-safe atomic ownership, and wider upgrade
result uses remain unimplemented, so this is not full ARC or a full memory-safety claim.
Explicit `stack`/`heap`/`inline`
local storage modifiers (ADR 0015) are validated in type checking (`TGL-E2029`) and MIR
escape analysis (`TGL-E2030`): a non-escaping `stack`/`inline` allocation is accepted and
confined to its frame, and an escaping or loop-allocated one is rejected. ADR 0016 and
ADR 0017 release non-escaping explicit `heap` locals through `tegal_free` at every
lexical scope exit (`return`, `break`, `continue`, and normal block ends) when the
allocation cannot escape the function or its declaring scope, and ADR 0020 runs the
derived-first `drop()` destructor chain at those exits before the release for
non-escaping allocations; reclamation of escaping heap objects, field drop order, and
panic/unwind behavior remain unimplemented.

### Proposed additions for ecosystem primitives (not implemented)

Must reject once the corresponding proposed features exist:
- Borrowed view/span or `ptr + len` slice outliving its backing storage or escaping across an
  unsafe boundary without a documented contract.
- Access violating declared alignment or packed/C-compatible layout rules.
- Any allocating call (including through a pluggable allocator) in a verified no-heap
  function.
- OS/hardware FFI beyond the ADR 0022 C ABI subset outside an explicit `unsafe` boundary.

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
