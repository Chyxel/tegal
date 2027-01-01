# 0011 — OOP object model, layout, dispatch, and runtime allocation (Phase 4)

**Status:** Accepted  
**Roadmap milestone:** Phase 4 — OOP

## Context

Phase 4 adds classes, fields, constructors, methods, static members, single
inheritance, interfaces, abstract classes, and static/dynamic dispatch. Before
this ADR, class declarations were type-checked only (ADR 0008 covered
member-level visibility), and MIR lowering rejected `new`, `this`, fields, and
instance methods with `TGL-E3001`.

The memory model forbids a GC and implicit reference counting, and requires
allocation to be explicit and deterministic. Phase 5 owns ownership, borrowing,
lifetimes, and deterministic destruction; Phase 4 therefore defines only a
minimal explicit heap allocation boundary for `new`.

## Decision

### Type relationships and checks

- A class may `extends` at most one class and `implements` zero or more
  interfaces. An interface may `extends` zero or more interfaces and cannot
  `implements`. Structs and enums cannot participate in inheritance.
- Resolved supertypes are stored in HIR (`HirType::extends` and
  `HirType::implements`). Cycles, extending a `final` class, and kind
  mismatches report `TGL-E2020`.
- A concrete (non-`abstract`) class must implement every abstract method
  inherited from its superclass chain and every method of its implemented
  interfaces, including inherited interface methods. Missing implementations
  report `TGL-E2021`.
- An instance method that overrides an inherited method must have an identical
  parameter list and return type, must not be static, and must not reduce
  visibility. A static method cannot hide an inherited instance method.
  Violations report `TGL-E2020`.
- Interface methods are implicitly `public` when no access modifier is
  written; explicit `private` or `protected` interface methods and interface
  fields report `TGL-E2004`. A class method implementing an interface method
  must be `public` (`TGL-E2020`).
- Member lookup walks the class chain for fields and methods, then implemented
  or extended interfaces for methods. Subclasses see inherited members;
  `private` members of a superclass are still reported as inaccessible
  (`TGL-E2019`).
- `protected` now grants access to the declaring type, its subclasses in any
  module, and the declaring module. This amends the limitation recorded in
  ADR 0008.
- `super` is available inside instance contexts of a class with a superclass:
  `super(...)` invokes a superclass constructor and is only valid as the first
  statement of a constructor; `super.member` accesses a superclass member
  and `super.method(...)` performs a non-virtual (static) call to the
  superclass implementation. Calling an abstract method through `super` and
  using `super` outside a suitable class report `TGL-E2020`.
- `@Override` and other annotations remain unsupported (`TGL-E2002`).
- Constructors are not inherited and overloading is still unsupported. A
  constructor without an explicit `super(...)` call implicitly invokes the
  superclass no-argument constructor, which must exist and be accessible
  (`TGL-E2020`/`TGL-E2019`). A class without an explicit constructor gets a
  synthetic no-argument constructor that performs the same implicit chain.

### Object layout and ABI

- Object references are pointer values, represented as `MirType::Reference`
  in MIR together with `String` and arrays.
- Every object starts with an 8-byte runtime type-id header at byte offset 0.
  The type id is `TypeDefId::raw()` of the concrete class, stored as a 64-bit
  integer.
- Instance fields follow the header in 8-byte slots, base-class fields first
  in declaration order, then derived-class fields in declaration order. Field
  offset is `8 + 8 * field_index` across the full inheritance chain. Each field
  value is stored and loaded with the scalar type of its declared field type
  inside its slot; unused bytes of the slot stay zero.
- Object size is `8 + 8 * instance_field_count`, including inherited fields.
- Static fields are module-local 8-byte globals with a deterministic symbol
  (`tegal_global_<index>`). Arrays and structs are still outside code
  generation (`TGL-E3001`).
- `new C(args)` allocates an object with the runtime helper
  `tegal_alloc(size)`, stores the concrete type id in the header, and then
  calls `C`'s constructor with the new reference as `this`. Instance field
  initializers of the class run after the superclass constructor and before
  the rest of the constructor body.
- The runtime provides `tegal_alloc`, which zero-initializes the requested
  bytes with `calloc` and terminates the process with exit status 1 after
  writing a diagnostic to stderr on allocation failure. There is no
  deallocation in Phase 4; objects live until process exit. `new` is an
  explicit allocation and is not allowed in a future verified no-heap path.
- Receiver accesses (field load/store and instance method calls) emit a
  runtime null check through `tegal_null_check`, which writes
  `tegal runtime error: null reference` to stderr and terminates the process
  with exit status 1 when the reference is null. `new` never produces null;
  comparisons with `null` remain value comparisons.
- Static field initializers must be compile-time constants in the current
  subset: an integer, float, boolean, character, or `null` literal, optionally
  with unary `+`/`-` on numeric literals. Other static initializers report
  `TGL-E3001`. Static fields without an initializer are zero/null initialized.
  There is no runtime `<clinit>` in Phase 4.

### MIR additions

- `MirUnit` gains `globals: Vec<MirGlobal>` for static fields.
- New instructions: `NewObject { dest, type_id, size }`,
  `LoadField { dest, object, offset }`,
  `StoreField { object, offset, value }`,
  `LoadGlobal { dest, global }`, `StoreGlobal { global, value }`, and
  `CheckNonNull { value }`.
- Non-static methods and constructors have an implicit first `this` parameter
  local of type `MirType::Reference`; their HIR parameters follow it.
- Constructors return `void`. Default constructors are synthesized by MIR
  lowering for classes without an explicit constructor.

### Dispatch

- Static methods, `super` calls, `private` instance methods, and instance
  methods on classes without overriding subtypes are lowered to direct calls.
- Other instance and interface calls are lowered to a deterministic synthetic
  dispatcher function keyed by (declared receiver type, method name). The
  dispatcher loads the type id from offset 0 of `this`, compares it against
  every concrete subtype in declaration order, and calls the selected
  implementation; an unreachable fallback traps.
- No virtual method tables are emitted yet. Dynamic dispatch therefore uses a
  generated compare/branch chain instead of a vtable or interface table. This
  is a deliberate Phase 4 implementation choice; replacing it later must
  preserve the same semantics.

### Diagnostics

- `TGL-E2020`: invalid inheritance, override, `super`, or dispatch rule.
- `TGL-E2021`: concrete class does not implement an abstract/interface method.
- `TGL-E2019`: unchanged member visibility diagnostic, extended with subclass
  access for `protected`.
- `TGL-E2004`: invalid interface member modifiers/fields.
- `TGL-E3001`: unsupported static initializer or unsupported type construct in
  MIR lowering.

## Limitations and out of scope

- No generics, nested types, method/constructor overloading, varargs, or
  interface default/static methods.
- No `instanceof`, casts, virtual tables, method finality checks, or
  reflection.
- No runtime destruction, GC, reference counting, or ownership checking;
  Phase 5 owns that. Phase 4 is therefore not a memory-safety claim.
- No field or method layout metadata in DWARF debug information.
- Structs, arrays, and enum payloads remain outside code generation.
- Static field initialization is constant-only; no class initialization
  ordering or circular static-initializer analysis.
- Non-nullable reference fields or static fields without initializers are
  zero-initialized to null; dereferencing them terminates at runtime through
  `tegal_null_check` instead of being rejected statically. Definite-assignment
  and flow-sensitive nullability checking belong to Phase 5.

## Consequences

- Type checking enforces inheritance/interface/abstract/override rules and
  `protected` subclass access; `generic_inheritance_and_annotation_constructs_outside_subset_are_reported`
  no longer rejects `extends`/`implements` as unsupported.
- MIR lowering emits object, field, global, constructor, and dispatch
  operations; the Cranelift backend lowers them to loads/stores, calls, and
  runtime allocation/null-check helpers.
- The C runtime gains `tegal_alloc` and `tegal_null_check`; linker flow is
  unchanged.
- Positive and negative tests cover type checking, MIR lowering, backend object
  emission, native execution across modules, and rejection cases for invalid
  inheritance, visibility, abstract/interface completeness, unsupported static
  initializers, null dereferences, and abstract/interface instantiation.
