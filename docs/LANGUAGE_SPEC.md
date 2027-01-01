<p align="center">
  <img src="../resources/assets/icons/svg/tegal-ikon.svg" alt="Tegal" width="40" height="40">
</p>

# Tegal Language Specification — Draft pre-alpha-0.00.1

This document is a design baseline. Syntax and semantics marked **proposed** require
implementation tests and may be refined before language stabilization.

**Implementation status:** the executable subset is implemented through ADR 0006, with
member-level visibility enforcement added by ADR 0008, `struct`/`enum` declarations and
integer-ordinal enum values added by ADR 0009, and `docs/DECISIONS.md` is
authoritative for accepted decisions. Sections 1–14 describe design
targets unless a roadmap item or ADR records implementation. Section 15 is entirely
**proposed / planned** coverage-first ecosystem scope: it is not implemented, mature, or
audited, and its features are not part of the current grammar (ADR 0002).

## 1. Identity

- Name: Tegal
- Source extension: `.tgl`
- Compiler: `tegalc`
- Static, strong typing
- Ahead-of-time native compilation
- No VM and no garbage collector
- Java-inspired syntax with systems extensions

## 2. Program structure

```java
package com.example;

public class Main {
    public static void main(String[] args) {
        System.out.println("Hello from Tegal!");
    }
}
```

`package` maps to a module namespace. `import` makes external symbols available.

```java
import com.example.models.User;
```

Single-type imports only (no wildcard or static imports in the current grammar). A type is
visible from other modules only when declared `public`; a qualified name such as
`com.example.models.User` also resolves without an import. The implemented multi-file
resolution rules are recorded in `docs/adr/0006-multi-file-modules.md`.

Member visibility is checked too: `private` members are accessible only inside the
declaring type, members without a modifier and `protected` members only inside the
declaring source module, and `public` members from any module where the declaring type is
accessible. These rules are recorded in `docs/adr/0008-member-visibility.md`.

## 3. Primitive types

Proposed types:

- `boolean`
- `byte`, `short`, `int`, `long`
- `u8`, `u16`, `u32`, `u64`
- `isize`, `usize`
- `float`, `double`
- `char`
- `String` (standard-library owned string type)

Raw pointer types `ptr<T>` (read/write pointee) and `ptr<const T>` (read-only pointee)
are an initial Phase 5 subset (ADR 0022), extended with explicit `as` casts (including
floating-point casts in ADR 0029), raw pointer arithmetic in ADR 0024, raw-pointer
indexing (`p[i]`) in ADR 0025, address-of a static field (`&Type.field`) in
ADR 0030, extern data globals (`@Extern("symbol")` static fields) in ADR 0031,
rejection of directly returned local addresses in ADR 0032, rejection of local
addresses returned through local variables in ADR 0033, rejection of local addresses
returned after field, static-field, extern-global, dereference, or pointer-index
stores in ADR 0036, and opaque C `void *`
pointers (`ptr<void>` / `ptr<const void>`) in ADR 0034;
see §13.

Exact overflow rules, conversions beyond the ADR 0024 `as` subset, ABI, and Unicode
rules must be specified before stabilization.

## 4. Bindings

```java
int count = 10;
var inferred = 42;
final int limit = 100;
```

`final` makes a binding immutable. Mutability rules must be consistent across fields,
locals, and references.

Phase 5 subset (ADR 0012): a local with an explicit type may be declared without an
initializer (`int x;`) and must be definitely assigned before any read (`TGL-E2022`);
`var` still requires an initializer and `final` locals must be initialized. Reads before
initialization and use of a moved binding are rejected statically.

## 5. Functions

```java
public static int add(int left, int right) {
    return left + right;
}
```

Functions have statically checked parameter and return types. Type inference may infer local
types, but public API signatures should be explicit or deterministically inferable.

## 6. Classes and interfaces

```java
public class User {
    private String name;

    public User(String name) {
        this.name = name;
    }

    public String getName() {
        return this.name;
    }
}
```

Member access modifiers follow `docs/adr/0008-member-visibility.md` as amended by ADR 0011:
`private` is limited to the declaring type, no modifier is limited to the declaring source
module, `protected` covers the declaring module and subclasses in any module, and `public`
is accessible across modules.

The initial Phase 4 object model (`docs/adr/0011-oop-object-model.md`) implements:

- single class inheritance (`extends`) and multiple interface implementation
  (`implements`, with `interface extends interface`); structs and enums cannot inherit;
- `abstract` classes/methods and `final` classes/methods; concrete classes must implement
  every inherited abstract and interface method (`TGL-E2021`), and invalid
  inheritance/override/`super` rules report `TGL-E2020`;
- instance fields and methods, constructors with `this`, `super.member`, `super(...)`
  (first statement only), field initializers, and synthetic implicit constructors;
- static fields (compile-time constant initializers only, no runtime `<clinit>`) and static
  methods;
- `new` allocating a zero-initialized heap object through `tegal_alloc` (`tegal_free`
  releases non-escaping explicit `heap` locals per ADR 0016; escaping heap objects are
  still never freed; no GC or implicit reference counting; explicit `shared`/`weak`
  local bindings use opt-in reference counts per ADR 0021, §11);
- 8-byte type-id header at offset 0 and 8-byte field slots laid out base-class first;
  receiver accesses run a runtime null check (`tegal_null_check`) that terminates with exit
  status 1 on null;
- dynamic dispatch through generated compare/branch dispatchers keyed by declared receiver
  type and method (direct calls for static/`super`/`private` methods; no virtual tables
  emitted yet).

Not implemented yet: generics, nested types, method/constructor overloading, varargs,
interface default/static methods, `@Override` and other annotations (`TGL-E2002`),
`instanceof`, casts, arrays, runtime structs/enum payloads, exceptions, GC, and implicit
reference counting. User-defined destructors are part of the Phase 5 `drop()` subset
(ADR 0020), and explicit `shared`/`weak` local bindings use an opt-in ARC subset
(ADR 0021). Non-nullable reference fields without initializers are
zero-initialized to null and caught by the runtime null check rather than statically;
Phase 4 is not a memory-safety claim (Phase 5 owns that).

### 6.1 Struct and enum declarations (Phase 2 grammar slice, ADR 0009)

```java
public struct Point {
    int x;
    int y;
}

enum Color {
    RED,
    GREEN,
    BLUE
}
```

- `struct` declares a value type whose body contains only field declarations; methods
  and constructors are rejected by the parser (`TGL-E1000`). Structs may carry `public`
  and annotations; `static` fields and `abstract struct` are rejected (`TGL-E2004`).
  Struct construction, layout, and runtime field access are **not implemented**: `new
  Point()` and struct-typed parameters fail code generation (`TGL-E3001`/`TGL-E2009`).
- `enum` declares named constants in declaration order; a trailing comma or semicolon is
  accepted, an empty body is valid, and duplicate names are rejected (`TGL-E1000`).
  Constants are accessed through the enum type (`Color.RED`); an unknown constant is
  `TGL-E2007`, and accessing a constant through a value is `TGL-E2009`.
- Enums are nominal types: `Color` and `int` are not interchangeable (`TGL-E2006`), and
  `==`/`!=` compare two values of the same enum declaration. Printing an enum directly is
  not supported yet (`TGL-E2006`).
- At runtime an enum value is an integer ordinal (zero-based declaration order, `i64`
  in the current Cranelift backend); payload-carrying variants, explicit discriminants,
  `switch`/pattern matching, and enum helper methods are not implemented.

Single class inheritance:

```java
class Animal {
    public void speak() {}
}

class Dog extends Animal {
    @Override
    public void speak() {
        System.out.println("Woof");
    }
}
```

Multiple interface implementation is allowed. Composition is encouraged. Multiple class
inheritance is not supported in the initial design. The `@Override` annotation above
shows design intent only: annotations are not implemented yet (`TGL-E2002`) and overrides
are checked structurally without them.

## 7. Generics

```java
class Box<T> {
    private T value;

    public Box(T value) {
        this.value = value;
    }

    public T get() {
        return value;
    }
}
```

Primary implementation strategy: monomorphization. Constraints, variance, and specialization
remain to be specified.

## 8. Nullability

Nullable types are explicit:

```java
User? maybeUser = findUser(42);

if (maybeUser != null) {
    System.out.println(maybeUser.getName());
}
```

Optional chaining may be supported:

```java
String? name = maybeUser?.getName();
```

The language must define flow-sensitive null narrowing and whether nullable references have
the same representation as non-null references. Flow-sensitive narrowing and optional
chaining are not implemented yet; in the Phase 4 subset nullable references share the
pointer representation of non-null references and receiver accesses emit a runtime null
check that terminates the process with exit status 1 (`tegal_null_check`, ADR 0011).
`null` is also assignable to and comparable with any raw-pointer type (`ptr<T>` or
`ptr<const T>`, ADR 0022); raw-pointer types themselves cannot be marked nullable.

## 9. Allocation and storage

Proposed forms:

```java
stack User local = new User("A");
heap User persistent = new User("B");
inline User embedded = new User("C");
```

Static storage:

```java
static final int MAX_USERS = 100;
```

Semantics:
- `stack`: storage is stack-bound; references cannot outlive the owning frame.
- `heap`: dynamic storage with deterministic ownership/destruction.
- `inline`: value is stored directly in its containing storage, with no separate object allocation.
- `static`: program-lifetime storage, subject to initialization and thread-safety rules.

The exact grammar for `static` object initialization is not finalized. In the current
Phase 5 subset, `new` allocates zero-initialized storage: `tegal_alloc` when the reference
may outlive the allocating frame, or a frame slot when escape analysis proves the
reference cannot escape (ADR 0013). ADR 0015 implements `stack`, `heap`, and `inline` as
explicit storage modifiers on local `new` declarations: `heap` always allocates through
`tegal_alloc`, while `stack` and `inline` use a frame slot and are rejected when the
allocation escapes or may execute more than once (`TGL-E2030`); invalid storage
declarations report `TGL-E2029`. Non-escaping explicit `heap` locals are released
deterministically through `tegal_free` at their lexical scope exit (`return`, `break`,
`continue`, and normal block ends; ADR 0016, ADR 0017); escaping heap objects and
automatic heap placements are still never freed, and there is no GC or implicit
reference counting; explicit `shared`/`weak` local bindings use opt-in reference counts
(ADR 0021, §11). `inline` does not yet embed fields in an enclosing object's layout, and static
object initialization remains unimplemented.

No-heap contract:

```java
@NoHeap
public static int calculate(int a, int b) {
    return a + b;
}
```

Phase 5 implements `@NoHeap` for concrete methods and as a contract on abstract and
interface method declarations (ADR 0012). Verification runs in the type checker and
rejects `new`, constructor/`super(...)` calls, builtin `print`/`println` calls, calls to
functions that are not proven allocation-free or explicitly annotated `@NoHeap`, and
overrides, implementations, or interface refinements of a `@NoHeap` method that omit the
annotation (`TGL-E2027`). Calls through a `@NoHeap` abstract/interface contract are
allowed because every implementation is required to preserve the annotation.
Whole-program inference over concrete helpers is implemented in ADR 0019, and ADR 0023
extends it to unannotated bodyless abstract/interface declarations when at least one
concrete implementation exists and every effective concrete implementation is proven;
a declaration with no concrete implementation remains unproven unless explicitly
annotated `@NoHeap`. Separate-compilation summaries are not implemented. A verified
no-heap method may still call only the proven or explicitly annotated subset; the runtime
and standard library are not verified no-heap.

A no-heap contract must be verified transitively across calls and compiler-generated operations.
The compiler must reject a call path that may allocate dynamically unless a valid proof or
explicitly specified exception exists.

## 10. Ownership and borrowing

Implicit inference is preferred when unambiguous. Explicit syntax is available:

```java
User user = new User("Alex");
User moved = move user;
```

After a move, the original binding is unavailable unless reinitialized.

Shared borrow:

```java
borrow User view = user;
```

Exclusive mutable borrow:

```java
borrow mut User edit = user;
```

Rules:
- Multiple shared borrows may coexist.
- An exclusive mutable borrow cannot overlap another borrow.
- A borrow cannot outlive its owner.
- Safe code cannot dereference invalid references.
- The compiler infers regions/lifetimes internally; ordinary users do not write lifetime parameters.

Phase 5 subset status (ADR 0012): explicit `move`, shared `borrow`, and exclusive
`borrow mut` declarations are parsed, type-checked, and lowered. `move` requires a local
binding and invalidates it until reinitialized (`TGL-E2023`, `TGL-E2024`). Borrows are
lexical block-scoped bindings of local class/interface values: multiple shared borrows
are accepted, an exclusive borrow cannot overlap any other borrow, and the owner cannot
be moved, assigned, mutated, used as a value, or method-called while borrowed
(`TGL-E2025`). Borrow bindings cannot be reassigned, moved, used as values, or borrowed
again (`TGL-E2026`); shared borrows allow field reads only while exclusive borrows allow
field reads/writes and method calls. Borrow bindings are visible only inside their
declaring block, while their active regions are inferred from last use (ADR 0018): a
borrow stays active from its declaration through the last statement of its declaring
block that uses it, a loop that uses a borrow keeps the region live across the whole
loop, and the owner can be moved, assigned, or mutated after the region ends. This
region inference is statement-granular and single-function; interprocedural or
field-sensitive regions, field splitting, reborrowing, explicit region annotations, and
runtime borrow tracking are not implemented. Implicit ownership inference, escapes,
destruction, and runtime move/borrow operations are not implemented; the runtime
treats both move and borrow bindings as ordinary references, and the static subset is
not a full memory-safety guarantee. Escape analysis in MIR selects frame stack storage
for `new` objects whose reference cannot escape the allocating frame (ADR 0013); it is
a placement decision, not a lifetime annotation in the source language.

The exact rules for field splitting, reborrowing, closures, and async suspension need dedicated
specification before implementation.

## 11. Shared ownership

Explicit ARC:

```java
shared User first = new User("Alex");
shared User second = first;
```

Weak reference:

```java
weak User observer = first;
```

ARC is deterministic reference counting, not garbage collection. Strong-reference cycles can
leak; weak references and documented cycle-breaking patterns are required.

Thread-safe and non-thread-safe shared ownership variants must be distinguished in the type system.

Phase 5 subset status (ADR 0021): explicit `shared` and `weak` local bindings of
non-nullable class types are implemented with opt-in reference counting. Ordinary owned
objects are never reference-counted, and no retain/release operations are emitted for
ordinary allocation, copying, parameter passing, returns, field access, or method
calls. A `shared` binding is initialized from `new Class(...)` (strong count one) or
another `shared` binding (one retain); `shared` assignment accepts only `=` from `new`
or another `shared` binding and releases the previous reference after evaluating the
new one. A `weak` binding is initialized from a `shared` binding and supports only
`upgrade()`, whose nullable temporary strong reference is released after the enclosing
statement or condition and may only be compared with `null` in this subset (`TGL-E2033`
for wider uses). A `shared` binding supports only field reads/writes, shared/weak
initialization or assignment, and use as a `weak` initializer (`TGL-E2033` otherwise).
Both kinds must have an initializer, cannot combine with `stack`/`heap`/`inline` storage,
and report `TGL-E2032` for invalid declarations, initializers, or assignments; classes
with a `drop()` in their inheritance chain cannot be allocated as `shared` in this
subset (`TGL-E2032`). Binding scope exit releases each shared/weak reference in reverse
declaration order at normal block/branch/loop ends, before `return`, and before
`break`/`continue`. The runtime uses non-atomic `int64` counts in a
`[strong][weak][payload]` block; strong cycles leak, weak handles keep the block
allocated until released, and `upgrade()` returns null once the strong count is zero. No
thread-safe/atomic variant, shared fields/parameters/returns, arrays, interfaces,
destructors at zero strong count, or cycle collector is implemented; count checks are
runtime checks that terminate on invalid release, not a full memory-safety proof.

## 12. Destruction

Owned resources are destroyed deterministically when ownership ends. Destruction must occur
exactly once. Destructors must have well-defined ordering, panic behavior, and interaction with
partially initialized objects.

Phase 5 subset status (ADR 0016, ADR 0017, ADR 0020): a class may declare a
compiler-invoked destructor `void drop()` that is non-static, non-abstract, has no
parameters, returns `void`, and is not `@Unsafe` (also rejected in interfaces, structs,
and enums; direct calls are rejected with `TGL-E2031`). Non-escaping objects whose class
or a base class declares `drop()` run the most-derived-first destructor chain at their
lexical scope exit, in reverse declaration order, including nested blocks, loops,
`return`, `break`, and `continue`. Non-escaping explicit `heap` locals are also released
deterministically through `tegal_free` at their lexical scope exit, after the destructor
chain. Escape analysis keeps destructor calls and releases only when the allocation
cannot escape the function, no aliasing reference is copied to an outer-scope local,
and every destructor in the chain has a receiver escape summary that does not let
`this` escape (ADR 0035).
Escaping heap objects, automatic heap placements that escape, field drop order,
panic/unwinding behavior, partial-initialization cleanup, and runtime double-destroy
checks remain unimplemented. A class that declares `drop()` anywhere in its inheritance
chain cannot be allocated as `shared` in the ADR 0021 subset (`TGL-E2032`) because
shared release does not invoke user destructors yet.

## 13. Unsafe and FFI

```java
class Native {
    @Extern("tegal_add")
    static int add(int left, int right);

    static int bump() {
        int value = 40;
        unsafe {
            ptr<int> p = &mut value;
            *p = *p + 2;
            return Native.add(value, 0);
        }
    }
}
```

Unsafe code must be isolated and documented. Safe APIs wrapping unsafe code must uphold their
safety contracts. C ABI interoperability is an initial Phase 5 subset (ADR 0022).

Phase 5 subset status (ADR 0012, ADR 0022): methods may carry `@Unsafe`, including as
contracts on abstract and interface method declarations. Calling an `@Unsafe` method
requires the call site to be inside an `unsafe { ... }` block or inside another `@Unsafe`
method (`TGL-E2028`). Overrides, interface implementations, and interface refinements must
preserve `@Unsafe`; adding `@Unsafe` to an override of a safe method is rejected
(`TGL-E2028`); `@Unsafe` cannot be combined with `@NoHeap`. `unsafe` blocks are lexically
scoped block statements accepted in any method body. ADR 0022 adds raw-pointer operations
and C ABI FFI declarations to that gate:

- **Pointer types.** `ptr<T>` is a read/write raw pointer and `ptr<const T>` is read-only.
  A pointer target cannot be nullable or an array, and pointer types cannot be
  nullable or array element types (`TGL-E2005`). `ptr<void>` and `ptr<const void>` are
  opaque C `void *` pointers (ADR 0034): they can be declared, initialized, assigned,
  copied, returned, compared with `null`, compared for equality with the identical void
  pointer type, compared for ordering with the identical void pointer type under
  `unsafe`, implicitly converted from `ptr<void>` to `ptr<const void>`, explicitly cast
  to or from a C ABI-compatible pointer type or `isize`/`usize` in `unsafe`, passed and
  returned across `@Extern`, and read or written as `@Extern` static fields under
  `unsafe`; dereference, address-of a dereference, indexing, address-of an index, and
  pointer arithmetic on a void pointer are rejected (`TGL-E2034`) until the pointer is
  cast to a typed pointer, and there is no implicit conversion between `ptr<void>` and
  typed pointers (`TGL-E2006`). `ptr<T>` converts implicitly to
  `ptr<const T>`; the reverse conversion is rejected (`TGL-E2006`). `null` is assignable to
  any pointer type and comparable with a pointer; pointer equality requires identical
  pointee types, pointer ordering comparisons (`<`, `<=`, `>`, `>=`) require identical
  C ABI-compatible pointee types (including void pointers) and an `unsafe` block or
  `@Unsafe` method
  (`TGL-E2028`), and other pointer operators are rejected (`TGL-E2006`). Pointer types have
  no members (`TGL-E2007`) and cannot be printed (`TGL-E2006`).
- **Address-of and dereference.** `&local` produces `ptr<const T>` and `&mut local`
  produces `ptr<T>`; local variables, parameters, raw-pointer indices (ADR 0026), and
  instance fields with an explicit receiver (ADR 0027) are addressable, `&mut` on a
  `final` local is rejected (`TGL-E2008`), and borrow/`shared`/`weak` bindings cannot be
  addressed (`TGL-E2034`). `*p` reads the pointee and `*p = value` writes through a
  `ptr<T>`; writing through `ptr<const T>` or dereferencing a non-pointer is rejected
  (`TGL-E2034`), and dereferencing, writing through, or taking the address of a
  dereference of a `ptr<void>`/`ptr<const void>` is rejected (`TGL-E2034`, ADR 0034).
  `&p[i]` produces the element address `p + i` as `ptr<const T>` and
  `&mut p[i]` produces it as `ptr<T>`; operands follow the pointer-indexing rules below,
  `&mut p[i]` through `ptr<const T>` is rejected (`TGL-E2034`), and no load or store is
  performed. `&obj.field` produces `ptr<const T>` and `&mut obj.field` produces `ptr<T>`
  for an instance field of a class object with an explicit receiver (`this.field`,
  `super.field`, `box.field`); the field is neither loaded nor stored, non-field member
  expressions report `TGL-E2034`, `&mut` on a `final` field reports `TGL-E2008`, and a
  bare implicit `this` field name (`&field`) reports `TGL-E2034`. `&Type.field` produces
  `ptr<const T>` and `&mut Type.field` produces `ptr<T>` for a static field (ADR 0030);
  the address is the static field's global slot without a load or store, a receiver
  expression (`&counter.field`, `&this.field`) is evaluated for side effects only,
  `&mut` on a `final` static field reports `TGL-E2008`, and other member expressions
  report `TGL-E2034`.
  `&*p` produces `ptr<const T>` and `&mut *p` produces `ptr<T>` for a raw pointer `p` of
  type `ptr<T>` or `ptr<const T>` (ADR 0028); both evaluate the pointer operand once and
  yield the same address value with no load or store, `&mut *p` through `ptr<const T>`
  reports `TGL-E2034`, and a dereference of a non-pointer reports `TGL-E2034`.
  Returning the direct address of a local variable (`return &value;`, `return &mut value;`,
  including parameters and a value cast of the address such as `return &mut value as usize;`)
  is rejected with `TGL-E2034` even inside `unsafe` (ADR 0032). ADR 0033 extends that
  rejection to a local variable holding the address of a local variable: a returned value
  derived from a local address through local initializers or `=` assignments, copies,
  casts, `+`/`-` pointer or integer arithmetic, or address-of a dereference or index over
  such a pointer (`&mut *p`, `&mut p[0]`) is rejected with `TGL-E2034` as well.
  The taint is intraprocedural and flow-insensitive (reassignment does not clear it) and
  does not propagate through calls or comparisons. ADR 0036 also records plain `=`
  stores of a local-address-derived value into a field (`HirExprKind::Field`: instance,
  static, and `@Extern` static fields) in a per-unit `FieldId` set and into a dereference
  or pointer-index target (`*p = ...`, `p[i] = ...`) in a per-unit flag, so loading and
  returning a stored local address is rejected with `TGL-E2034` too. Field taint is per
  field declaration and the indirect flag is per unit; both never clear.
  Every address-of, dereference, pointer index read or write, indirect
  write, pointer cast, pointer arithmetic operation, compound pointer assignment,
  pointer ordering comparison, extern field access, and `@Extern` call requires an
  `unsafe` block or `@Unsafe` method (`TGL-E2028`).
- **Casts (`as`).** `expression as Type` is an explicit value cast (ADR 0024, ADR 0029).
  Casts bind tighter than multiplicative operators and looser than unary operators, and
  chain left-to-right. Casts between numeric primitive types are allowed in safe code:
  integer-to-integer casts widen with sign or zero extension according to the source
  signedness and narrow by truncation with no overflow trap; integer-to-`float`/`double`
  conversions round per floating-point conversion, `float` to `double` is exact,
  `double` to `float` narrows, and floating-point-to-integer casts truncate toward zero
  and saturate on out-of-range or NaN inputs (NaN converts to 0). Pointer-to-pointer
  casts may change the pointee type and pointer constness; pointer-to-integer and
  integer-to-pointer casts must use `isize` or `usize`. Every pointer cast requires the
  pointer's pointee to be C ABI-compatible (including opaque `ptr<void>` and
  `ptr<const void>`, ADR 0034) and requires `unsafe` (`TGL-E2028`). All
  other casts (`boolean`, `char`, classes, interfaces, `String`, structs, enums, arrays,
  `null`, pointer-to-floating-point, floating-point-to-pointer, or non-C-ABI pointees)
  are rejected (`TGL-E2034`). A cast result is a value, not an lvalue.
- **Pointer arithmetic.** In `unsafe` code, `ptr<T> + integer`, `integer + ptr<T>`,
  `ptr<T> - integer`, and compound `+=`/`-=` produce `ptr<T>` scaled by the static byte
  size of `T`; signed indices are sign-extended, unsigned indices are zero-extended, and
  arithmetic wraps at machine width. Void pointers have no size and are rejected as
  pointer arithmetic operands (`TGL-E2034`, ADR 0034). `ptr<T> - ptr<T>` with identical pointee types
  (constness ignored) produces `isize` element distance (byte difference divided by the
  element size). `T` must be a C ABI-compatible scalar or pointer type with known size;
  invalid operand combinations and non-C-ABI pointees are rejected (`TGL-E2034`), and
  other operators on pointers remain `TGL-E2006`. Pointer arithmetic has no bounds,
  validity, alignment, or lifetime checks.
- **Pointer indexing (`p[i]`).** Postfix `expression[index]` is parsed next to member
  access and calls, so it binds tighter than unary operators, casts, and binary
  operators, chains left-to-right (`p[i][j]`), and takes a full expression as the index
  (ADR 0025). It is defined as `*(p + i)` under the pointer-arithmetic rules above: the
  target must be a raw pointer with a C ABI-compatible pointee (an opaque void pointer
  is rejected, `TGL-E2034`, ADR 0034), the index must be an
  integer primitive scaled by the pointee byte size, and reading `p[i]` yields the
  pointee type. `p[i]` is an lvalue: `p[i] = value` and compound assignments such as
  `p[i] += 1` write through the computed pointer, writing through `ptr<const T>` is
  rejected (`TGL-E2034`), and reading `ptr<const T>` is allowed. Indexing a non-pointer,
  a non-C-ABI pointee, or using a non-integer index is rejected (`TGL-E2034`); indexing
  has no bounds, null, alignment, or validity checks and requires `unsafe`
  (`TGL-E2028`).
- **Extern declarations.** `@Extern("symbol")` is accepted on bodyless, non-abstract,
  static class methods only and requires a valid C identifier symbol argument
  (`TGL-E2034`; duplicate annotations `TGL-E2003`). `@Extern` methods are implicitly
  `@Unsafe` and cannot be combined with `@NoHeap` (`TGL-E2028`). Signatures accept only C
  ABI-compatible types: `void` as return type, `byte`, `short`, `int`, `long`, `u8`,
  `u16`, `u32`, `u64`, `isize`, `usize`, `float`, `double`, pointer types to those
  types (including nested pointers), and opaque `ptr<void>`/`ptr<const void>` pointers
  (ADR 0034); `boolean`, `char`, nullable types, arrays, `String`,
  classes, interfaces, structs, and enums are rejected (`TGL-E2034`). External symbols
  are supplied by precompiled native object files passed with
  `tegalc build --object <PATH>`.
- **Extern data globals.** `@Extern("symbol")` is also accepted on `static` class fields
  (ADR 0031): the field must be static, declared in a class, have no initializer, and
  use a C ABI-compatible type from the signature list above (`TGL-E2034`; duplicate
  annotations `TGL-E2003`; missing or invalid symbols `TGL-E2034`). The Tegal object
  imports the symbol as undefined C data and never defines storage for it; reads,
  writes, compound assignments, and address-of through `Type.field`, an instance
  receiver, `super`, or an implicit identifier access the imported symbol at its
  declared type and require `unsafe` (`TGL-E2028`). `final` extern fields reject writes
  and `&mut` (`TGL-E2008`) and allow reads and `&` as `ptr<const T>`. `@Extern` field
  annotations on non-class types, non-static fields, or fields with initializers are
  rejected; `@NoHeap` methods remain unable to contain `unsafe` blocks (`TGL-E2027`).
  No size, layout, alignment, or type verification against the linked C object is
  performed.
- **Limitations.** Boolean/reference casts (floating-point casts added by ADR 0029), function-pointer types,
  variadic C declarations, extern data beyond C ABI-compatible scalar/pointer static
  fields (ADR 0031), inline assembly, C layout/struct ABI
  rules, array types, pointer arithmetic over
  non-C-ABI pointees, and pointer lifetime/validity tracking beyond the
  returned-local-address rejections of ADR 0032/ADR 0033/ADR 0036 remain unimplemented. Opaque
  `ptr<void>`/`ptr<const void>` pointers (ADR 0034) carry no size, alignment, or
  provenance and must be cast to a typed pointer before any access. Raw
  pointers are not lifetime- or validity-checked; they may be null or dangle, pointer
  arithmetic may form out-of-bounds or dangling pointers, and `unsafe` code is
  responsible for upholding pointer and C ABI invariants. Escape analysis treats
  address-of a reference-typed local, address-of an instance field, and reference-typed
  indirect loads/stores as a conservative escape for all references in the function, so
  explicit `heap` objects in such functions are never freed and leak in this subset
  (ADR 0022, ADR 0027); address-of a primitive local does not trigger this. This is an
  initial subset, not a full memory-safety claim.

## 14. Concurrency

Planned constructs include threads, async/await, structured concurrency, channels, atomics,
locks, and SIMD. Safe concurrency must prevent data races. Async state allocation must be
explicitly understood; async must not silently violate no-heap guarantees.

## 15. Proposed ecosystem primitives (coverage-first, not implemented)

This section records coverage-first ecosystem primitives proposed for Phase 7 of
`docs/ROADMAP.md`. They are **proposed / planned**, not implemented, not audited, and not
approved for the current grammar (ADR 0002). Syntax, attributes, and library APIs described
here are illustrative only and must not be treated as implemented or stable. Related open
decisions are tracked in `docs/DECISIONS.md`.

### 15.1 Memory management and layout foundations (proposed)

- Compile-time ownership, move semantics, shared/exclusive borrowing, and region/lifetime
  inference as defined in §10, extended with explicit region/lifetime tools only where
  inference is insufficient.
- Explicit layout control: `packed` and C-compatible struct layout, explicit alignment,
  `ptr + len` slices, and non-allocating views/spans whose bounds are checked or governed
  by a documented `unsafe` contract.
- Pluggable allocators: arena/bump allocators for frame/packet workloads, pool allocators,
  and a global allocator. Allocator use must stay explicit and visible to `@NoHeap`
  verification; safe code must not silently acquire heap allocation.
- Explicit `unsafe` and C ABI FFI boundary for OS and hardware interop (§13), with safe
  wrappers documenting invariants and no hidden reference counting.
- No garbage collector and no implicit `Rc`/`Arc`/`Weak` reference counting; shared
  ownership remains explicit and subject to the hot-path rules in `AGENTS.md` and
  `docs/DECISIONS.md`.

### 15.2 Packet and networking primitives (proposed)

- Explicit endianness and bit-level views: big- and little-endian read/write, safe
  bitfields and bit masking.
- Zero-copy buffers: ring buffers, scatter-gather/vectored I/O, and async-safe slices.
- Non-blocking sockets and evented I/O abstractions over `epoll`, `kqueue`, `IOCP`, and
  `io_uring`, plus optional raw socket, `pcap`, and TUN-TAP boundaries for L2/L3 packets.
- Time and backpressure primitives: monotonic clock, deadlines/timeouts, bounded channels,
  and cancellation.
- State-machine ergonomics: enums + pattern matching or coroutines/generators for
  incremental protocol parsers. Enums, pattern matching, and coroutines/generators are not
  in the current grammar (ADR 0002; see `docs/ROADMAP.md`).
- Protocol priority: HTTP/1.1 first in Tegal. TLS 1.2/1.3 (and HTTP/3/QUIC initially) may
  use FFI/native bindings instead of mandating hand-rolled cryptography. Deprecated TLS
  1.0/1.1 belongs only in isolated legacy notes and is not a target for new APIs.

### 15.3 Advanced math (proposed)

- **Numeric and scientific track (proposed):** fixed-width integers and floats, complex
  numbers, arbitrary precision (`BigInt`, `BigDecimal`, rational numbers), operator
  overloading, multidimensional slicing/indexing, broadcasting rules, mutable-view vs copy
  semantics, and SIMD/BLAS/GPU FFI hooks.
- **Formal verification / proof track (long-term, proposed):** dependent or refinement types
  (for example length-indexed vectors or predicate-constrained integers), a small
  deterministic proof-checker kernel, and a tactic/elaborator/metaprogramming DSL. This is
  a later post-core track because it significantly changes the type checker and is not
  planned for the initial compiler milestones.

### 15.4 Window building and graphic drawing foundations (proposed)

- Event loop and callback/message bus for keyboard, mouse, and touch input, resize, DPI
  scaling, and redraw cycles.
- Surface/swapchain handle contract connecting OS windows to CPU framebuffers or GPU
  contexts.
- Core graphics math: 2D–4D vectors, matrices, quaternions, transforms, viewport, and
  clipping.
- Layered drawing primitives: (a) a minimal software rasterizer (lines, polygons, blending,
  bitmap text) for fallback and testing; (b) thin FFI-backed command-buffer/shader
  abstractions (for example Vulkan, Metal, WebGPU, SDL, or GLFW).

### 15.5 General ecosystem basics (proposed)

- Text and encoding: UTF-8 validation, string slices, formatting, and basic regex/lexer
  helpers.
- Filesystem and process: file I/O, cross-OS paths, environment variables, process spawn,
  and pipes.
- Concurrency and synchronization: threads/tasks, structured concurrency, atomics, mutexes,
  and channels (safe concurrency must still prevent data races).
- Minimal reflection/derive/macros: serialization such as JSON/binary, debug printing, and
  a built-in test harness.
- Composable error/result handling: `Result`/error values rather than hidden null or panic.

## 16. Compatibility and stabilization

This document is not a finalized grammar. Before language 1.0, publish:
- Complete grammar.
- Type and conversion rules.
- Object layout and ABI.
- Ownership and borrow-checking rules.
- Allocation guarantees.
- Error and panic semantics.
- Concurrency memory model.
- FFI rules.
- Versioning and compatibility policy.
- Stability criteria for any ecosystem primitive (layout/allocator, networking, graphics, or
  math track) only after it is implemented and audited.
