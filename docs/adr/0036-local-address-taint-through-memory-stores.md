# 0036 — Reject returning local addresses stored through fields and pointer stores

- **Status:** Accepted (Phase 5 partial slice; extends the ADR 0032/ADR 0033
  returned-local-address taint to field writes, static/extern-global writes, dereference
  stores, and pointer-index stores; interprocedural pointer lifetime/validity tracking,
  function pointers, variadics, inline assembly, C layout rules, and array types remain
  unimplemented; no full memory-safety claim)
- **Date:** Phase 5
- **Related:** [0022](0022-raw-pointers-and-c-abi-ffi.md),
  [0024](0024-casts-and-pointer-arithmetic.md),
  [0025](0025-pointer-indexing.md),
  [0027](0027-address-of-field.md),
  [0030](0030-address-of-static-field.md),
  [0031](0031-extern-data-globals.md),
  [0032](0032-reject-returned-local-address.md),
  [0033](0033-reject-returned-local-address-through-locals.md),
  [`../LANGUAGE_SPEC.md`](../LANGUAGE_SPEC.md),
  [`../MEMORY_MODEL.md`](../MEMORY_MODEL.md),
  [`../COMPILER_ARCHITECTURE.md`](../COMPILER_ARCHITECTURE.md),
  [`../DECISIONS.md`](../DECISIONS.md), [`../ROADMAP.md`](../ROADMAP.md)
- **Roadmap milestone:** Phase 5 — Memory safety (item "Raw-pointer operations and C ABI
  FFI rules", partial)

## Context

ADR 0032 rejected returning the direct address of a local variable (`&local`,
`&mut local`) with `TGL-E2034`, and ADR 0033 extended that rejection to local variables
that hold such an address through copies, casts, and pointer arithmetic. ADR 0033
explicitly listed the remaining dangling forms: storing `&mut value` into an object
field, a static field, an array element, or through `*slot`/`p[i]` and returning it
later still compiled and dangled.

For example:

```tegal
class Holder {
    ptr<int> slot;
}

class Main {
    static ptr<int> f() {
        int value = 1;
        unsafe {
            Holder holder = new Holder();
            holder.slot = &mut value;
            return holder.slot;
        }
    }
}
```

The returned pointer names the dead frame slot of `value`. The same happens through a
static field (`Holder.slot = &mut value; return Holder.slot;`), an external data
global declared with `@Extern` (`Native.slot = &mut value; return Native.slot;`), a
dereference store (`*address = &mut value; return *address;`), or a pointer-index
store (`slots[0] = &mut value; return slots[0];`).

## Decision

1. **Rule.** A `return` value that is derived from the address of a local variable
   through a field, static-field, or extern-global write, a dereference store, or a
   pointer-index store is rejected with `TGL-E2034` ("cannot return the address of a
   local variable: the pointer would dangle after the function returns"), exactly like
   the direct and local-variable forms of ADR 0032 and ADR 0033.
2. **Field taint.** The type checker keeps `local_address_fields: HashSet<FieldId>`.
   When a plain `=` assignment target is `HirExprKind::Field { field, .. }` and its
   value expression is local-address derived, `field` is recorded. Instance fields,
   static fields, and `@Extern` static fields all lower to `HirExprKind::Field` and
   are therefore covered by one rule.
3. **Indirect store taint.** The type checker keeps `local_address_indirect: bool`.
   When a plain `=` assignment target is `HirExprKind::Unary { operator: Dereference,
   .. }` and its value expression is local-address derived, the flag is set.
   `*p = v` lowers to `HirExprKind::Unary { Dereference }`, and pointer indexing
   (`p[i] = v`) lowers to `Dereference` of pointer addition (ADR 0025), so one rule
   covers both dereference stores and pointer-index stores.
4. **Propagation.** `is_local_address_derived` returns `true` for
   `HirExprKind::Field { field, .. }` when `field` is recorded, and for
   `HirExprKind::Unary { operator: Dereference, .. }` when
   `local_address_indirect` is set. The ADR 0033 propagation (locals, casts, moves,
   pointer arithmetic, assignment expressions) then carries the taint onward, so loading
   the stored pointer into a local, adding an offset, and returning it is rejected too.
5. **Model limits.** The state is per-unit and flow-insensitive, never clearing.
   Field tracking is per `FieldId` declaration, not per instance: once any instance of
   a class stores a local address in a field, every read of that field declaration is
   derived. The indirect flag is per unit: once any tainted store through `*p`/`p[i]`
   occurs, every dereference or index read expression in the unit is derived. Both
   over-approximate (false positives) and never under-approximate.
6. **Unaffected forms.** Storing a value that is not derived from a local address
   (`5`, `&mut box.value`, `&Type.field`, a pointer parameter) taints nothing.
   Fields with different `FieldId`s remain untainted, and returning an untracked
   parameter pointer, field address, static-field address, or a dereference read in a
   unit with no indirect tainted store stays accepted.
7. **Scope.** Type-checker only: no HIR, MIR, Cranelift, or runtime changes, no new
   diagnostics code, no syntax or `@Unsafe`/`@NoHeap` changes, and no Rust `unsafe`
   or reference counting.

## How this change could still be unsound

- The taint still does not cross function calls: a helper that receives `&mut value`
  as an argument and stores it into a field, a static field, or through a pointer is
  not analyzed, so returning the stored value later can still dangle. Calls do not
  propagate parameter or return taint.
- Field taint is keyed by `FieldId`, not by object identity or path: field-insensitive
  reads are rejected (false positive) but no dangling store is accepted. Objects with a
  field of the same declaration are indistinguishable, and `p[i]` stores are covered
  by the unit-wide indirect flag only when the stored value is itself derived.
- Aliasing through calls or copies of pointers passed to helpers is not tracked;
  `local_address_indirect` is all-or-nothing once set.
- Only plain `=` assignments are analyzed. Compound assignments are not tainted
  (ADR 0033 has the same restriction), and there is no branch-sensitive or loop-aware
  dataflow: the taint never clears after reassignment.
- Structs and arrays have no runtime layout or field access yet, so their stores are
  not analyzed; the flag covers pointer indexing only because it lowers to
  `Dereference`. Future expression forms that load memory without `Field` or
  `Dereference` must extend `is_local_address_derived` or default to derived.
- No lifetime/validity checking of pointers obtained from calls or unrelated integer
  casts, no bounds/null/alignment/aliasing/provenance/use-after-free checks, no function
  pointers, variadic `@Extern`, inline assembly, or C layout/struct ABI rules.
- No full memory-safety claim; this slice extends the partial Phase 5 raw-pointer/FFI
  subset only.

## Tests

- Type-checker test `returning_a_local_address_stored_through_memory_is_rejected`
  rejects with `TGL-E2034`: `holder.slot = &mut value; return holder.slot;`,
  static field `Holder.slot = &mut value; return Holder.slot;`, extern global
  `Native.slot = &mut value; return Native.slot;`, dereference store
  `*address = &mut value; return *address;`, pointer-index store
  `slots[0] = &mut value; return slots[0];`, a loaded local
  (`ptr<int> p = holder.slot; return p;`), arithmetic on a loaded field value
  (`return holder.slot + 1;`), and an assignment expression used directly in a return.
- Type-checker test `storing_unrelated_pointers_does_not_taint_returns` accepts:
  storing and returning a pointer parameter through a field, loading that field into a
  local and returning the copy, storing a tainted local address into a field and then
  returning an unrelated pointer parameter, storing a tainted value into one field
  while returning a different field, storing a tainted local address and then returning
  `&mut Counter.count`, `*slot = 5; *alias = *slot + 1; return *slot;`, and storing a
  tainted value through a pointer index followed by returning an unrelated integer
  local.

## Consequences

- Returning a local address that was stored in a field, a static or extern global, or
  through a pointer no longer compiles into a dangling pointer in safe or unsafe code;
  the rejection is a compile-time `TGL-E2034` with no runtime cost and no new pass.
- Flow-insensitive over-approximation may reject programs that store a local address and
  later read the field after a safe overwrite; this matches the ADR 0033 model.
- The roadmap item stays partial/unchecked: interprocedural pointer taint, function
  pointers, variadics, inline assembly, C layout rules, and array types remain open, and
  no full memory-safety claim is made.
