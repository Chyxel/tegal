<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="../resources/assets/icons/svg/tegal-logo-latar-gelap.svg">
    <source media="(prefers-color-scheme: light)" srcset="../resources/assets/icons/svg/tegal-logo-latar-terang.svg">
    <img src="../resources/assets/icons/svg/tegal-logo-latar-terang.svg" alt="Tegal" height="56">
  </picture>
</p>

# Getting Started with Tegal

**Status:** proposed user guide for the planned language. Examples may not compile until
the corresponding roadmap features are implemented. For current implementation status and
commands, see `README.md` and ADR 0001–0006, ADR 0008, ADR 0009, ADR 0010, ADR 0011,
ADR 0012, and ADR 0013. The
compiler today implements an initial subset through `tegalc` (`check`, `hir`, `mir`,
`build`, and `fmt`), including the initial Phase 4 OOP object model (classes, fields,
constructors, single inheritance, interfaces, abstract classes, static members, and
static/dynamic dispatch; ADR 0011), an initial static memory-safety analysis subset
(definite assignment, explicit `move`, lexical `borrow`/`borrow mut`, and `@NoHeap`
verification; ADR 0012), and escape analysis that places frame-confined `new` objects in
stack slots (ADR 0013); lifetime/region inference, destruction, generics, arrays,
runtime structs, and the proposed ecosystem primitives below are not implemented yet, and
Gresik is not available.

## 1. Hello World

Create `src/main/tegal/com/example/Main.tgl`:

```java
package com.example;

public class Main {
    public static void main(String[] args) {
        System.out.println("Hello, Tegal!");
    }
}
```

Build and run with the planned Gresik commands (Gresik is not implemented yet):

```bash
gresik build
gresik run
```

Until Gresik exists, the implemented compiler CLI can check and build one or more source
files passed together as one program (each file is a module; see ADR 0006):

```bash
cargo run -p tegalc -- check src/main/tegal/com/example/Main.tgl
cargo run -p tegalc -- build src/main/tegal/com/example/Main.tgl -o build/Main
cargo run -p tegalc -- build -g src/main/tegal/com/example/Main.tgl -o build/Main
```

`build -g` (or `--debug`) writes DWARF 4 source-line and function debug sections into the
emitted object file; see ADR 0010 for the supported subset and current limitations.

See `README.md` for the full set of implemented `tegalc` commands and the linker
driver requirement (`clang`, `cc`, `gcc`, or `CC`).

## 2. Variables

```java
int age = 21;
var message = "Hello";
final int maximum = 100;
```

## 3. Functions

```java
public static int multiply(int a, int b) {
    return a * b;
}
```

## 4. Classes

```java
public class User {
    private String name;

    public User(String name) {
        this.name = name;
    }

    public String name() {
        return name;
    }
}
```

`struct` and `enum` declarations are parsed and type-checked (ADR 0009). Struct layout and
runtime construction do not exist yet, while enum constants lower to integer ordinals, so
enum comparisons build and run today:

```java
enum Color {
    RED,
    GREEN
}

class Main {
    public static void main(String[] args) {
        System.out.println(Color.RED == Color.GREEN);
    }
}
```

## 5. Interfaces and inheritance

```java
interface Printable {
    void print();
}

class Document implements Printable {
    public void print() {
        System.out.println("Document");
    }
}
```

## 6. Memory controls

```java
stack User local = new User("Local");
heap User dynamic = new User("Dynamic");
inline User embedded = new User("Embedded");
```

Use explicit ownership operations only when needed:

```java
borrow User view = local;
```

The `borrow` and `borrow mut` declaration forms above are accepted by the initial Phase 5
subset for local class/interface bindings (ADR 0012), with last-use borrow regions
(ADR 0018). The `stack`, `heap`, and `inline` storage modifiers are accepted on local
`new` declarations (ADR 0015); an escaping or repeated `stack`/`inline` allocation is
rejected. Full lifetime/region inference remains unimplemented. Objects created with
`new` are placed in a frame stack slot when escape analysis proves the reference cannot
outlive the allocating frame, and call `tegal_alloc` otherwise (ADR 0013); non-escaping
explicit `heap` locals are released through `tegal_free` at their lexical scope exit
(ADR 0016, ADR 0017). A class may declare a compiler-invoked `void drop()` destructor:
non-escaping objects run the derived-first destructor chain at scope exit before any
release (ADR 0020). Every destructor in the chain must keep its receiver (`this`) from
escaping, or the allocation is pinned to the heap and never dropped or freed (ADR 0035).

```java
class Guard {
    @Unsafe
    static int raw(int x) {
        return x;
    }

    static int call(int x) {
        unsafe {
            return Guard.raw(x);
        }
    }
}
```

`@Unsafe` methods and `unsafe { ... }` blocks are accepted as the initial Phase 5
boundary gate (ADR 0012). Callers of an `@Unsafe` method must be inside an `unsafe`
block or another `@Unsafe` method; overrides and interface implementations must
preserve `@Unsafe`. ADR 0022 adds raw pointers and C ABI FFI declarations inside that
gate:

```java
class Native {
    @Extern("tegal_add")
    static int add(int left, int right);
}

class Main {
    static void main(String[] args) {
        int value = 40;
        unsafe {
            ptr<int> p = &mut value;
            *p = *p + 2;
            System.out.println(Native.add(value, 0));
        }
    }
}
```

`ptr<T>`/`ptr<const T>` support `&`/`&mut` on locals and `*` read/write dereference;
`@Extern("symbol")` declares a bodyless static class method with C ABI-compatible
scalar/pointer types, linked from a precompiled native object passed with
`tegalc build Main.tgl --object helper.obj` (`.o` on Unix-like hosts). Raw-pointer
operations and `@Extern` calls outside `unsafe`/`@Unsafe` are rejected (`TGL-E2028`),
writes through `ptr<const T>` are rejected, and invalid pointer types or `@Extern`
signatures/symbols report `TGL-E2034`/`TGL-E2005`. ADR 0024 adds explicit `as` casts
(integer narrowing/widening in safe code; C ABI-compatible pointer casts between
C ABI-compatible pointees or to `isize`/`usize` in `unsafe`), scaled pointer arithmetic and compound
pointer assignment, `ptr<T> - ptr<T>` element distance, and unsigned pointer ordering
comparisons (`TGL-E2028`, `TGL-E2034`). ADR 0025 adds postfix `p[i]` raw-pointer
indexing as `*(p + i)`, usable for reads, assignments, and compound assignments such as
`p[i] += 1` (`TGL-E2028`, `TGL-E2034`). ADR 0026 adds address-of a pointer index:
`&p[i]` produces `ptr<const T>` and `&mut p[i]` produces `ptr<T>` as the computed element
address `p + i` without loading or storing (`TGL-E2028`, `TGL-E2034`). ADR 0027 adds
address-of an instance field: `&obj.field` produces `ptr<const T>` and `&mut obj.field`
produces `ptr<T>` from the field layout offset without a field load or store
(`TGL-E2028`; bare implicit `this` names report `TGL-E2034`, and `&mut`
on a `final` field reports `TGL-E2008`). ADR 0028 adds address-of a dereference: `&*p`
produces `ptr<const T>` and `&mut *p` produces `ptr<T>` from the pointer value itself
without a load or store (`TGL-E2028`; `&mut` through `ptr<const T>` and non-pointer
dereference operands report `TGL-E2034`). ADR 0029 adds explicit floating-point casts:
integer-to-`float`/`double`, `float` to `double`, `double` to `float`, and
floating-point-to-integer casts that truncate toward zero and saturate
(`TGL-E2034` for boolean/reference, pointer-to-float, and float-to-pointer casts).
ADR 0030 adds address-of a static field: `&Type.field` produces `ptr<const T>` and
`&mut Type.field` produces `ptr<T>` from the static field's global slot address without
a load or store (`TGL-E2028`; `&mut` on a `final` static field reports `TGL-E2008`, and
non-field member operands report `TGL-E2034`). ADR 0031 adds extern data globals:
`@Extern("symbol")` on a `static` class field with a C ABI-compatible scalar/pointer
type and no initializer imports the C data symbol instead of defining Tegal storage;
reads, writes, and address-of require `unsafe` (`TGL-E2028`; `final` writes and `&mut`
report `TGL-E2008`; invalid declarations report `TGL-E2034`). ADR 0032 rejects returning
the direct address of a local variable (`&local`/`&mut local`, including parameters and a
value cast of the address) with `TGL-E2034` even inside `unsafe`; ADR 0033 extends that
rejection to a local address held in local variables, copies, casts, pointer arithmetic,
and address-of a dereference or index over such a pointer, using a flow-insensitive
per-function taint that never clears on reassignment and does not cross calls. ADR 0036
extends that taint through field, static/extern-global, dereference, and pointer-index
stores, so loading and returning a stored local address is rejected with `TGL-E2034`
(flow-insensitive per unit). ADR 0034 adds opaque C `void *` raw pointers: `ptr<void>` and `ptr<const void>`
are copyable, comparable, castable, and C ABI-compatible, while dereference, indexing,
address-of a dereference or index, and pointer arithmetic on them are rejected with
`TGL-E2034` until cast to a typed pointer.
Raw pointers are
unchecked and not
lifetime-tracked; taking the address of a reference-typed local or of an instance field
conservatively disables
automatic release/drop for reference allocations in that function, so explicit `heap`
objects there are never freed and leak in this subset. Boolean/reference casts,
function pointers, variadics, extern data beyond C ABI-compatible scalar/pointer static
fields, inline assembly, C layout rules, arrays,
and pointer lifetime tracking beyond the returned-local-address rejections of
ADR 0032/ADR 0033/ADR 0036 remain unimplemented.

## 7. Important note

The snippets describe the intended design. Check `README.md`, ADRs 0001–0006 and
0008–0036, and current
release status before using any feature in a real program. The current `tegalc` subset
accepts packages/imports, type declarations for checking (`class`, `interface`, `struct`,
`enum`), static and instance methods, primitive types
and locals, control flow, and the `print`/`println` builtins; code generation covers the
initial static subset, enum values (ADR 0005, ADR 0006, ADR 0009), the initial OOP
object model (ADR 0011), and the initial raw-pointer/C ABI FFI slice with casts,
pointer arithmetic, pointer indexing, address-of a pointer index, address-of an instance
field, address-of a dereference, address-of a static field, extern data globals,
direct, through-local, and store-propagated returned-local-address rejection, opaque
`ptr<void>` raw pointers, explicit floating-point casts, and the destructor receiver
escape check (ADR 0022, ADR 0024,
ADR 0025, ADR 0026, ADR 0027, ADR 0028, ADR 0029, ADR 0030, ADR 0031, ADR 0032, ADR 0033,
ADR 0034, ADR 0035, ADR 0036). Structs,
arrays, generics, overloading, and exceptions are still
type-checking-only or unsupported.

## 8. Proposed ecosystem tracks (not implemented)

Coverage-first ecosystem primitives are **proposed / planned** Phase 7 scope
(`docs/LANGUAGE_SPEC.md` §15, `docs/ROADMAP.md`). They are not implemented, mature, or
audited, and no standard-library packages exist for them yet:

- Memory management and layout foundations: explicit layout (`packed`/C-compatible,
  alignment, `ptr + len` slices, non-allocating views/spans), pluggable allocators
  (arena/bump, pool, global) with `@NoHeap` visibility, and OS/hardware `unsafe`/C ABI
  FFI beyond the initial ADR 0022 subset.
- Packet and networking: endianness/bit views, zero-copy buffers, evented I/O
  (`epoll`/`kqueue`/`IOCP`/`io_uring`), raw socket/`pcap`/TUN-TAP boundaries, monotonic
  time/backpressure, state-machine ergonomics, HTTP/1.1 first with TLS 1.2/1.3 and
  HTTP/3/QUIC allowed via FFI/native bindings (no mandated hand-rolled crypto; deprecated
  TLS 1.0/1.1 legacy notes only).
- Advanced math: numeric/scientific track (complex numbers, arbitrary precision, operator
  overloading, multidimensional slicing/broadcasting, view-versus-copy semantics,
  SIMD/BLAS/GPU FFI hooks) and a long-term formal verification/proof track (dependent or
  refinement types, proof-checker kernel, tactic/elaborator DSL).
- Window building and graphic drawing: event loop/message bus, surface/swapchain contract,
  core graphics math, software rasterizer, and thin FFI-backed command-buffer/shader
  abstractions.
- General ecosystem basics: UTF-8/text/format/regex helpers, filesystem/process,
  concurrency/synchronization, minimal reflection/derive/macros, and composable
  `Result`/error handling.

See `docs/DECISIONS.md` for the open decisions associated with each track.
