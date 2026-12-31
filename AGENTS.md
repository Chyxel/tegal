# AGENTS.md — Instructions for AI Coding Agents

## Mission

Build Tegal and Gresik according to the repository specifications. Tegal is a native,
statically typed, memory-safe language with Java-inspired syntax. Gresik is its independent
build system and package manager.

## Source of truth

Read these files before making architectural changes:

1. `docs/DECISIONS.md`
2. `docs/LANGUAGE_SPEC.md`
3. `docs/MEMORY_MODEL.md`
4. `docs/COMPILER_ARCHITECTURE.md`
5. `docs/ROADMAP.md`

If documents conflict, do not silently choose one. Report the conflict and propose a decision.
The accepted decisions in `docs/DECISIONS.md` take precedence until explicitly amended.

## Non-negotiable identity

- Language name: **Tegal**.
- Source extension: **`.tgl`**.
- Compiler executable: **`tegalc`**.
- Build/package manager: **Gresik**.
- Gresik config: **`gresik.properties`**, **`gresik.yaml`**, and **`settings.yaml`**.
- Lockfile: **`gresik.lock`**.
- Never introduce `.grsk`.
- Never use `gradle.properties`.
- Do not call Gresik Gradle or imply it is Gradle-compatible unless compatibility is explicitly
  designed and documented.
- Compiler implementation starts in Rust.
- Tegal programs compile to native code; no VM and no GC.

## Engineering rules

1. Prefer small, independently testable crates and modules.
2. Keep frontend, semantic analysis, IR, backend, linker, and build system boundaries explicit.
3. Do not add a dependency without explaining why it is needed and checking its license/maintenance.
4. Do not claim memory safety until ownership, borrowing, lifetime, initialization, and unsafe
   boundaries are implemented and tested.
5. Never silently insert heap allocation in a verified no-heap function.
6. Zero runtime reference-counting overhead: forbid `Rc`, `Arc`, `Weak`, atomic refcounts, or
   implicit retain/release loops in Tegal runtime objects, codegen, and hot paths. Prefer
   compile-time ownership/borrowing and scoped arena/region lifetimes; any exception requires
   an explicit ADR and must not touch hot paths.
7. Zero casual `unsafe`: default to `#![forbid(unsafe_code)]` in core compiler, verifier, IR,
   and build crates. Do not add `unsafe` to bypass the borrow checker or chase micro-benchmarks.
   Quarantine unavoidable FFI/allocator `unsafe` in isolated crates with `// SAFETY:` proofs,
   negative tests, and sanitizer/Miri checks where supported.
8. Do not promise function-level incremental compilation where dependencies require invalidation.
9. Cache keys must include all semantic and code-generation inputs.
10. Keep generated artifacts out of source directories; use `build/`.
11. Add positive and negative tests for every language feature, including compile/verifier-fail
    tests for aliasing, dangling references, and scope escapes.
12. Prefer deterministic output and reproducible builds.
13. Keep public CLI behavior documented and covered by tests.
14. Do not invent benchmark results. Report measured hardware, compiler version, flags, and workload.
15. Avoid implementing every planned feature in one change. Follow the roadmap.
16. Never weaken or remove lints, checks, or failing tests (`#[allow(...)]`, `--cap-lints`,
    deleting CI steps) to force a green build.

## Rust conventions

- Use workspace-level dependency versions.
- Keep public APIs documented.
- Use `Result` for recoverable errors; avoid panics in normal compiler paths.
- Preserve source spans through every frontend representation.
- Use typed IDs rather than stringly typed references for compiler entities.
- Make cache serialization versioned.
- Keep backend-specific types out of frontend crates.
- Add unit tests and integration tests.
- Run `cargo fmt`, `cargo clippy`, and `cargo test` before proposing completion when available.

## Language design conventions

- Java-like syntax is the default ergonomic surface.
- Systems features are explicit when they affect ownership, allocation, or safety.
- Do not copy Java's GC or VM execution model.
- Single class inheritance; multiple interface implementation; composition is encouraged.
- Static dispatch should be preferred when dynamic dispatch is unnecessary.
- Generics should avoid mandatory runtime type erasure.
- Nullability must be explicit.
- Safe code must not permit dangling references or data races.

## Change workflow

For each task:

1. State which roadmap milestone it belongs to.
2. Inspect existing code and tests before editing.
3. Propose the smallest coherent implementation.
4. Update relevant documentation.
5. Add tests, including rejection tests where applicable.
6. Run formatting, linting, and tests.
7. Summarize implemented behavior, limitations, and commands actually executed.
8. Never describe a planned feature as implemented.

## Definition of done

A change is done only when code, tests, and documentation agree. If a test cannot be run,
state why. If a feature is partial, label it partial.
