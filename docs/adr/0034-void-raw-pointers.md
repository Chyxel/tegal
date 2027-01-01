# 0034 — Opaque void raw pointers (`ptr<void>` / `ptr<const void>`)

- **Status:** Accepted (Phase 5 partial slice; adds opaque `void *` raw pointers to
  the ADR 0022/ADR 0024/ADR 0025/ADR 0032/ADR 0033 raw-pointer/FFI subset; pointer
  lifetime/validity tracking beyond the ADR 0032/ADR 0033 returned-local-address
  rejections, function pointers, variadic declarations, inline assembly, C layout
  rules, and array types remain unimplemented; no full memory-safety claim)
- **Date:** Phase 5
- **Related:** [0022](0022-raw-pointers-and-c-abi-ffi.md),
  [0024](0024-casts-and-pointer-arithmetic.md),
  [0025](0025-pointer-indexing.md),
  [0029](0029-explicit-floating-point-casts.md),
  [0032](0032-reject-returned-local-address.md),
  [0033](0033-reject-returned-local-address-through-locals.md),
  [`../LANGUAGE_SPEC.md`](../LANGUAGE_SPEC.md),
  [`../MEMORY_MODEL.md`](../MEMORY_MODEL.md),
  [`../COMPILER_ARCHITECTURE.md`](../COMPILER_ARCHITECTURE.md),
  [`../DECISIONS.md`](../DECISIONS.md), [`../ROADMAP.md`](../ROADMAP.md)
- **Roadmap milestone:** Phase 5 — Memory safety (item "Raw-pointer operations and C
  ABI FFI rules", partial)

## Context

ADR 0022 introduced `ptr<T>` and `ptr<const T>` and rejected a pointer target type of
`void` with `TGL-E2005` ("pointer target type cannot be void"). C APIs routinely pass
opaque handles as `void *`, so an extern signature had to spell that parameter as
`usize` or as a concretely typed pointer, losing the opacity of `void *` and forcing a
cast at every boundary.

This ADR adds opaque void raw pointers: `ptr<void>` and `ptr<const void>` are the Tegal
types for a C ABI `void *`. Because `void` has no size, these pointers can be copied,
compared, cast, stored, passed, and returned, but they cannot be used to read or write
memory or to compute scaled addresses until they are cast to a typed pointer.

## Decision

1. **Type.** `ptr<void>` and `ptr<const void>` are accepted raw-pointer types
   (`TGL-E2005` no longer rejects a `void` pointer target). `void` remains valid only
   as a raw-pointer target: `void` locals, `void` parameters, and `void` fields keep
   their existing rejections, and the existing pointer-shape rules stay in force
   (`ptr<void>?`, `ptr<void>[]`, and pointers to nullable or array targets are still
   rejected with `TGL-E2005`). `ptr<void>` prints as `ptr<void>` and `ptr<const void>`
   as `ptr<const void>`, and neither is printable with `System.out.println`
   (`TGL-E2006`, unchanged).
2. **C ABI compatibility.** `ptr<void>` and `ptr<const void>` are C ABI-compatible
   opaque pointers: they are accepted as `@Extern` method parameters, `@Extern` method
   returns, and `@Extern` static data field types (ADR 0022, ADR 0031) alongside the
   existing scalar and typed-pointer C ABI types. `void` itself is still not a
   value type, so an `@Extern` static data field declared with type `void` keeps
   its existing `TGL-E2005` field rejection, and the C ABI pointee rules for all
   other pointer types are unchanged.
3. **Allowed operations.** A `ptr<void>` / `ptr<const void>` value may be:
   - declared as a local, parameter, return type, instance or static field, and
     initialized, assigned, copied, and returned;
   - assigned `null` and compared with `null` (`==`, `!=`);
   - compared for equality with another pointer of the identical void pointer type
     (constness must match, as for every pointer type);
   - compared for ordering (`<`, `<=`, `>`, `>=`) against another identical void
     pointer type inside `unsafe` or an `@Unsafe` method, since an address comparison
     needs no pointee size;
   - implicitly converted from `ptr<void>` to `ptr<const void>`; the reverse
     conversion is `TGL-E2006`, as for all raw pointers;
   - explicitly cast with `as` inside `unsafe` to any C ABI-compatible pointer type
     (`ptr<int>`, `ptr<const int>`, `ptr<u8>`, ...), to `isize`/`usize`, and back;
   - passed to and returned from `@Extern` declarations and read from or written to
     `@Extern` static data fields under the existing `unsafe` gate (`TGL-E2028`).
4. **Rejected operations (`TGL-E2034`).** Since `void` has no byte size, an opaque void
   pointer cannot access memory or compute scaled element addresses. Inside `unsafe`
   the following are rejected with `TGL-E2034` and a message telling the programmer to
   cast to a typed pointer first (`p as ptr<T>`):
   - dereference read `*p` and write `*p = value`;
   - address-of a dereference `&*p` / `&mut *p`;
   - pointer indexing `p[i]` (read, write, compound assignment) and address-of a
     pointer index `&p[i]` / `&mut p[i]`;
   - pointer arithmetic `p + i`, `i + p`, `p - i`, the distance `p - q`, and compound
     `p += i` / `p -= i`.
   Outside `unsafe` the existing ADR 0022/0024/0025 gates still apply: dereference,
   address-of-dereference, pointer arithmetic, and address-of-index report
   `TGL-E2028` alongside `TGL-E2034`, while plain pointer indexing reports the
   `TGL-E2034` operand error directly.
5. **No implicit conversions with typed pointers.** `ptr<int>` does not implicitly
   assign, initialize, pass, or return as `ptr<void>` (nor `ptr<void>` as `ptr<int>`);
   those uses report `TGL-E2006`. Crossing between an opaque void pointer and a typed
   pointer requires an explicit `as` cast inside `unsafe`, consistent with ADR 0024's
   explicit-cast model. `ptr<T>` → `ptr<const T>` (and `ptr<void>` →
   `ptr<const void>`) remains the only implicit pointer conversion.
6. **Diagnostics, taint, and runtime.** No MIR or backend change: MIR maps every raw
   pointer type to `MirType::Pointer`, pointer-to-pointer and pointer-width-integer casts
   already lower to the existing `Cast` instruction, and `@Extern` functions and data
   keep the ADR 0022/ADR 0031 symbol rules. The ADR 0033 returned-local-address taint
   propagates through casts, so `ptr<void> opaque = &mut value as ptr<void>; return
   opaque;` is rejected with `TGL-E2034` as well. The crates stay free of Rust `unsafe`;
   no heap allocation, reference counting, runtime helper, or `@NoHeap`/`@Unsafe` rule
   changes.

## Limitations (explicitly not implemented)

- Opaque by design: there is no size, alignment, bounds, null, provenance, aliasing, or
  validity information for `ptr<void>`; casting it to `ptr<T>` and using it remains
  unchecked `unsafe` code that can dangle, alias, or go out of bounds, and no full
  memory-safety claim is made.
- No general pointer lifetime/validity tracking beyond the ADR 0032/ADR 0033
  returned-local-address rejections: storing a local address into a field, static field,
  extern data global, or memory location and returning it later still compiles.
- No function pointers (casting between `ptr<void>` and a function pointer is not
  possible because no function pointer type exists), no variadic `@Extern` declarations,
  no inline assembly, no C layout/struct ABI rules, and no array types.
- No `void` values or `void` dereference: `*p` never produces `void`; a typed pointer
  cast is required before any access. There is no `sizeof`/alignment query, no `void**`
  specific helper (an ordinary `ptr<ptr<void>>` is accepted as a pointer-to-void-pointer
  type under the same rules as `ptr<ptr<int>>`), and no implicit conversion from
  `ptr<void>` to a typed pointer.
- `ptr<const void>` is read-only at the Tegal type level only; a C function can still
  modify data behind a `ptr<const void>` handle since constness is not part of the C ABI.
- No `@Extern` data beyond C ABI-compatible scalar/pointer/void-pointer static fields,
  and no changes to `@NoHeap` or `@Unsafe` verification.

## Tests

- Type-checker test `void_pointer_rules_are_enforced`:
  - accepts `ptr<void>` and `ptr<const void>` parameters, returns, locals, and fields;
    implicit `ptr<void>` → `ptr<const void>`; explicit casts to and from `ptr<int>`
    and `usize`; ordering and equality comparisons; `null` comparison; `@Extern` method
    parameters and returns of type `ptr<void>` / `ptr<const void>`; and an `@Extern`
    static data field of type `ptr<void>`;
  - rejects with `TGL-E2034`: `*p`, `*p = 1`, `&*p`, `&mut *p`, `p[0]`, `p[0] = 1`,
    `&p[0]`, `&mut p[0]`, `p + 1`, `1 + p`, `p - 1`, `p - q`, `p += 1`, and `p -= 1`;
  - rejects implicit `ptr<int>` → `ptr<void>` and `ptr<void>` → `ptr<int>`
    initialization and returns with `TGL-E2006`;
  - rejects an unguarded `ptr<void> as usize` cast with `TGL-E2028`.
- Type-checker test `returning_a_local_address_through_a_local_pointer_is_rejected` adds
  `ptr<void> opaque = &mut value as ptr<void>; return opaque;` → `TGL-E2034`.
- CLI build test `build_runs_void_pointer_roundtrip_with_extern_c_object` compiles a C
  object with `void *` identity, bump, read, and address functions plus a
  `void *tegal_void_global` data symbol, builds with `--object`, runs the executable,
  and checks the output `40\n41\n41\n41\ntrue\ntrue\n`.

## Consequences

- C `void *` handles can be declared directly as `ptr<void>` / `ptr<const void>` in
  locals, fields, and `@Extern` signatures instead of being spelled as `usize` or a
  concretely typed pointer, while keeping memory access, indexing, and arithmetic
  behind an explicit typed cast.
- The change is limited to type checking; MIR, Cranelift code generation, the runtime,
  and `@NoHeap`/`@Unsafe` rules are untouched.
- The roadmap item stays partial/unchecked: pointer lifetime/validity tracking beyond
  ADR 0032/ADR 0033, function pointers, variadics, inline assembly, C layout rules, and
  array types remain open, and no full memory-safety claim is made.
