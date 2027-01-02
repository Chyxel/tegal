# AGENTS.md — Instructions for AI Coding Agents

## Mission

Build Tegal and Gresik according to the repository specifications. Tegal is a native, statically typed, memory-safe language with Java-inspired syntax. Gresik is its independent build system and package manager.

## Source of truth

Read these files before making architectural changes (in this order):

1. `docs/DECISIONS.md`
2. `docs/LANGUAGE_SPEC.md`
3. `docs/MEMORY_MODEL.md`
4. `docs/COMPILER_ARCHITECTURE.md`
5. `docs/ROADMAP.md`

Supporting sources: `PRD.md` (top-level product requirements), `docs/PRD.md` (detailed functional requirements), `docs/adr/` (accepted and proposed architecture decisions), and `README.md` (current status, repository map, and commands actually available). `docs/ROADMAP.md` is the canonical roadmap; there is no separate root `ROADMAP.md`.

If documents conflict, do not silently choose one. Report the conflict and propose a decision. The accepted decisions in `docs/DECISIONS.md` take precedence until explicitly amended.

## Current workspace snapshot

`docs/ROADMAP.md` and `docs/DECISIONS.md` hold the detailed status; check the code before relying on this summary.

Implemented in Rust under this workspace: `crates/tegalc`, `tegal-source`, `tegal-diagnostics`, `tegal-lexer`, `tegal-ast`, `tegal-parser`, `tegal-fmt`, `tegal-hir`, `tegal-typeck`, `tegal-mir`, `tegal-backend-cranelift`, `tegal-linker`, `tegal-bench`, and `runtime/tegal_runtime.c`. `tegalc` exposes `check`, `hir`, `mir`, `fmt`, and `build` (with `-g`/`--debug`).

- Phases 0–3: done for their initial subsets, including multi-file builds (ADR 0006) and DWARF 4 line tables and subprogram entries (ADR 0010).
- Phase 4: initial OOP subset, including single inheritance, interfaces, instance object code generation, and static/dynamic dispatch (ADR 0008, ADR 0011).
- Phase 5: **partial**, exit gate not met. Subsets exist for definite assignment, `move`/`borrow` checking, escape analysis and stack placement, `@NoHeap` verification, the `@Unsafe`/`unsafe` call gate, local storage modifiers, deterministic release and `drop()` for non-escaping objects, and local `shared`/`weak` bindings (ADR 0012, 0013, 0015–0021).
- Still open in Phase 5: full lifetime/region inference, reclamation of escaping heap objects, inline aggregate embedding, static object storage, complete ARC/weak coverage, raw-pointer and C ABI FFI rules, and abstract/interface `@NoHeap` inference.
- `struct` and `enum` are parsed and type-checked, and enums lower to integer ordinals (ADR 0009). Struct construction, layout, and runtime field access are not implemented.
- Not implemented: Phases 6–9 (including incremental compilation and Gresik), generics, arrays, exceptions, virtual tables, and the standard library. Do not describe them as available, and do not claim full memory safety.

The Phase 7 ecosystem primitives recorded in `docs/LANGUAGE_SPEC.md` §15 and `docs/ROADMAP.md` (layout/allocators, networking, graphics, numeric and formal-verification tracks, and general ecosystem basics) are **proposed / planned** coverage-first scope. They are not implemented, mature, or audited. Every mention in docs, issues, or code comments must keep an explicit **proposed** / **planned** label until code, tests, and documentation exist together.

## Non-negotiable identity

- Language name: **Tegal**.
- Source extension: **`.tgl`**.
- Compiler executable: **`tegalc`**.
- Build/package manager: **Gresik**.
- Gresik config: **`gresik.properties`**, **`gresik.yaml`**, and **`settings.yaml`**.
- Lockfile: **`gresik.lock`**.
- Never introduce `.grsk`.
- Never use `gradle.properties`.
- Do not call Gresik Gradle or imply it is Gradle-compatible unless compatibility is explicitly designed and documented.
- Compiler implementation starts in Rust.
- Tegal programs compile to native code; no VM and no GC.

## Engineering rules

1. Prefer small, independently testable crates and modules.
2. Keep frontend, semantic analysis, IR, backend, linker, and build system boundaries explicit.
3. Do not add a dependency without explaining why it is needed and checking its license/maintenance.
4. Do not claim memory safety until ownership, borrowing, lifetime, initialization, and unsafe boundaries are implemented and tested.
5. Never silently insert heap allocation in a verified no-heap function.
6. Zero runtime reference-counting overhead: forbid `Rc`, `Arc`, `Weak`, atomic refcounts, or implicit retain/release loops in Tegal runtime objects, codegen, and hot paths. Prefer compile-time ownership/borrowing and scoped arena/region lifetimes; any exception requires an explicit ADR and must not touch hot paths.
7. Zero casual `unsafe`: default to `#![forbid(unsafe_code)]` in core compiler, verifier, IR, and build crates. Do not add `unsafe` to bypass the borrow checker or chase micro-benchmarks. Quarantine unavoidable FFI/allocator `unsafe` in isolated crates with `// SAFETY:` proofs, negative tests, and sanitizer/Miri checks where supported.
8. Do not promise function-level incremental compilation where dependencies require invalidation.
9. Cache keys must include all semantic and code-generation inputs.
10. Keep generated artifacts out of source directories; use `build/`.
11. Add positive and negative tests for every language feature, including compile/verifier-fail tests for aliasing, dangling references, and scope escapes.
12. Prefer deterministic output and reproducible builds.
13. Keep public CLI behavior documented and covered by tests.
14. Do not invent benchmark results. Report measured hardware, compiler version, flags, and workload.
15. Avoid implementing every planned feature in one change. Follow the roadmap; the only exception to phase order is "Stuck work and phase switching" below.
16. Never weaken or remove lints, checks, or failing tests (`#[allow(...)]`, `--cap-lints`, deleting CI steps) to force a green build.
17. Phase 7 ecosystem primitives are **proposed / planned** coverage-first scope, not implemented or audited. Label them explicitly as proposed/planned in documentation and never claim they exist, are stable, or are verified until an ADR and tests back them.
18. Keep documentation links, CLI help, crate names, and phase checkboxes consistent with the workspace. Update `README.md`, `docs/`, and the relevant ADR in the same change.

## Stuck work and phase switching

A slow or blocked item must not stall the whole project. Agents may park it and move to work in another phase without waiting for approval, following these rules.

### When an item counts as stuck

Any one of these is enough:

- Three distinct approaches have failed to pass the item's tests.
- Three consecutive work iterations (edit, then build/test) show no measurable progress, such as no additional passing test and no resolved compiler error.
- It needs a design decision, ADR, dependency, or tool that is not available now.
- It turns out to be much larger than planned and cannot be split into a small coherent slice.

Before parking, try once to split the item. If a smaller slice is useful on its own, finish that slice and park only the rest.

### Before switching

1. Leave the workspace green: CI checks pass. Remove your own unfinished changes, or keep them on a separate branch. Never discard changes you did not make.
2. Record the item in `docs/BLOCKERS.md` (create it if missing): phase, item, approaches tried, exact errors, suspected cause, and the condition for resuming.
3. Keep its roadmap checkbox unchecked and label it **partial** or **planned**.

### Choosing the next item

Pick from `docs/ROADMAP.md` the smallest item, in any phase, that:

- does not depend on a parked item;
- can be tested on its own and finished end to end (code, tests, documentation);
- needs no unresolved design decision.

If several qualify, prefer the one that unblocks the parked item or other work, then the earliest phase. If none qualifies, stop and report to the user.

### Phase constraints

- Phase 9 (Gresik) waits for Phase 8 self-hosting (ADR 0014). Never switch to it early, and never start a Rust implementation of Gresik.
- Phase 8 self-hosting needs a stable language subset and compiler data structures. Do not start it just because another item is parked.
- Phase 6 is the first place to look when Phase 5 is parked: neither document states that it depends on the unfinished Phase 5 items. Check this in the code before starting.
- Phase 7 items are proposed. Take one only if its open decisions in `docs/DECISIONS.md` are settled and an ADR covers it.

### Limits

- Switching never permits stubs presented as finished, weakened or deleted tests or lints, new `unsafe` as a shortcut, or skipping memory-safety, no-GC, or no-heap rules.
- A phase with parked items is not complete. Later work must not claim guarantees that depend on them.
- Accepted decisions in `docs/DECISIONS.md` and hard dependencies in `docs/ROADMAP.md` still apply.
- Keep at most three parked items. At three, revisit the oldest or ask the user before parking another.
- Re-check `docs/BLOCKERS.md` after finishing each switched item, and resume a parked item once its condition is met.

### Report

Tell the user what was parked, why, what you switched to, and what is needed to resume.

## Rust conventions

- Use workspace-level dependency versions.
- Keep public APIs documented.
- Use `Result` for recoverable errors; avoid panics in normal compiler paths.
- Preserve source spans through every frontend representation.
- Use typed IDs rather than stringly typed references for compiler entities.
- Make cache serialization versioned.
- Keep backend-specific types out of frontend crates.
- Add unit tests and integration tests.
- Workspace lints enforce `missing_docs = warn`, `unsafe_code = forbid`, and `clippy::all = warn`; keep public APIs documented and keep core crates free of `unsafe`.
- Keep Markdown cross-links and documented CLI commands synchronized with code. Run the CI checks from `.github/workflows/ci.yml`: `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace --all-targets`, the `tegal-bench` smoke command, and `python3 scripts/check_doc_links.py` when editing documentation.

## Language design conventions

- Java-like syntax is the default ergonomic surface.
- Systems features are explicit when they affect ownership, allocation, or safety.
- Do not copy Java's GC or VM execution model.
- Single class inheritance; multiple interface implementation; composition is encouraged.
- Static dispatch should be preferred when dynamic dispatch is unnecessary.
- Generics should avoid mandatory runtime type erasure.
- Nullability must be explicit.
- Safe code must not permit dangling references or data races.
- Proposed ecosystem primitives (layout/allocators, networking, graphics, numeric/formal math, general ecosystem basics) must preserve the no-GC, no-implicit-reference-counting, explicit-`unsafe`/C-ABI-boundary, and no-heap verification rules. Do not weaken those rules to make a proposed feature easier.

## Change workflow

For each task:

1. State which roadmap milestone it belongs to.
2. Inspect existing code and tests before editing.
3. Propose the smallest coherent implementation.
4. Update relevant documentation and keep cross-references and proposed/planned labels accurate.
5. Add tests, including rejection tests where applicable.
6. Run formatting, linting, tests, and `python3 scripts/check_doc_links.py` for documentation changes.
7. Summarize implemented behavior, limitations, and commands actually executed.
8. Never describe a planned feature as implemented.

## Definition of done

A change is done only when code, tests, and documentation agree. If a test cannot be run, state why. If a feature is partial, label it partial. Proposed/planned features must stay clearly labelled and must not be counted as implemented.
