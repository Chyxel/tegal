# 0008 — Member visibility enforcement (Phase 4 access-control slice)

**Status:** Accepted (amended by [ADR 0011](0011-oop-object-model.md): `protected` also grants subclass access across modules, and object layout/code generation is implemented)  
**Roadmap milestone:** Phase 4 — OOP (type-checking slice only)

## Context

ADR 0006 enforced visibility for top-level types: a non-public type cannot be
referenced from another module (`TGL-E2018`). Member-level access modifiers were
parsed and recorded, but not checked: `private`, `protected`, and the default
(no modifier) had no effect, so any module could read or call any field, method,
or constructor of a type it could see.

The Phase 4 roadmap gate includes "Methods and access control". Object layout,
field initialization, constructors at runtime, inheritance, interfaces
implementation checks, and dispatch are still unimplemented (`TGL-E3002` in MIR);
this ADR covers only access control in `tegal-typeck` and the visibility carried
in typed HIR.

## Decision

### Visibility levels

Every field, method, and constructor has exactly one `MemberVisibility`:

| Source modifier | `MemberVisibility` | Accessible from |
| --------------- | ------------------ | --------------- |
| `private`       | `Private`          | the declaring type only |
| `protected`     | `Protected`        | the declaring module and the declaring type; subclasses in any module per ADR 0011 |
| none            | `Module` (default) | the declaring module |
| `public`        | `Public`           | any module where the declaring type is accessible |

- A source module is one `.tgl` file passed to a `tegalc` command (ADR 0006).
- Members of the declaring type are always accessible inside that type,
  regardless of the current module.
- `Private` members are rejected from any other type, including another type in
  the same module (`TGL-E2019`).
- `Module` and `Protected` members are accessible from another type in the same
  module but rejected from another module (`TGL-E2019`).
- `Public` members are accessible across modules; the owning type must still be
  accessible (`TGL-E2018` otherwise). When the owning type is not accessible,
  `TGL-E2019` is suppressed to avoid a cascading diagnostic.
- The rules apply uniformly to instance and static fields, instance and static
  methods, and constructors (`new` requires an accessible constructor). Field
  reads, field writes, and method calls all use the same check.
- Top-level types accept only `public` or no access modifier. `private` or
  `protected` on a top-level type, and conflicting access modifiers on a type,
  member, or constructor, report `TGL-E2004`.

### HIR representation

- `tegal-hir` defines `MemberVisibility { Module, Private, Protected, Public }`
  with a `keyword()` helper returning the source keyword for the explicit
  forms.
- `HirField::visibility` and `HirFunction::visibility` record the resolved
  level; `HirType::is_public` remains the type-level flag from ADR 0006.
- `tegal-hir::dump` prints `private`, `protected`, or `public` for explicit
  member visibility and omits the word for the default `Module` level
  (for example `field #0 secret: int private` or
  `function #0 A.open public static(): int`).

### Diagnostics

- `TGL-E2019`: member is not accessible from the current type or module. The
  message names the member kind and reports the declaring location as a
  related "declared here" note.
- `TGL-E2004` is reused for invalid access-modifier combinations on types,
  members, and constructors.
- `TGL-E2018` remains the type-level diagnostic from ADR 0006.

## Limitations and out of scope

- At the time of ADR 0008, inheritance was not implemented, so `protected`
  granted no subclass access and was treated as module-level visibility. This
  was amended by ADR 0011 when single inheritance landed: `protected` now
  also grants subclass access in any module.
- No package-level (cross-module same-package) visibility distinct from
  module-level visibility; the default and `protected` checks compare module
  IDs, not package names.
- No nested types, re-exports, or friend/assembly-level access.
- Access control is compile-time only. MIR lowering and code generation still
  reject instance members, objects, constructors, and arrays with
  `TGL-E3002`; this ADR adds no runtime representation or layout.
- No runtime or verifier enforcement of field privacy beyond the type checker.
- Proposed ecosystem primitives (`docs/LANGUAGE_SPEC.md` §15, ADR 0007) are
  outside this ADR and remain unimplemented.

## Consequences

- Cross-module use of non-public members is rejected in `tegalc check`, `hir`,
  `mir`, and `build` instead of passing type checking.
- Positive tests in `crates/tegal-typeck/tests/typeck.rs`: visibility recorded
  in HIR for fields, methods, and constructors; same-type `private` access;
  same-module `protected` and default access; cross-module `public` access;
  HIR dump text for visibility.
- Negative tests in `crates/tegal-typeck/tests/typeck.rs`: cross-module default
  and `protected` fields/methods (`TGL-E2019`), `private` fields, writes,
  methods, static methods, constructors, and static fields outside the
  declaring type (`TGL-E2019`), conflicting or invalid access modifiers
  (`TGL-E2004`), non-public owning types (`TGL-E2018` only), and CLI coverage
  in `crates/tegalc/tests/cli.rs`.
- ADR 0006's limitation "No member-level access control" is superseded by this
  ADR; its module and import rules remain in force.
- Future inheritance work must decide whether `protected` gains subclass access
  and update this ADR, the type checker, and its tests together.
