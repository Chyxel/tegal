# 0033 — Reject returning a local address held in a local variable

- **Status:** Accepted (Phase 5 partial slice; extends ADR 0032 with
  flow-insensitive intraprocedural tracking of locals that hold the address of a
  local variable; pointer lifetime/validity tracking beyond this local-variable
  propagation, function pointers, variadics, inline assembly, C layout rules, and
  array types remain unimplemented; no full memory-safety claim)
- **Date:** Phase 5
- **Related:** [0022](0022-raw-pointers-and-c-abi-ffi.md),
  [0024](0024-casts-and-pointer-arithmetic.md),
  [0026](0026-address-of-pointer-index.md),
  [0027](0027-address-of-field.md),
  [0028](0028-address-of-dereference.md),
  [0030](0030-address-of-static-field.md),
  [0031](0031-extern-data-globals.md),
  [0032](0032-reject-returned-local-address.md),
  [0036](0036-local-address-taint-through-memory-stores.md),
  [`../LANGUAGE_SPEC.md`](../LANGUAGE_SPEC.md),
  [`../MEMORY_MODEL.md`](../MEMORY_MODEL.md),
  [`../COMPILER_ARCHITECTURE.md`](../COMPILER_ARCHITECTURE.md),
  [`../DECISIONS.md`](../DECISIONS.md), [`../ROADMAP.md`](../ROADMAP.md)
- **Roadmap milestone:** Phase 5 — Memory safety (item "Raw-pointer operations and C ABI
  FFI rules", partial)

## Context

ADR 0032 rejected returning the direct address of a local variable slot (`return &value;`,
`return &mut value;`) with `TGL-E2034`, and its limitations recorded the next dangling
forms: a pointer stored in a local variable (`ptr<int> p = &mut value; return p;`) and a
pointer derived by a cast or pointer arithmetic in an intermediate local still compiled.
In both cases the returned value is the address of stack storage that no longer exists
after the function returns, so the caller receives a dangling pointer.

This ADR extends the ADR 0032 rejection to local variables: a returned value that is
derived from the address of a local variable through local variables, casts, or pointer
arithmetic is rejected with the same `TGL-E2034` diagnostic.

## Decision

1. **Rule.** In a `return` statement, a returned value derived from the address of a
   local variable is rejected with `TGL-E2034` ("cannot return the address of a local
   variable: the pointer would dangle after the function returns"). In addition to the
   direct `&local`/`&mut local` forms of ADR 0032, this covers:
   - a local variable whose declaration initializer is such an address:
     `ptr<int> p = &mut value; return p;`;
   - a local variable assigned such an address later with `=`: `p = &mut value; return p;`;
   - a copy of a local that holds such an address: `ptr<int> q = p; return q;`;
   - a value cast of such an address, as a local or in the return expression:
     `usize address = &mut value as usize; return address;`;
   - a pointer-arithmetic result (`+`, `-`) over a derived value, as a local or in the
     return expression: `ptr<int> q = p + 1; return q;`, `return p - 1;`, and integer
     addition/subtraction over a derived integer address value.
2. **Tracking model.** The type checker keeps one per-unit set of local IDs
   (`local_address_locals`) that hold the address of a local variable slot. A local ID is
   added when its declaration initializer or a plain `=` assignment to that local is a
   derived expression. The taint is intraprocedural and flow-insensitive: it never clears
   within the function, so reassigning a tainted local to a non-local address later in the
   function does not make it returnable again. Parameters, `final` locals, and local
   variables declared in nested blocks are tracked by the same local-ID set.
3. **Propagation.** A lowered HIR expression is derived when it is `&local`/`&mut local`,
   `&`/`&mut` of a dereference (`&mut *p`) whose pointer expression is derived, a local ID
   in the set, a cast or `move` of a derived expression, a `+`/`-` binary expression with a
   derived operand, or an assignment expression with a derived target or value. Indexing
   lowers to pointer addition, so `&mut p[0]` over a derived pointer is covered by the
   binary rule. Comparisons, logical and bitwise operators, calls, field accesses,
   indexing as a value, and dereference reads do not propagate the taint. No HIR, MIR, or
   backend node is introduced; this slice changes type checking only.
4. **Diagnostics and interaction with existing checks.** The rule applies in `unsafe`
   blocks and `@Unsafe` methods as well as safe code: `unsafe` cannot make a returned
   local address valid. Outside `unsafe`, the existing ADR 0022 gate still reports
   `TGL-E2028` in addition to `TGL-E2034`. All other address-of, assignment, and
   return-value type checks are unchanged.
5. **Unaffected forms.** Addresses that do not name a local slot are not tainted and can
   still be returned through local variables: `&*p`, `&p[i]`, `&obj.field`/`&this.field`/
   `&super.field`, `&Type.field`, and extern static fields when the pointer they derive
   from does not itself hold a tracked local address, plus `&mut box.value`,
   `&mut Type.field`, and `&mut values[0]` over a parameter or parameter copy. Returning a
   pointer parameter or a copy of one is accepted because it carries no local-variable
   address. Using a tainted local inside the function remains allowed (`ptr<int> slot =
   &mut value; *slot = 5; return *slot;`).
6. **No new unsafety or runtime.** The crates stay free of Rust `unsafe`, no heap
   allocation, reference counting, or runtime helper is added, and no `@NoHeap` or
   `@Unsafe` rule changes.

## Limitations (explicitly not implemented)

- The taint analysis is flow-insensitive and false positives are possible: a local that
  once held a local address and is later reassigned to an unrelated pointer is still
  rejected when returned. There is no branch-sensitive or loop-aware dataflow.
- No propagation through calls (an interprocedural helper that returns its pointer
  parameter is not analyzed), field writes, static-field writes, pointer-index stores, or
  dereference stores: storing `&mut value` into an object field, a static field, an array
  element, or through `*slot`/`p[i]` and returning it later still compiles and can dangle.
- No propagation through a dereference read (`return *slot;` returns the pointee value,
  not the address, and is accepted), no array types, and no `ptr<ptr<T>>` element
  tracking.
- No lifetime/validity tracking beyond this local-variable propagation: returning a
  pointer obtained from a call or a cast of an unrelated integer is not checked, and raw
  pointers remain unchecked values in `unsafe` code.
- No bounds, null, alignment, aliasing, provenance, use-after-free, data-race, or
  double-destruction checks; no function pointers, variadic `@Extern` declarations, inline
  assembly, C layout/struct ABI rules, or array types.
- No full memory-safety claim; this slice extends the existing partial Phase 5
  raw-pointer/FFI subset only.

## Tests

- Type-checker test `returning_a_local_address_through_a_local_pointer_is_rejected`
  rejects with `TGL-E2034`: a `ptr<int>`/`ptr<const int>` local initialized from
  `&mut value`/`&value`, a parameter reassigned from `&mut value` and returned, a copied
  local, a local holding `p + 1`, `return p - 1;`, a `usize` local holding `&mut value as
  usize`, integer addition over that address value, a local holding `&mut *p`, a direct
  `return &mut *p;`, a local holding `&mut p[0]`, and a parameter local address. It
  asserts the same return outside `unsafe` also reports `TGL-E2028`, and accepts returning
  a pointer parameter, a local initialized from `&mut box.value`, `&mut Counter.count`,
  `&mut values[0]`, `&mut *p`, or a pointer parameter copy, and returning the pointee
  value read through a local address.

## Consequences

- Returning a local address through one or more local variables, casts, or pointer
  arithmetic is now a compile-time error instead of a dangling pointer at runtime, with no
  runtime cost and no new compiler pass.
- The change is limited to type checking of `return` values, local initializers, and
  plain assignments; MIR, Cranelift code generation, and the runtime are untouched.
- The roadmap item stays partial/unchecked: pointer lifetime/validity tracking beyond
  this local-variable propagation, function pointers, variadics, inline assembly, C layout
  rules, and array types remain open, and no full memory-safety claim is made.
