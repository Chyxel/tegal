# Tegal and Gresik Roadmap

**Status:** Proposed sequence; milestones are gates, not calendar promises. Phase 0 is
complete and Phase 1 is implemented for the initial grammar subset.

## Phase 0 — Design and repository foundation

- [x] Approve language identity and file extensions.
- [x] Freeze initial grammar subset (ADR 0002; the full language grammar remains open).
- [x] Define source spans, diagnostics, and stable IDs.
- [x] Create Rust workspace and CI.
- [x] Add architecture decision records.
- [x] Establish benchmark harness (ADR 0003, results in `docs/BENCHMARKS.md`).

**Exit gate:** repository builds, tests, formats, and publishes a documented compiler skeleton.

## Phase 1 — Frontend

Implemented for the initial grammar subset in ADR 0002:

- [x] Lexer for `.tgl` (initial lexical subset).
- [x] Parser for packages, imports, declarations, expressions, and statements (initial
  subset).
- [x] AST with source spans.
- [x] Error recovery.
- [x] Pretty-printer/formatter baseline (`tegalc fmt`, ADR 0003; comments are not preserved
  and line wrapping is not implemented).
- [x] Golden parser tests (`crates/tegal-parser/tests/golden/`, ADR 0003).

**Exit gate:** valid source parses; invalid source produces stable diagnostics.

## Phase 2 — Typed language core

- [ ] Primitive types and literals.
- [ ] Local variables and type inference.
- [ ] Functions and calls.
- [ ] Control flow.
- [ ] Name and module resolution.
- [ ] Type checker.
- [ ] Basic enums/struct-like value types.
- [ ] Typed HIR.

**Exit gate:** compile-time type errors are detected without code generation.

## Phase 3 — First native executable

- [ ] Define Tegal ABI and entry point.
- [ ] Define backend-neutral MIR subset.
- [ ] Cranelift backend.
- [ ] Object file emission.
- [ ] Native linker integration.
- [ ] Debug symbols and source mapping.
- [ ] Hello World and arithmetic integration tests.

**Exit gate:** a multi-file Tegal program builds and runs as a native executable with no VM or GC.

## Phase 4 — OOP

- [ ] Classes and object layout.
- [ ] Fields and constructors.
- [ ] Methods and access control.
- [ ] Static members.
- [ ] Single inheritance.
- [ ] Interfaces and abstract classes.
- [ ] Static and dynamic dispatch.
- [ ] Object layout and ABI tests.

**Exit gate:** documented OOP subset works across modules and native linking.

## Phase 5 — Memory safety

- [ ] Initialization and definite-assignment analysis.
- [ ] Ownership model and move semantics.
- [ ] Shared and exclusive borrow checking.
- [ ] Lifetime/region inference.
- [ ] Escape analysis and stack placement.
- [ ] Heap allocation and deterministic destruction.
- [ ] Inline and static storage.
- [ ] Explicit ARC and weak references.
- [ ] Unsafe boundary and FFI rules.
- [ ] No-heap transitive call-graph verification.
- [ ] Positive and negative safety test suites.

**Exit gate:** safety claims are backed by a written formal-ish rule set and extensive rejection tests.

## Phase 6 — Gresik

- [ ] `gresik.properties` parser.
- [ ] `gresik.yaml` schema.
- [ ] `settings.yaml` schema.
- [ ] Project discovery and source sets.
- [ ] Task graph.
- [ ] Development/release profiles.
- [ ] Local path dependencies.
- [ ] Dependency scopes.
- [ ] `gresik.lock` format.
- [ ] Build, run, check, test, clean, add, remove, update.
- [ ] Reproducibility tests.

**Exit gate:** Gresik can build, test, and lock a multi-module Tegal project.

## Phase 7 — Incremental and parallel compiler

- [ ] Definition identity model.
- [ ] Stable content hashing.
- [ ] Query/dependency graph.
- [ ] Signature vs body dependency tracking.
- [ ] Persistent cache.
- [ ] Cache schema versioning.
- [ ] Parallel scheduling.
- [ ] Incremental object reuse.
- [ ] Correct invalidation tests.
- [ ] Cold/warm/single-definition benchmarks.

**Exit gate:** changing a function body reuses unrelated results without stale-code correctness bugs.

## Phase 8 — Advanced language and ecosystem

- [ ] Generics and monomorphization.
- [ ] Collections and standard library.
- [ ] Error/result model.
- [ ] Async and structured concurrency.
- [ ] Atomics and synchronization.
- [ ] SIMD.
- [ ] C ABI and native interoperability.
- [ ] LLVM backend.
- [ ] LSP and formatter.
- [ ] Package registry.
- [ ] AI context and diagnostics API.

**Exit gate:** a usable developer preview supports real projects and has documented limitations.

## Phase 9 — Tegal self-hosting

- [ ] Stabilize compiler data structures and language subset.
- [ ] Implement core compiler modules in Tegal.
- [ ] Keep Rust compiler as trusted bootstrap compiler.
- [ ] Compile Tegal compiler source with Rust-hosted `tegalc`.
- [ ] Run compiler test suite on generated compiler.
- [ ] Use generated compiler to compile itself.
- [ ] Compare outputs and verify reproducibility.
- [ ] Document bootstrap trust model.
- [ ] Optionally reduce Rust implementation to platform/runtime shims.

**Exit gate:** a documented, reproducible stage-2 compiler is built by a stage-1 Tegal compiler, with tests passing. Self-hosting is not complete merely because some compiler tools are written in Tegal.

## Performance workstream (continuous)

Measure:
- Cold compile.
- Warm compile.
- Single function-body edit.
- Signature edit.
- Cross-module edit.
- Parallel scaling.
- Runtime compute.
- Allocation and collection workloads.
- Binary size and startup time.

Never optimize cache hit rate at the expense of semantic correctness.
