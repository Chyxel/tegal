# Tegal Language Specification — Draft 0.1

This document is a design baseline. Syntax and semantics marked **proposed** require
implementation tests and may be refined before language stabilization.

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

## 3. Primitive types

Proposed types:

- `boolean`
- `byte`, `short`, `int`, `long`
- `u8`, `u16`, `u32`, `u64`
- `isize`, `usize`
- `float`, `double`
- `char`
- `String` (standard-library owned string type)

Exact overflow, cast, ABI, and Unicode rules must be specified before stabilization.

## 4. Bindings

```java
int count = 10;
var inferred = 42;
final int limit = 100;
```

`final` makes a binding immutable. Mutability rules must be consistent across fields,
locals, and references.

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
inheritance is not supported in the initial design.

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
the same representation as non-null references.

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

The exact grammar for `static` object initialization is not finalized.

No-heap contract (proposed):

```java
@NoHeap
public static int calculate(int a, int b) {
    return a + b;
}
```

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

## 12. Destruction

Owned resources are destroyed deterministically when ownership ends. Destruction must occur
exactly once. Destructors must have well-defined ordering, panic behavior, and interaction with
partially initialized objects.

A proposed user-facing destructor method is `drop()`, but the exact trait/protocol and restrictions
are not finalized.

## 13. Unsafe and FFI

```java
unsafe {
    // Raw pointer operations or operations requiring caller-proven invariants.
}
```

Unsafe code must be isolated and documented. Safe APIs wrapping unsafe code must uphold their
safety contracts. C ABI support is a planned interoperability target.

## 14. Concurrency

Planned constructs include threads, async/await, structured concurrency, channels, atomics,
locks, and SIMD. Safe concurrency must prevent data races. Async state allocation must be
explicitly understood; async must not silently violate no-heap guarantees.

## 15. Compatibility and stabilization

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
