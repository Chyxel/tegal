# 0005 — MIR, Cranelift code generation, and native linking (Phase 3 subset)

**Status:** Accepted  
**Roadmap milestone:** Phase 3 — first native executable (partial)

## Context

Phase 2 (ADR 0004) lowered checked programs to typed HIR for a single compilation
unit. Phase 3 adds a backend-neutral MIR, native code generation, and linking so
that a small subset of Tegal programs builds and runs as native executables with
no VM and no GC.

The full language (`docs/LANGUAGE_SPEC.md`) still includes OOP, arrays,
inheritance, generics, ownership, and a standard library. Those are not
implemented here; constructs outside the Phase 3 code-generation subset must be
rejected with diagnostics rather than compiled incorrectly.

## Decision

### Crates and API

- `tegal-mir` holds backend-neutral MIR: `MirUnit`, `MirFunction`, `MirLocal`,
  `MirBlock`, `MirInstruction`, `MirTerminator`, `MirConst`, `MirType`,
  `MirUnaryOp`, `MirBinaryOp`, `MirCallee`, and typed IDs `MirFunctionId`,
  `MirLocalId`, and `MirBlockId`. `tegal_mir::lower(&HirUnit) -> Result<MirUnit,
  Vec<Diagnostic>>` performs lowering. `tegal_mir::dump::unit(&MirUnit)` renders
  a deterministic, span-free textual dump.
- `tegal-backend-cranelift` holds `emit_object(&MirUnit) -> Result<Vec<u8>,
  BackendError>`, which emits a native relocatable object file for the host
  target using Cranelift.
- `tegal-linker` holds `link_executable(object, runtime_source, output)`,
  `write_runtime_source(path)`, `linker_available()`, and companion-path
  helpers. It embeds `runtime/tegal_runtime.c` with `include_str!`.
- `runtime/tegal_runtime.c` is the initial minimal C runtime: C-ABI print helpers
  and `tegal_runtime_init`.
- `tegalc mir <FILE>...` prints the MIR dump for files that check and lower
  cleanly. `tegalc build <FILE>... [-o <PATH>]` builds the source files through
  MIR and Cranelift into an executable (multi-file programs are specified in
  ADR 0006; the default output is named after the first file). The default
  output is `build/<stem>[.exe]` relative to the current working directory;
  generated artifacts are written to `build/`, never beside the source file.

### Dependencies

- Cranelift `0.135.12`: `cranelift-codegen`, `cranelift-frontend`,
  `cranelift-module`, `cranelift-native`, and `cranelift-object`. Cranelift is
  the development backend already chosen in `docs/DECISIONS.md`; its crates are
  licensed Apache-2.0 WITH LLVM-exception and are maintained by the Bytecode
  Alliance. Object emission is required by the roadmap and Cranelift does not
  generate machine code without a target ISA.
- `object` `0.39.1`, read-only features `read` and `std`: a dev-dependency of
  `tegal-backend-cranelift` used only to parse emitted object files and assert
  symbols and string data in tests. Apache-2.0/MIT. Compression features are
  disabled.
- No new runtime dependency is added for the linker: it invokes a system C
  compiler driver.

### MIR subset and lowering rules

- Lowering covers static methods with bodies (constructors and abstract methods
  are skipped), locals with primitive types, `if`/`else`, `while`,
  `break`/`continue`, `return`, assignments, unary and binary operators,
  literal constants, `move` pass-through, calls between static methods, and the
  `print`/`println` builtins.
- Unsupported constructs report `TGL-E3001`: instance fields, `this`, field
  access, `new`, explicit receivers, class/array-typed parameters or locals,
  static field initializers, and string literals containing NUL.
- Entry-point validation reports `TGL-E3002`: exactly one `main` is required;
  it must be a static method returning `void` with no parameters or a single
  `String[]` parameter, and it must have a body.
- Internal lowering invariants (block without a terminator, void value used as
  an operand, unsupported conversion, and similar inconsistencies) report
  `TGL-E3003`.
- Lowering creates one exported C-ABI wrapper function named `main` that calls
  the Tegal entry point with a `null` argument when it takes `String[]` and
  returns `0` as a C `int`. Tegal functions receive local symbols
  `tegal_fn_<n>`.
- Lowering is deterministic: functions are emitted in source order followed by
  the entry wrapper, and locals are allocated in deterministic traversal order.

### Initial ABI

| Tegal type | Machine representation |
| --- | --- |
| `void` | no value |
| `boolean` | `i8`, canonical `0`/`1` |
| `byte`, `short`, `int`, `long` | `i8`, `i16`, `i32`, `i64` |
| `u8`, `u16`, `u32`, `u64` | `i8`, `i16`, `i32`, `i64` |
| `isize`, `usize` | target pointer-sized integer |
| `char` | `i32` holding a Unicode scalar value |
| `float`, `double` | `f32`, `f64` |
| `String`, arrays, `null` | target pointer (`String` is a null-terminated UTF-8 byte sequence) |
| named class types | rejected by code generation in this subset |

- Functions use the platform C calling convention.
- String literals are stored once per distinct value in local data symbols
  `tegal_str_<n>` as NUL-terminated UTF-8.
- Runtime helpers are declared as external C-ABI functions:
  `tegal_runtime_init`, `tegal_print_newline`, `tegal_print_bool`,
  `tegal_print_char`, `tegal_print_i64`, `tegal_print_u64`,
  `tegal_print_f32`, `tegal_print_f64`, and `tegal_print_str`.
- The exported entry wrapper calls `tegal_runtime_init` before running Tegal
  code. On Windows the runtime switches standard output to binary mode so that
  `println` writes a single `\n` byte on every platform.
- Integer promotion happens in MIR as explicit `cast` instructions; the backend
  emits sign/zero extension, integer/float conversion, and `f32`/`f64`
  promotion accordingly.

### Code generation

- `emit_object` validates that function, local, and block IDs are sequential and
  that parameters reference declared non-void locals before code generation.
- Each function is lowered into a Cranelift function with SSA variables for
  every MIR local and a Cranelift block for every MIR basic block.
- The backend uses Cranelift's default settings; no explicit optimization pipeline is
  used. `emit_object` emits no debug information; `emit_object_with_debug` (and
  `tegalc build -g`) appends DWARF 4 line-table and subprogram debug sections as
  specified in ADR 0010.
- Emitted object bytes are deterministic for the same MIR unit (covered by a
  test).

### Linking

- The linker driver compiles the C runtime source and links it with the emitted
  object in one invocation. Candidate drivers are the `CC` environment variable
  when set, then `clang`, `cc`, and `gcc`.
- `tegalc build` writes the object file and runtime source into a unique
  temporary directory and removes that directory after linking.
- Driver failures include the captured standard error/standard output; when no
  driver is available, the error lists the candidates that were tried.

### Diagnostics summary

| Code | Meaning |
| --- | --- |
| `TGL-E3001` | Construct outside the initial code-generation subset |
| `TGL-E3002` | Invalid or missing entry point |
| `TGL-E3003` | Internal MIR lowering invariant failure |

## Limitations and out of scope

- Multi-file builds were out of scope in this ADR and are now specified in
  ADR 0006 (`docs/adr/0006-multi-file-modules.md`).
- No code generation for instance methods, fields, constructors, objects,
  arrays, inheritance, interfaces, generics, exceptions, or `String` operations
  beyond printing. Those constructs are rejected with `TGL-E3001`.
- No optimization pipeline or target selection beyond the host. Debug information
  is limited to the DWARF 4 line-table and subprogram subset in ADR 0010 (no
  local variables, types, unwind tables, or PDB output).
- No ownership, borrow, initialization, or no-heap verification. No generated
  code allocates on the heap in this subset. The C runtime is a minimal support
  boundary and is not verified no-heap; memory safety is not claimed until
  Phase 5.
- Floating-point printing uses C `%g`; the exact standard-library formatting
  contract remains open.
- Linking is environment-dependent: `tegalc build` needs a C compiler driver
  (`clang`, `cc`, or `gcc`, or `CC`) on `PATH`. Tests that link or run
  executables skip when no driver is available.
- The `CodegenBackend` trait sketched in `docs/COMPILER_ARCHITECTURE.md` is not
  introduced yet; `emit_object` is the concrete Phase 3 entry point.
- Proposed ecosystem primitives (`docs/LANGUAGE_SPEC.md` §15, ADR 0007) have no
  MIR, ABI, runtime, or code-generation support in this backend; they are not
  implemented.

## Consequences

- Positive tests: `crates/tegal-mir/tests/mir.rs` (hello-world dump, helper
  calls, entry wrapper, literals, casts, control flow, determinism),
  `crates/tegal-backend-cranelift/tests/backend.rs` (object symbols and string
  data, deterministic emission, validation rejects), `crates/tegal-linker/tests/
  linker.rs` (embedded runtime content, companion paths, native link), and
  `crates/tegalc/tests/cli.rs` (mir and build commands, compiling and running
  native executables, default output in `build/`).
- Negative tests: entry-point diagnostics, unsupported-construct diagnostics,
  backend validation failures, missing linker driver/object, and CLI usage and
  error exit codes.
- The deterministic `\n` newline decision can be revisited when the standard
  library defines a platform newline policy; changing it is a runtime change
  covered by the end-to-end tests.
- Multi-file builds (the Phase 3 exit gate) are implemented in ADR 0006;
  debug symbols and source mapping are implemented for the initial subset in
  ADR 0010.