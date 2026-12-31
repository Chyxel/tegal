# Product Requirements Document — Tegal and Gresik

**Status:** Draft baseline v0.1  
**Product:** Tegal programming language and Gresik build/package ecosystem

## 1. Vision

Create a general-purpose, AI-friendly native programming language that combines Java-like
developer ergonomics and object-oriented programming with compile-time memory safety,
deterministic resource management, fast incremental compilation, and low-level performance.

Tegal should feel familiar to Java developers while giving systems developers explicit control
over memory placement and native execution.

## 2. Product principles

1. **Native first:** compile ahead of time to native machine code.
2. **No VM:** generated programs do not require a language virtual machine.
3. **No GC:** memory is reclaimed deterministically through ownership and explicit shared ownership.
4. **Safe by default:** safe Tegal code prevents use-after-free, double-free, invalid lifetime use,
   uninitialized reads, and data races.
5. **Java-inspired:** packages, imports, classes, constructors, interfaces, access modifiers,
   generics, and familiar project layout.
6. **Systems extensions:** explicit move/borrow, allocation placement, `unsafe`, no-heap contracts,
   and native interoperability.
7. **Incremental-first:** cache and rebuild at definition granularity where semantic dependencies allow.
8. **AI-friendly:** stable structured diagnostics, machine-readable symbol/type/dependency data,
   deterministic formatting, and scoped context export.
9. **Honest performance:** performance parity with Rust/C/C++ is a benchmark goal, not a guarantee.
10. **Bootstrap deliberately:** start with a Rust compiler, then migrate compiler components to Tegal.

## 3. Users

- Java developers who want native binaries and deterministic memory.
- Systems programmers who need low-level control without default manual memory management.
- Backend, CLI, desktop, networking, and infrastructure developers.
- AI/HPC developers who need predictable allocation and native performance.
- AI coding agents that need structured diagnostics and discoverable project metadata.

## 4. Scope

### In scope

- Statically typed language with type inference.
- Classes, single class inheritance, interfaces, composition, generics.
- Stack, heap, inline, and static storage.
- Implicit ownership/borrowing where inference is unambiguous.
- Explicit `move`, `borrow`, `borrow mut`, `shared`, and `weak` constructs.
- Deterministic destruction.
- Native AOT compilation.
- Cranelift development backend and LLVM optimized backend.
- Incremental compilation and parallel work scheduling.
- Gresik build system and package manager.
- LSP and structured compiler diagnostics.
- Eventual self-hosting compiler.

### Not in initial scope

- JVM compatibility or Java bytecode execution.
- A managed garbage collector.
- Multiple class inheritance.
- Mandatory lifetime annotations in ordinary code.
- Reflection requiring a VM.
- A promise that every program is allocation-free or as fast as Rust.
- Full async/HPC ecosystem in the first compiler milestone.

## 5. Product requirements

### Language

- Tegal source files use `.tgl`.
- Packages and imports are explicit.
- Static typing is mandatory; local type inference is supported.
- Nullability is explicit using nullable/optional types.
- Class inheritance is single inheritance; multiple interfaces are supported.
- Composition is a first-class design option.
- Generics should compile primarily through monomorphization.
- `unsafe` operations are explicitly marked.

### Memory

- No GC.
- Stack, heap, inline, and static allocation/storage are supported.
- Compiler enforces ownership and borrowing in safe code.
- Heap allocation is explicit or inferable only where the allocation contract allows it.
- `@NoHeap` (or an equivalent finalized syntax) must be verified across the reachable call graph.
- Shared ownership is explicit and uses ARC; weak references are supported.
- Cycles must be handled through weak references or explicit cycle-breaking. ARC alone does not
  collect strong-reference cycles.
- Destructors run deterministically and exactly once for owned resources.

### Compiler

- Compiler implementation begins in Rust.
- Frontend is independent of code-generation backends.
- Development builds use Cranelift.
- Optimized release builds use LLVM.
- Compilation units are definitions, with dependency-aware invalidation.
- Persistent cache keys include compiler version, target, options, semantic inputs, and relevant
  dependency hashes.
- Parallel compilation must preserve deterministic results.
- Native object files are linked into executables or libraries.

### Gresik

- Gresik is a distinct build system and package manager, not Gradle.
- Configuration uses `gresik.properties`, `gresik.yaml`, and `settings.yaml`.
- There is no `.grsk` extension.
- `gresik.lock` records resolved dependency versions and integrity information.
- Build scripts/configuration must be deterministic and safe; arbitrary scripting is not required
  for the first release.
- Gresik supports development/release profiles, tests, dependency scopes, caching, and native targets.

### AI developer experience

- Diagnostics have stable codes and source ranges.
- JSON diagnostic output is supported.
- Compiler can inspect symbols, types, definitions, and dependency edges.
- AI context export is scoped and excludes secrets by default.
- Suggested fixes must be validated edits or clearly marked suggestions, not silently applied.

## 6. Non-functional requirements

- Memory safety must be enforced by compiler semantics, not merely convention.
- Compiler must provide useful error recovery and diagnostics.
- Build outputs should be reproducible given locked dependencies and the same toolchain/target.
- Cache corruption must be detectable and recoverable.
- Compiler should support Linux x86-64 first, then Linux ARM64; other platforms follow.
- Performance targets must be tracked using public reproducible benchmarks.
- No hidden allocation may occur inside a function verified as no-heap.

## 7. MVP acceptance criteria

The first meaningful MVP is complete when it can:

1. Parse `.tgl` files with packages, imports, primitive types, functions, and basic classes.
2. Type-check the supported subset.
3. Compile a `main` function to a native executable through Cranelift.
4. Run a Tegal Hello World program without a VM or GC.
5. Report stable diagnostics with file, line, column, code, and message.
6. Build a small multi-file project.
7. Reuse cached compilation results when an unchanged definition is rebuilt.
8. Run compiler tests and language conformance tests.

Ownership, borrowing, inheritance, LLVM, Gresik package registry, and self-hosting are subsequent
milestones; they must not be represented as MVP capabilities until implemented and tested.

## 8. Success metrics

- Correctness: conformance tests pass on supported platforms.
- Safety: negative tests reject invalid ownership, borrowing, and lifetime programs.
- Incrementality: changing one function body does not rebuild unrelated definitions when signatures
  and dependencies are unchanged.
- Reproducibility: clean builds with identical inputs produce equivalent outputs.
- Developer experience: diagnostics identify the cause and relevant source locations.
- Performance: cold, warm, and single-definition rebuilds are benchmarked against documented baselines.
