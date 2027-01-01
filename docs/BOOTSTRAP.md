<p align="center">
  <img src="../resources/assets/icons/svg/tegal-ikon.svg" alt="Tegal" width="40" height="40">
</p>

# Bootstrap Plan — Rust Compiler to Tegal Self-Hosting

**Status:** planning document (Phase 8). No compiler components are implemented in Tegal
yet; `tegalc` is the Rust bootstrap compiler. Self-hosting must not be claimed before the
exit criteria in §4 are met. Proposed ecosystem primitives (`docs/LANGUAGE_SPEC.md` §15,
`docs/ROADMAP.md` Phase 7) are not implemented and are not a bootstrap prerequisite.
Gresik (Phase 9) follows self-hosting and will be implemented in Tegal itself (ADR 0014);
it is not part of the bootstrap compiler.

## 1. Meaning of self-hosting

Tegal is self-hosting when a Tegal compiler implementation, compiled by an earlier trusted
compiler, can compile the Tegal compiler source to produce a new working compiler. A genuine
stage-2 process should be reproducible and pass the compiler's test suite.

Writing a parser or tool in Tegal alone does not make the language self-hosting.

## 2. Stages

### Stage 0 — Rust bootstrap compiler

The initial `tegalc` is implemented in Rust. It supports a deliberately small Tegal subset and
produces native code (Phases 0–3, ADR 0001–0006). Ownership, generics, inheritance, Gresik,
incremental compilation, and the proposed ecosystem primitives are not implemented yet.

### Stage 1 — Tegal compiler source

Implement compiler components in Tegal:
- Source and span handling.
- Lexer.
- Parser.
- AST/HIR data structures.
- Diagnostics.
- Module and symbol resolution.
- Type checking.
- MIR lowering.
- Incremental query logic.
- Code generation interfaces.

The Rust compiler remains the trusted bootstrap compiler and may provide platform/runtime
interfaces.

### Stage 2 — Compile Tegal compiler with Stage 1

Use the Rust-hosted compiler to compile the Tegal compiler source. Run conformance, integration,
and compiler tests against the resulting executable.

### Stage 3 — Self-rebuild

Use the Stage 1-generated compiler to compile the same Tegal compiler source again. This produces
Stage 2. Compare behavior and artifacts under documented reproducibility rules.

### Stage 4 — Reduce bootstrap dependency

Move remaining compiler functionality from Rust to Tegal where beneficial. Keep minimal platform
shims or backend bindings if justified.

## 3. Bootstrap trust

Document:
- Which compiler binary is trusted at each stage.
- Compiler source revision.
- Toolchain and target.
- Dependency lock state.
- Build flags.
- Test results.
- Artifact hashes.
- Any nondeterministic sections.

## 4. Exit criteria

- Compiler implementation is predominantly Tegal.
- Stage 1 can compile Stage 2 from Tegal sources.
- Stage 2 passes the same compiler test suite.
- Rebuild process is repeatable.
- No unsupported self-hosting claim is made before this gate.
