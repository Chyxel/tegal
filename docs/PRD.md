# Detailed Product Requirements — Tegal and Gresik

## 1. Product overview

Tegal is a new programming language, not a Rust wrapper and not a Java VM language. Rust is
the implementation language for the initial compiler. Tegal source is compiled ahead of time
to native machine code.

Gresik is the build and package management ecosystem. It takes inspiration from the usability
of established build tools but has its own name, configuration format, dependency model, and
implementation.

## 2. Personas and primary workflows

### Java-oriented application developer
Wants familiar packages, classes, constructors, interfaces, and project layout, but native
binaries and deterministic resource management.

### Systems developer
Wants explicit allocation control, no-heap guarantees, native interop, predictable object
layout, and compile-time safety.

### AI/HPC developer
Wants native performance, predictable memory behavior, SIMD and concurrency foundations,
and efficient numerical workloads.

### AI coding agent
Needs stable syntax, machine-readable diagnostics, symbol/type metadata, dependency graphs,
and explicit repository instructions.

## 3. Functional requirements

### FR-LANG-001 Source files
All Tegal source files use `.tgl`. Package path mapping is deterministic and documented.

### FR-LANG-002 OOP
Support classes, constructors, fields, methods, access control, single inheritance, interfaces,
abstract classes, overriding, and composition.

### FR-LANG-003 Structured programming
Support blocks, conditionals, loops, functions, pattern/enum constructs as they are specified,
and predictable control flow.

### FR-LANG-004 Type system
Static strong typing, inference for local declarations, generics, explicit nullability, and
well-defined numeric conversions.

### FR-MEM-001 Storage modes
Support stack, heap, inline, and static storage with documented lifetime semantics.

### FR-MEM-002 Ownership
Support inferred ownership where unambiguous and explicit move/borrow syntax for control.

### FR-MEM-003 Borrowing
Allow multiple immutable borrows or one exclusive mutable borrow, with lifetime validity checked
statically.

### FR-MEM-004 Shared ownership
Provide explicit ARC and weak references. Strong-reference cycles are not automatically collected.

### FR-MEM-005 No-heap contracts
Provide a function-level no-heap contract. The compiler must inspect transitive calls and reject
or diagnose paths that can allocate dynamically.

### FR-COMP-001 Native compilation
Generate native code without a VM. Initial targets: Linux x86-64, followed by Linux ARM64.

### FR-COMP-002 Backends
Cranelift is the initial development backend. LLVM is the optimized release backend, introduced
after the IR and ABI are stable.

### FR-COMP-003 Incremental compilation
Track definitions and dependencies. Reuse cached semantic and object-code results when valid.

### FR-COMP-004 Parallel compilation
Compile independent definitions/modules concurrently while preserving deterministic output.

### FR-COMP-005 Diagnostics
Provide stable diagnostic identifiers, source spans, explanations, and machine-readable JSON.

### FR-BUILD-001 Gresik project model
Gresik understands source sets, modules, resources, dependencies, tasks, targets, and profiles.

### FR-BUILD-002 Configuration formats
Use `gresik.properties` for simple engine properties, `gresik.yaml` for structured build and
dependency configuration, and `settings.yaml` for project/module settings. Do not use `.grsk`.

### FR-BUILD-003 Lockfile
`gresik.lock` pins dependency resolution, content integrity, and relevant source/registry metadata.

### FR-AI-001 Context export
Export selected project context: definitions, types, dependencies, diagnostics, and relevant code.
Do not include secrets or entire environment variables by default.

## 4. Configuration precedence

The initial proposed precedence, highest first:

1. Explicit CLI arguments.
2. Explicit task/profile values in `gresik.yaml`.
3. `settings.yaml` project/module values.
4. `gresik.properties` engine defaults.
5. Built-in defaults.

The final schema must define which file owns each key. Duplicate keys should be rejected or
reported rather than silently merged when semantics are ambiguous.

## 5. Quality attributes

- Safety: all safe programs satisfy the language's memory and concurrency safety rules.
- Performance: native output and low overhead; benchmark rather than promise parity.
- Incrementality: dependency-aware reuse at definition granularity.
- Usability: Java-familiar surface and helpful diagnostics.
- Portability: target-specific backends and ABI layers.
- Reproducibility: lockfile and deterministic build inputs.
- Extensibility: backend abstraction and versioned IR/cache formats.

## 6. MVP and release gates

### MVP-0: frontend
Lexer, parser, AST, diagnostics, and syntax tests.

### MVP-1: native hello world
Functions, primitive types, entry point, Cranelift output, linker integration.

### MVP-2: multi-file OOP
Packages, imports, classes, methods, constructors, basic static dispatch.

### MVP-3: safe memory core
Ownership, move, borrow, lifetime checking, deterministic destruction, and negative tests.

### MVP-4: Gresik local builds
Project config, source discovery, build tasks, lockfile format, local path dependencies.

### MVP-5: incremental builds
Definition cache, dependency invalidation, parallel compilation, persistence.

### MVP-6: ecosystem
Generics, interfaces, ARC/weak references, LSP, standard library, package registry.

### MVP-7: self-hosting
Tegal compiler components are implemented in Tegal and can build a reproducible compiler using
a previously bootstrapped compiler.

## 7. Risks

- Implicit ownership can make diagnostics difficult; keep explicit escape hatches.
- Java-like inheritance complicates object layout and dynamic dispatch; keep single inheritance.
- ARC can leak cycles; require weak references and clear documentation.
- Stack placement requires escape/lifetime analysis; never guess when safety cannot be proven.
- Fast incremental compilation is constrained by semantic dependencies; correctness wins over cache hits.
- Cranelift and LLVM differ in capabilities; define a backend-neutral IR and feature matrix.
- Self-hosting increases maintenance burden; do it only after the Rust compiler is stable.
