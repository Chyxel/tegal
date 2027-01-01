# 0032 — Reject returning the address of a local variable

- **Status:** Accepted (Phase 5 partial slice; extends ADR 0022 with a direct
  dangling-pointer rejection, extended by ADR 0033 to local variables holding a
  local address; pointer lifetime/validity tracking beyond these forms, function
  pointers, variadics, inline assembly, C layout
  rules, and array types remain unimplemented; no full memory-safety claim)
- **Date:** Phase 5
- **Related:** [0022](0022-raw-pointers-and-c-abi-ffi.md),
  [0024](0024-casts-and-pointer-arithmetic.md),
  [0026](0026-address-of-pointer-index.md),
  [0027](0027-address-of-field.md),
  [0028](0028-address-of-dereference.md),
  [0030](0030-address-of-static-field.md),
  [0031](0031-extern-data-globals.md),
  [0033](0033-reject-returned-local-address-through-locals.md),
  [0036](0036-local-address-taint-through-memory-stores.md),
  [`../LANGUAGE_SPEC.md`](../LANGUAGE_SPEC.md),
  [`../MEMORY_MODEL.md`](../MEMORY_MODEL.md),
  [`../COMPILER_ARCHITECTURE.md`](../COMPILER_ARCHITECTURE.md),
  [`../DECISIONS.md`](../DECISIONS.md), [`../ROADMAP.md`](../ROADMAP.md)
- **Roadmap milestone:** Phase 5 — Memory safety (item "Raw-pointer operations and C ABI
  FFI rules", partial)

## Context

ADR 0022 accepted `&local` and `&mut local` in `unsafe` code as the address of a local
variable slot, and then documented that raw pointers are unchecked values without lifetime
tracking. One consequence was a direct, statically visible dangling pointer: a function
could return `&local` or `&mut local` (or a value cast of that address), handing the
caller the address of a stack slot that no longer exists after the function returns. The
type checker accepted that return because the address-of result has the expected
`ptr<T>`/`ptr<const T>` type, MIR lowered it to `AddressOfLocal`, and the program would
read or write freed stack storage at runtime.

Other address-of forms do not have this problem in the implemented subset: `&*p` (ADR
0028), `&p[i]` (ADR 0026), `&obj.field`/`&this.field` (ADR 0027), `&Type.field`
(ADR 0030), and `&externField` (ADR 0031) point at caller-owned, heap, static, or C
storage, and functions containing instance-field or global addresses are already treated
conservatively as escaping by ADR 0022/0027/0030. Only the direct address of a local
variable slot is known to die on return.

This ADR rejects returning the direct address of a local variable with `TGL-E2034`.

## Decision

1. **Rule.** In a `return` statement, a returned value that is the address of a local
   variable slot is rejected with `TGL-E2034` ("cannot return the address of a local
   variable: the pointer would dangle after the function returns"). Locals include local
   variable declarations, `final` locals, and parameters, because taking the address of a
   parameter in this implementation addresses the callee's parameter slot, which also
   ceases to exist when the function returns.
2. **Checked form.** The check runs on the lowered HIR expression of the return value
   after ordinary expression checking. It matches
   `HirExprKind::Unary { operator: AddressOf | AddressOfMut, operand: HirExprKind::Local(_) }`
   optionally wrapped in one or more `HirExprKind::Cast` nodes, so `return &value;`,
   `return &mut value;`, a parameter address, and `return &mut value as usize;` are all
   rejected. No HIR, MIR, or backend node is introduced; this slice changes type checking
   only.
3. **Diagnostics and interaction with existing checks.** The rule applies in `unsafe`
   blocks and `@Unsafe` methods as well as safe code: `unsafe` cannot make a returned
   local address valid. Outside `unsafe`, the existing ADR 0022 gate still reports
   `TGL-E2028` in addition to `TGL-E2034`. Other address-of validation (borrow, `shared`,
   or `weak` bindings `TGL-E2034`; `final` locals with `&mut` `TGL-E2008`) and the
   return-value type checks are unchanged; the dangling check does not replace them.
   Because `check_address_of` already rejects non-identifier operands, `&(value)` and
   `&field` continue to report their existing `TGL-E2034` diagnostics rather than this
   rule.
4. **Unaffected forms.** Addresses that do not name a local slot stay accepted: `&*p`,
   `&p[i]`, `&obj.field`/`&this.field`/`&super.field`, `&Type.field`, and extern static
   fields. Using a local address inside the function remains allowed (`ptr<int> slot =
   &mut value; *slot = 5; return *slot;`), and returning pointer parameters, pointer
   arithmetic over external storage, and `@Extern` results are untouched.
5. **No new unsafety or runtime.** The crates stay free of Rust `unsafe`, no heap
   allocation, reference counting, or runtime helper is added, and no `@NoHeap` or
   `@Unsafe` rule changes.

## Limitations (explicitly not implemented)

- No general pointer lifetime/validity tracking: returning a pointer stored in a local
  (`ptr<int> p = &mut value; return p;`) or a pointer derived by arithmetic or casts from
  a local address in an intermediate local is added by ADR 0033; storing the same
  address into a field, static field, extern variable, or array and returning it later
  still compiles and can dangle.
- No interprocedural or escape analysis of local addresses passed to functions, captured
  into objects, or returned through `ptr<ptr<T>>` dereferences; only the return
  expression and the ADR 0033 local-variable propagation are checked.
- No bounds, null, alignment, aliasing, provenance, dangling-cross-frame-borrow, or
  use-after-free checks; raw pointers remain unchecked values in `unsafe` code, and
  data races and double destruction remain unverified.
- No function pointers, variadic `@Extern` declarations, inline assembly, C
  layout/struct ABI rules, array types, or lifetime/region inference beyond last-use
  borrow regions (ADR 0018).
- No full memory-safety claim; this slice extends the existing partial Phase 5
  raw-pointer/FFI subset only.

## Tests

- Type-checker test `returning_the_address_of_a_local_is_rejected` rejects `return
  &value;`, `return &mut value;`, a parameter address `return &mut value;`, and a cast
  form `return &mut value as usize;` with `TGL-E2034`; it also asserts that the same
  return outside `unsafe` still reports `TGL-E2028`, and that using a local address
  inside the function (`ptr<int> slot = &mut value; *slot = 5; return *slot;`) and taking
  `&mut box.value` of a reference parameter still type check.

## Consequences

- The simplest direct dangling-pointer return now fails at compile time instead of
  producing a dangling pointer at runtime, without adding any runtime cost or new
  compiler pass.
- The change is limited to type checking of `return` values; MIR, Cranelift code
  generation, and the runtime are untouched.
- The roadmap item stays partial/unchecked: pointer lifetime/validity tracking beyond
  the ADR 0032 direct-return rejection and ADR 0033 local-variable propagation, function
  pointers, variadics, inline assembly, C layout
  rules, and array types remain open, and no full memory-safety claim is made.
