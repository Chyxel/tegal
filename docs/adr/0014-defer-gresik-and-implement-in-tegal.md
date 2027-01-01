# ADR 0014 — Defer Gresik to the end of the roadmap and implement it in Tegal

- **Status:** Accepted (roadmap amendment; Gresik is not implemented yet)
- **Date:** Phase 5 (roadmap amendment)
- **Related:** [0006](0006-multi-file-modules.md),
  [0007](0007-proposed-ecosystem-primitives.md), [`../ROADMAP.md`](../ROADMAP.md),
  [`../GRESIK.md`](../GRESIK.md), [`../BOOTSTRAP.md`](../BOOTSTRAP.md)

## Context

The roadmap originally placed Gresik, the build system and package manager, at Phase 6
immediately after memory safety. It was planned as a separate Rust tool in the compiler
workspace (`tools/gresik/`), and Phase 7/8/9 followed it (incremental compiler, proposed
advanced language and ecosystem scope, and Tegal self-hosting).

Implementing Gresik in Rust first would make the Tegal build system depend on a Rust-hosted
implementation from the start. Gresik is a large, self-contained tool that exercises module
resolution, file I/O, data structures, diagnostics, and process execution — a good
dogfooding target for Tegal itself once the language and compiler are mature.

## Decision

1. Gresik moves to the end of the roadmap: it becomes **Phase 9 — Gresik**, after
   **Phase 8 — Tegal self-hosting**. Phase numbers of the intervening milestones shift down:
   old Phase 7 becomes Phase 6 (Incremental and parallel compiler), old Phase 8 becomes
   Phase 7 (Advanced language and ecosystem), old Phase 9 becomes Phase 8 (Tegal
   self-hosting). Roadmap references in existing documents and ADRs were renumbered to match.
2. Gresik is planned as a **Tegal implementation**, not a Rust crate or `tools/gresik/`
   binary. No Gresik implementation of any language exists yet; `tegalc` (Rust) remains the
   bootstrap compiler, and the self-hosting plan in `docs/BOOTSTRAP.md` is unchanged.
3. All planned Gresik behaviour (configuration files, schemas, dependency scopes,
   `gresik.lock`, CLI commands, task graph, reproducibility tests) and its exit gate are
   unchanged; only the sequence and implementation language are decided here.
4. No Rust `tools/gresik/` crate is scaffolded while the roadmap places Gresik after
   self-hosting.

## Consequences

- The roadmap order is now memory safety → incremental compiler → advanced language and
  ecosystem → self-hosting → Gresik.
- Early milestones have no Gresik dependency: source lists remain explicit arguments to
  `tegalc`, and import discovery from source sets remains unimplemented until Phase 9.
- Building Gresik in Tegal requires the language, compiler, and runtime to be capable enough
  after self-hosting; Gresik is not a prerequisite for self-hosting and is not counted among
  compiler phases.
- Documentation that mentions Gresik as Phase 6, or as an upcoming Rust tool, is updated to
  Phase 9 and the Tegal implementation decision. ADR 0007 and other earlier ADRs keep their
  decision content; only their roadmap phase numbers were updated to the renumbered roadmap.
