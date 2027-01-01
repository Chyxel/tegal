# ADR 0012 — Initial memory-safety analysis (Phase 5 subset)

- **Status:** Accepted (implemented for the initial Phase 5 static subset; borrow regions
  amended by [ADR 0018](0018-last-use-borrow-regions.md))
- **Date:** Phase 5
- **Related:** [0004](0004-typed-language-core.md), [0011](0011-oop-object-model.md),
  [0018](0018-last-use-borrow-regions.md), [`../MEMORY_MODEL.md`](../MEMORY_MODEL.md)

## Context

Phases 1–4 delivered a frontend, typed HIR, backend-neutral MIR, Cranelift code
generation, an initial OOP object model, and a minimal runtime. Object references are
pointer values with an 8-byte type header; `new` allocates zero-initialized heap
storage through `tegal_alloc` and receiver accesses perform a runtime null check.
Those runtime helpers are a safety boundary, not a memory-safety proof.

The grammar already reserved `move`, `borrow`, and `mut` and the language model
specifies explicit `move` and `borrow` examples, but Phases 1–4 did not implement
definite assignment, ownership tracking, borrow checking, or `@NoHeap` verification.
This ADR records the smallest coherent Phase 5 slice that adds static rejection tests
without claiming the full Phase 5 exit gate.

## Decision

### 1. Where the analysis runs

A new module `tegal-typeck::safety` runs after type checking and HIR lowering, before
diagnostics are sorted. It consumes typed HIR and emits semantic diagnostics; it does
not modify MIR or code generation. The analysis is therefore a static discipline over
the existing object representation, not a runtime ownership mechanism.

New diagnostic codes (in addition to existing `TGL-E2000`-series codes):

| Code | Meaning |
|---|---|
| `TGL-E2022` | Read of a local binding that is not definitely initialized. |
| `TGL-E2023` | Invalid `move` target; a move must name a local variable. |
| `TGL-E2024` | Use of a moved local binding before reinitialization. |
| `TGL-E2025` | Conflicting or overlapping borrow use. |
| `TGL-E2026` | Invalid `borrow` declaration or invalid use of a borrow binding. |
| `TGL-E2027` | `@NoHeap` contract violation. |
| `TGL-E2028` | `unsafe` boundary violation (call to an `@Unsafe` method outside an `unsafe` block or `@Unsafe` method, conflicting or invalid `@Unsafe` annotation, or incompatible override/implementation). |

### 2. Definite assignment

- A local with an explicit type may be declared without an initializer (`int x;`).
  `var x;` is still rejected (`TGL-E2009`) because its type cannot be inferred.
- `final` locals without an initializer are rejected (`TGL-E2009`).
- Parameters start initialized. A normal local starts uninitialized unless it has an
  initializer. An assignment initializes the target local.
- State is tracked per binding through sequential statements and joined at `if`/`else`
  and `while`: a binding is initialized after a join only when it is initialized on every
  reachable path. A path that ends in `return`, `break`, or `continue` does not
  contribute to the join. Loop bodies are joined with the pre-loop state, so a value
  initialized only inside a loop is conservatively not treated as initialized after it.
- Any read of an uninitialized binding reports `TGL-E2022`, including initializer
  expressions, operands, call arguments, field receivers, and return values.

### 3. Explicit move semantics

- `move expr` requires that `expr` is a local-variable reference. The type checker
  preserves the expression type; safety analysis reports `TGL-E2023` for non-local
  move expressions (literals, fields, calls, and `this`).
- Moving a local marks it moved until a subsequent assignment reinitializes it. Reading
  a moved local reports `TGL-E2024`. Moving an uninitialized local reports
  `TGL-E2022`; moving a borrowed local reports `TGL-E2025`.
- Moving a borrow binding or assigning to one reports `TGL-E2026`.
- Only explicit `move` transfers ownership in this subset. Implicit moves (for example
  on assignment or return) are not inferred, and the runtime representation of a moved
  value is unchanged: code generation treats `move` as an ordinary copy of the local.
  There is no destructor or drop operation.

### 4. Lexical borrows

Syntax:

```java
borrow Box view = owner;       // shared borrow
borrow mut Box edit = owner;   // exclusive mutable borrow
borrow var inferred = owner;   // shared, inferred type
borrow mut var edit = owner;   // exclusive, inferred type
```

- The initializer must name a local variable (not a field, call, literal, or another
  borrow binding) and the borrowed type must be a class or interface type matching the
  owner's type; otherwise `TGL-E2026` (and `TGL-E2006` for a type mismatch) is reported.
  The type may be omitted with `var`.
- Borrow bindings are visible only inside their enclosing block. They cannot be used as
  values, reassigned, moved, or borrowed again (`TGL-E2026`); they may only appear as the
  receiver of a member access or method call. Their active regions are inferred from last
  use as amended by [ADR 0018](0018-last-use-borrow-regions.md): a borrow ends after the
  last statement of its declaring block that uses it, and a loop that uses a borrow keeps
  it active across the whole loop.
- Shared borrows allow field reads and multiple overlapping shared borrows. Calling a
  method through a shared borrow is rejected conservatively (`TGL-E2025`), since this
  subset has no read-only method annotation.
- An exclusive borrow allows field reads, field assignments, and method calls through
  the borrow binding. It excludes every overlapping borrow of the same owner.
- While any borrow of an owner is active:
  - moving, assigning to, or using the owner as a value is rejected (`TGL-E2025`);
  - calling a method on the owner is rejected (`TGL-E2025`);
  - mutating one of its fields is rejected (`TGL-E2025`);
  - reading one of its fields directly is allowed under shared borrows only.
- A borrow binding's runtime representation is an ordinary reference alias; no runtime
  checks, reference counts, or generation counters are inserted.

### 5. `@NoHeap` contract

- `@NoHeap` is accepted on concrete methods with a body and as a contract on abstract
  and interface method declarations. It is rejected on constructors, types, fields, and
  other declarations (`TGL-E2002`); duplicate `@NoHeap` annotations report `TGL-E2003`.
  Unknown annotations remain rejected with `TGL-E2002`.
- A method annotated `@NoHeap` is verified transitively over its HIR body. The check
  rejects `new` allocation, constructor and `super(...)` invocations, calls to builtins
  (`print`/`println` are conservatively treated as may-allocate), and calls to any
  function not marked `@NoHeap` (`TGL-E2027`). Calls to other `@NoHeap` methods are
  allowed and are themselves verified.
- An overriding method, an implementation of an interface `@NoHeap` method, and an
  interface method overriding an inherited `@NoHeap` contract must also be `@NoHeap`
  (`TGL-E2027`), so dynamic dispatch through the base or interface type preserves the
  contract. A `@NoHeap` method may call a `@NoHeap` abstract/interface method; the call
  is verified against the contract and every implementation is required to honor it.
- The analysis is conservative and does not perform interprocedural whole-program
  inference beyond the explicit annotations; library/runtime code is unverified territory
  and is not called from verified methods except for constructors/builtins, which are
  rejected.

### 6. `@Unsafe` boundary and `unsafe` blocks

- `@Unsafe` is accepted on concrete methods with a body and as a contract on abstract
  and interface method declarations. Unknown annotations remain rejected with
  `TGL-E2002`, duplicate `@Unsafe` annotations report `TGL-E2003`, and combining
  `@NoHeap` with `@Unsafe` on the same method reports `TGL-E2028`.
- Calling an `@Unsafe` method requires the call site to be inside an `unsafe { ... }`
  block or inside an `@Unsafe` method. Direct calls, receiver calls, and `super` calls
  outside that boundary report `TGL-E2028`.
- `unsafe { ... }` is a lexically scoped block statement accepted in any method body.
  It is currently a boundary marker only: Tegal has no raw-pointer operations, unchecked
  casts, inline assembly, or FFI calls, so an `unsafe` block does not change code
  generation and grants no capability unavailable to safe code.
- An overriding method, an implementation of an `@Unsafe` interface method, and an
  interface method overriding an inherited `@Unsafe` contract must also be `@Unsafe`;
  a safe method cannot add `@Unsafe` when overriding a safe method (`TGL-E2028`).
  This keeps dynamic dispatch through base or interface types behind the same boundary.
- `@Unsafe` methods remain subject to all other semantic rules (types, definite
  assignment, moves, borrows). A `@NoHeap` method cannot contain an `unsafe` block
  (`TGL-E2027`), and an `@Unsafe` method cannot be `@NoHeap` (`TGL-E2028`).

## Consequences

- Positive and negative tests cover definite assignment, explicit moves, lexical shared
  and exclusive borrows, overlapping-borrow rejection, `@NoHeap` verification
  transitively, and the `@Unsafe`/`unsafe` call and override boundary.
- `@NoHeap` methods can be written in the existing subset and are checked before code
  generation; no runtime allocator hook or MIR no-heap metadata exists yet.
- Escape analysis and automatic stack placement of frame-confined `new` objects were
  added later in the same phase (ADR 0013) on top of this subset.
- `unsafe` blocks are boundary markers without raw pointers, unchecked casts, inline
  assembly, or C ABI FFI operations; those unsafe capabilities and their rules are not
  implemented. The compiler still has no lifetime/region inference beyond the last-use
  borrow regions of ADR 0018, deterministic destruction, inline/static storage model, or
  ARC/weak references. The runtime still
  leaks escaping explicit `new` allocations and null checks remain runtime checks. This
  subset must not be described as full memory safety.
- MIR does not yet contain explicit Initialize/Move/SharedBorrow/ExclusiveBorrow/
  EndBorrow/Drop/ARC operations; future Phase 5 work must extend MIR and code generation
  while preserving the diagnostics and tests introduced here.
