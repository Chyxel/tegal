# 0025 — Raw-pointer indexing (`p[i]`)

- **Status:** Accepted (Phase 5 partial slice; extends ADR 0022 and ADR 0024 with
  raw-pointer indexing; `&p[i]` address-of, array types, bounds/null checks, pointer
  lifetime tracking beyond the ADR 0032/ADR 0033 returned-local-address rejections, and
  indexing opaque void pointers (rejected by ADR 0034) remain
  unimplemented; no full memory-safety claim)
- **Date:** Phase 5
- **Related:** [0022](0022-raw-pointers-and-c-abi-ffi.md),
  [0024](0024-casts-and-pointer-arithmetic.md),
  [0023](0023-abstract-interface-no-heap-inference.md),
  [0012](0012-initial-memory-safety-analysis.md),
  [0034](0034-void-raw-pointers.md),
  [0005](0005-mir-cranelift-codegen-and-linker.md),
  [`../LANGUAGE_SPEC.md`](../LANGUAGE_SPEC.md),
  [`../MEMORY_MODEL.md`](../MEMORY_MODEL.md),
  [`../COMPILER_ARCHITECTURE.md`](../COMPILER_ARCHITECTURE.md),
  [`../DECISIONS.md`](../DECISIONS.md), [`../ROADMAP.md`](../ROADMAP.md)
- **Roadmap milestone:** Phase 5 — Memory safety (item "Raw-pointer operations and C ABI
  FFI rules", partial)

## Context

ADR 0022 introduced `ptr<T>`/`ptr<const T>` with `&`/`&mut`/`*` dereference, and ADR 0024
added explicit `as` casts, scaled pointer arithmetic, pointer difference, and pointer
ordering comparisons. Indexed access to a C buffer still had to be written as
`*(base + index)`: the parser had no postfix `[` `]` form, so `p[i]` was a syntax error
even though pointer addition and dereference already existed.

This ADR adds postfix `p[i]` indexing as the smallest coherent slice that makes C buffer
access readable. Indexing is not a new operation at runtime: it is defined as `*(p + i)`
and reuses the existing pointer arithmetic and indirect load/store machinery. It does not
add array types, bounds checking, or pointer lifetime tracking; `unsafe` code still owns
those contracts.

## Decision

1. **Syntax.** `expression[index]` is a postfix operator parsed next to member access and
   calls, so it binds tighter than unary operators, casts, and binary operators
   (`-p[i]` is `-(p[i])`, `p[i] as long` casts the element, `p[i] + 1` adds to the
   element). Indexing chains left-to-right (`p[i][j]` indexes the pointer stored at
   `p[i]`), and the index is a full expression. The parser builds
   `ExpressionKind::Index { target, index }`, the AST dump renders `index(target, index)`,
   and the formatter prints `target[index]` at postfix precedence, parenthesizing the
   target when it has lower precedence (`(pointer as ptr<int>)[0]`).
2. **Semantics.** `p[i]` is defined as `*(p + i)` using the ADR 0024 pointer-arithmetic
   rules:
   - the target must have a raw-pointer type whose pointee is C ABI-compatible (a scalar
     primitive, `float`, `double`, or a nested pointer to those types);
   - the index must be an integer primitive (signed or unsigned); it is sign- or
     zero-extended and scaled by the static byte size of the pointee type, and the
     address arithmetic wraps at machine width;
   - reading `p[i]` yields the pointee type.

   There are no new runtime semantics and no bounds, null-pointer, alignment, or
   validity checks; indexing a null, dangling, or out-of-range pointer is undefined
   behavior at the native level as in ADR 0022/ADR 0024.
3. **Lvalue use.** `p[i]` is an lvalue: `p[i] = value` and compound assignments such as
   `p[i] += 1` write through the computed pointer using the existing assignment,
   compound-assignment, and indirect store paths. Writing through `ptr<const T>`
   (`p[i] = ...` or a compound assignment) is rejected with `TGL-E2034`, while reading
   `ptr<const T>` is allowed.
4. **Safety gate and diagnostics.** Every pointer index read or write requires an
   `unsafe` block or `@Unsafe` method (`TGL-E2028`). Operand validity is checked before
   the gate so malformed expressions report `TGL-E2034`:
   - indexing a non-pointer value: "cannot index value of type '...'; expected a raw
     pointer";
   - indexing a pointer whose pointee is not C ABI-compatible (for example `ptr<Box>`):
     "cannot index raw pointer '...'; pointer indexing requires a C ABI-compatible
     pointee type";
   - a non-integer index: "pointer index must be an integer, found '...'";
   - writing through `ptr<const T>`: "cannot assign through read-only pointer type
     '...'".

   Indexing is otherwise subject to the existing assignment and operator checks, so an
   incompatible assigned value reports `TGL-E2006` as for any other assignment target.
5. **HIR, MIR, and backend.** Type checking desugars `ExpressionKind::Index` directly
   into the existing HIR nodes: `HirExprKind::Unary { operator: Dereference, operand:
   HirExprKind::Binary { operator: Add, left: target, right: index } }` with the
   pointer type on the addition and the pointee type on the dereference. Both the
   read path and the assignment path produce that same HIR shape, so:
   - existing HIR walkers (safety analysis, ownership/borrow use collection, `@NoHeap`
     verification, escape handling, and MIR request collection) visit the target and
     index expressions without new node kinds;
   - MIR lowering emits the ADR 0024 scaled-offset multiplication, pointer-typed
     `Binary::Add`, and `LoadIndirect`/`StoreIndirect` instructions; no new MIR
     instructions or Cranelift operations are introduced;
   - element sizing uses the existing scalar MIR sizes (`byte`/`u8`/`boolean` 1,
     `short`/`u16` 2, `int`/`u32`/`float` 4, `long`/`u64`/`isize`/`usize`/`double` and
     pointers 8 bytes).
6. **Extern interaction.** `@Extern` declarations that return a C pointer can be indexed
   directly (`Native.values()[2]`), because the postfix index applies to any pointer
   expression and the call already carries the `unsafe`/`@Unsafe` call gate.

## Limitations (explicitly not implemented)

- No array types (`T[]`), array allocation, array length, or slicing; `p[i]` only
  indexes raw pointers. `p[i]` on a pointer to a class, interface, `String`, struct, or
  enum is rejected because the pointee is not C ABI-compatible.
- No `&p[i]` / `&mut p[i]` address-of: address-of remains restricted to local variables
  and parameters (ADR 0022), so `&p[i]` reports `TGL-E2034`. Use `p + i` instead.
- No bounds, null, alignment, aliasing, provenance, or lifetime/validity checks;
  indexing beyond the allocation or through a dangling pointer is undefined behavior at
  the native level.
- No multi-index or slice forms, no implicit pointer decay from arrays, and no
  overloadable indexing.
- No C struct/union layout rules, function pointers, variadics, extern data, inline
  assembly, boolean/reference casts (floating-point casts added by ADR 0029), or ownership/drop/ARC interaction with indexed
  pointers beyond the conservative escape treatment inherited from ADR 0022.

## Tests

- Parser test `pointer_index_expressions_are_postfix_operators` covers `p[i]` reads,
  plain and compound assignment targets, unary negation of an index, casts of an index,
  and nested `p[p[0]]`; the golden `pointer_indexing` program covers the AST dump.
- Formatter test `formats_pointer_indexing` round-trips indexing, nested indexing, and
  unary/cast combinations.
- Type-checker tests cover the desugared HIR shape for reads, assignments, compound
  assignments, and nested indexing, `ptr<const T>` reads, and rejected forms: indexing a
  non-pointer, a non-integer index, a float index, a non-C-ABI pointee, safe-code index
  reads and writes (`TGL-E2028`), and writes through `ptr<const T>` (`TGL-E2034`).
- MIR test `pointer_indexing_lowers_to_scaled_addition_and_indirect_access` checks the
  scaled multiply, pointer-typed add, `LoadIndirect`, and `StoreIndirect` instructions
  and types.
- The CLI integration test `build_runs_pointer_indexing_with_extern_c_object` compiles a
  C helper exposing an `int[3]` buffer, compiles a Tegal program with
  `tegalc build --object`, and checks indexed reads, writes, compound updates, variable
  indices, and an indexed extern-call result against native output; it is skipped when
  no native linker or C compiler is available.

## Consequences

- C buffers returned by `@Extern` functions can be read and written with `p[i]` in
  `unsafe` code while the compiler pipeline keeps no `unsafe` Rust, no hidden
  allocation, and no reference counting; indexing lowers to existing scalar MIR
  instructions.
- The roadmap item stays partial/unchecked: function pointers, variadics, extern data,
  inline assembly, C layout rules, array types, `&p[i]` address-of, and pointer lifetime
  tracking remain open, and no full memory-safety claim is made.
