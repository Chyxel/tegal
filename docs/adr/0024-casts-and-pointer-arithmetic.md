# 0024 — Explicit `as` casts and raw-pointer arithmetic

- **Status:** Accepted (Phase 5 partial slice; extends ADR 0022 with `as` value casts,
  raw-pointer arithmetic, compound pointer assignment, and pointer ordering
  comparisons; opaque `ptr<void>`/`ptr<const void>` pointer types are added by ADR 0034;
  reference/boolean casts (floating-point casts added by ADR 0029), function pointers, variadics, extern
  data, inline assembly, C layout rules, and pointer lifetime tracking beyond the ADR 0032/ADR 0033
  returned-local-address rejections remain
  unimplemented; no full memory-safety claim)
- **Date:** Phase 5
- **Related:** [0022](0022-raw-pointers-and-c-abi-ffi.md),
  [0023](0023-abstract-interface-no-heap-inference.md),
  [0012](0012-initial-memory-safety-analysis.md),
  [0013](0013-escape-analysis-and-stack-placement.md),
  [0034](0034-void-raw-pointers.md),
  [0005](0005-mir-cranelift-codegen-and-linker.md),
  [`../LANGUAGE_SPEC.md`](../LANGUAGE_SPEC.md),
  [`../MEMORY_MODEL.md`](../MEMORY_MODEL.md),
  [`../COMPILER_ARCHITECTURE.md`](../COMPILER_ARCHITECTURE.md),
  [`../DECISIONS.md`](../DECISIONS.md), [`../ROADMAP.md`](../ROADMAP.md)
- **Roadmap milestone:** Phase 5 — Memory safety (item "Raw-pointer operations and C ABI
  FFI rules", partial)

## Context

ADR 0022 made `unsafe` carry real raw-pointer operations, but pointer values stayed
opaque: there was no way to compute an address offset, compare two pointers for
ordering, or turn a pointer into an integer address (and back) to talk to a C
interface that returns buffers or pointer-sized handles. There was also no explicit
cast syntax, so narrowing integer conversions such as `long` to `int` or `int` to
`u8` were not expressible.

This ADR adds the smallest coherent slice that makes pointer arithmetic and explicit
scalar casts usable in `unsafe` code while keeping safe code free of raw pointers and
keeping the compiler crates and runtime free of `unsafe`, GC, and implicit reference
counting. It does not add pointer validity, bounds, or lifetime checking; `unsafe`
code still owns those contracts.

## Decision

1. **`as` keyword and cast expressions.** `as` becomes a reserved keyword
   (`TokenKind::As`) and the grammar gains `expression as Type`. It binds tighter
   than multiplicative operators (`*`, `/`, `%`) and looser than unary operators
   (`-`, `!`, `~`, `&`, `&`, `*`), matching Java-style operator
   precedence; chained casts associate left-to-right (`value as u8 as long` is
   `(value as u8) as long`). The parser builds `ExpressionKind::Cast { expression,
   ty }`, the formatter prints the operand at cast precedence (parenthesizing unary
   operands naturally) and round-trips the form, and the AST/HIR dumps render
   `cast(operand, type)`. Type checking lowers casts to `HirExprKind::Cast
   { expression, ty }` with the target type as the expression type; a cast result is
   a value and is not an lvalue.
2. **Cast rules.** The following casts are accepted:
   - **Integer to integer.** All integer primitives (`byte`, `short`, `int`,
     `long`, `u8`, `u16`, `u32`, `u64`, `isize`, `usize`):

     - widening uses sign extension when the source type is signed and zero
       extension when it is unsigned;
     - narrowing truncates to the low bits of the target width;
     - the cast is exact in the target width with no overflow trap.

   - **Raw pointer to raw pointer.** Both source and target pointees must be C
     ABI-compatible types (`byte`, integer primitives, `float`, `double`, or
     nested pointers to those types); the pointee type and top-level pointer
     constness may change. The cast requires an `unsafe` block or `@Unsafe`
     method (`TGL-E2028`).
   - **Raw pointer to/from `isize` or `usize`.** The pointer is reinterpreted as a
     pointer-width integer address and back; the pointer's pointee must be C
     ABI-compatible and the cast requires `unsafe` (`TGL-E2028`). Other integer
     types are rejected (`TGL-E2034`) so that pointer loss cannot be hidden behind
     a narrowing integer type.

   All other casts are rejected with `TGL-E2034`: boolean or
   `char` casts, casts involving classes, interfaces, `String`, structs, enums, or
   arrays, casts from `null`, and pointer casts whose pointee is not C ABI-compatible
   (for example `ptr<Box> as ptr<int>` or `ptr<Box> as usize`). Floating-point casts
   are specified separately in ADR 0029. A cast never requires
   a companion runtime check and never calls a runtime helper.
3. **Raw-pointer arithmetic.**
   - `ptr<T> + integer`, `integer + ptr<T>`, `ptr<T> - integer`, and compound
     `ptr += integer` / `ptr -= integer` produce `ptr<T>` and scale the integer by
     the static byte size of `T` (`T` must be a C ABI-compatible type with a known
     scalar size: 1, 2, 4, or 8 bytes; nested pointers are pointer-wide). Signed
     indices are sign-extended to pointer width, unsigned indices are zero-extended,
     and arithmetic wraps at machine width.
   - `ptr<T> - ptr<T>` yields `isize` and computes the element distance: the byte
     difference is divided (signed) by the element size of `T`. Both operands must
     have the same pointee type; top-level pointer constness is ignored, so
     `ptr<int>` and `ptr<const int>` may be subtracted.
   - Every pointer arithmetic expression and compound pointer assignment requires an
     `unsafe` block or `@Unsafe` method (`TGL-E2028`). Invalid operands report
     `TGL-E2034`: adding two pointers, subtracting pointers with different pointee
     types, non-integer indices, `pointer += pointer`, and pointers to non-C-ABI
     pointee types. Operators that are not defined for pointers at all (for example
     `pointer * 2`) continue to be rejected by the existing numeric operator checks
     (`TGL-E2006`).
   - Ordering comparisons (`<`, `<=`, `>`, `>=`) between two pointers with the
     same C ABI-compatible pointee type (constness ignored) produce `boolean` using
     unsigned address comparison and require `unsafe` (`TGL-E2028`). Equality
     (`==`, `!=`) and `null` comparison remain as in ADR 0022 and do not
     require `unsafe`.
4. **MIR lowering.**
   - `HirExprKind::Cast` lowers through an explicit-cast helper that, whenever the
     source and target MIR types differ, materializes a local of the target MIR type
     and emits `MirInstruction::Cast { dest, source, span }`, so later instructions
     observe the target type even when source and target share a machine width
     (casts with identical source and target MIR types are a no-op).
   - Pointer addition and subtraction lower to a scaled offset: the index is
     converted to `usize`, multiplied by the element-size constant, converted to
     `MirType::Pointer`, and added to or subtracted from the pointer with
     pointer-typed `MirBinaryOp::Add`/`Subtract`. Pointer difference subtracts the
     pointers, converts the byte difference to `isize`, and divides by the element
     size when it is not 1. Compound pointer assignments load the place, apply the
     same scaled offset, and store the result.
   - Pointer ordering and equality reuse existing comparison instructions on
     pointer-typed locals with a `boolean` destination. MIR type sizing
     (`mir_type_size`) provides element sizes for the scalar MIR types; pointees
     without a MIR scalar representation are rejected during lowering
     (`TGL-E3001`).
5. **Cranelift backend.** `cast_value` now accepts integer/pointer scalar
   conversions: equal-width conversions reinterpret the value, widening sign-extends
   a signed source or zero-extends an unsigned source, and narrowing uses
   `ireduce`. Pointer arithmetic operands are treated as unsigned integer scalars
   for addition/subtraction, and ordered pointer comparisons use unsigned integer
   comparisons (`icmp`).
6. **Safety analysis interaction.** The safety analyzer, borrow/ownership summary
   collection, and `@NoHeap` verifier visit cast operands (so moved/uninitialized
   binding checks and no-heap call checks still apply) and treat casts as
   non-allocating and non-escaping by themselves. Because every pointer cast requires
   a C ABI-compatible pointee, a reference-typed pointer such as `ptr<Box>` cannot be
   cast to `ptr<int>` or to `isize`/`usize` to bypass the conservative reference
   escape rules from ADR 0022. Raw-pointer casts and arithmetic still do not gain
   lifetime, bounds, or validity tracking.

## Limitations (explicitly not implemented)

- No boolean, `char`, class, interface, `String`, struct, enum, or
  array casts (floating-point casts added by ADR 0029); no user-defined conversion operators and no checked casts.
- No pointer arithmetic over `ptr<Class>`, `ptr<Interface>`, `ptr<Struct>`,
  `ptr<Enum>`, or `ptr<String>`, and no C struct/union layout rules; element sizes
  are limited to the scalar sizes listed above, so arrays of objects and field
  offsets are not expressible.
- No array types; raw-pointer indexing `p[i]` is specified separately in
  ADR 0025. No pointer difference across different pointee types.
- No pointer validity, alignment, bounds, aliasing, provenance, or lifetime tracking;
  pointer arithmetic can still form a dangling or out-of-bounds pointer and
  dereferencing it is undefined behavior at the native level. Comparing pointers
  that do not point into the same allocation is the caller's responsibility.
- No function pointers, variadic `@Extern` declarations, extern data/globals, inline
  assembly, C layout/struct ABI rules, or ownership/drop/ARC interaction with raw
  pointers beyond the conservative escape treatment inherited from ADR 0022.
- No implicit narrowing or widening via `as` for references; class-reference casts
  remain unavailable.

## Tests

- Lexer and parser tests cover `as` as a reserved keyword and cast precedence
  (casts bind tighter than multiplication and looser than unary negation, with
  left-associative chains); the golden `casts_and_pointer_arithmetic` program covers
  the AST dump.
- Formatter tests round-trip integer casts, pointer casts, negative indices, chained
  casts, unary over cast (`-(value as long)`), and pointer arithmetic.
- Type-checker tests cover accepted integer/pointer casts, rejected casts
  (`TGL-E2034`), unsafe gating of pointer casts, pointer arithmetic, pointer
  compound assignment, and pointer ordering (`TGL-E2028`), rejected pointer
  arithmetic and pointer/integer width rules (`TGL-E2034`), mismatched pointer
  comparisons (`TGL-E2006`), and HIR types (`ptr<int>`, `isize`, `boolean`).
- MIR tests cover `MirInstruction::Cast` for integer and pointer conversions,
  scaled pointer addition (multiply by element size then pointer-typed add), pointer
  difference (byte subtraction, `isize` cast, signed division), and pointer-typed
  equality/ordering comparisons.
- The CLI integration test `build_runs_pointer_arithmetic_and_casts_with_extern_c_object`
  compiles a C helper exposing an `int[3]` buffer, compiles a Tegal program with
  `tegalc build --object`, and checks truncation/widening casts, pointer arithmetic
  and compound assignment, pointer difference, `ptr<int>`/`usize` round trips, and
  `ptr<int>`/`ptr<u8>` casts against native output; it is skipped when no native
  linker or C compiler is available.

## Consequences

- `unsafe` code can now compute addresses, walk C buffers with typed pointer
  arithmetic, and convert pointers to and from pointer-width integers; `as` also
  gives explicit, deterministic integer narrowing and widening in safe code.
- The compiler pipeline still has no `unsafe` Rust code, no hidden allocation, and no
  reference counting; casts and pointer arithmetic lower to scalar MIR instructions
  and Cranelift scalar operations only.
- The roadmap item stays partial/unchecked: function pointers, variadics, extern
  data, inline assembly, C layout rules, pointer lifetime tracking, and the rest of
  Phase 5 remain open, and no full memory-safety claim is made.
