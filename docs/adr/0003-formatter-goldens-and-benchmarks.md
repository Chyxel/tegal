# ADR 0003 — Formatter baseline, golden parser tests, and benchmark harness

**Status:** Accepted  
**Roadmap milestone:** Phase 0 (benchmark harness) and Phase 1 (formatter
baseline, golden parser tests)

## Context

Phase 0 requires a documented compiler skeleton with a benchmark harness.
Phase 1 requires a pretty-printer/formatter baseline and golden parser tests
for the grammar subset frozen in ADR 0002. At the time of this ADR the
repository had no external runtime dependencies and was intended to stay easy
to build offline; ADR 0005 later added Cranelift and `object` dependencies for
the native backend, while `tegal-bench` itself remains dependency-free.

## Decision

### Canonical formatter (`tegal-fmt`)

- The formatter operates on the AST, not on tokens or raw trivia.
- `format_unit` produces deterministic canonical text; `format_source` parses
  first and returns the parse diagnostics instead of output when the source
  has lexical or syntax errors.
- Canonical style:
  - four-space indentation;
  - one declaration or statement per line;
  - blank lines between the package, imports, and type declarations, and
    between members of a type;
  - single spaces around binary and assignment operators;
  - `Name<T, U>`, `extends A, B`, `implements C, D`, `Type name` parameters;
  - empty type, method, and block bodies written as `{}`;
  - explicit parentheses from the source are preserved, and no new
    parentheses are added around parsed expressions except where operator
    precedence requires them; repeated unary signs are separated by a space
    (`- -c`) so they do not lex as `--` or `++`;
  - string and character literals are re-escaped from their decoded values;
    non-printable characters use the existing `\b`, `\f`, `\n`, `\r`, `\t`,
    `\0`, and `\uXXXX` escapes.
- Comments are not represented in the AST, so the formatter drops them.
  `tegalc fmt --write` refuses files whose source contains comments until
  comment-preserving formatting exists.
- CLI behavior:
  - `tegalc fmt <FILE>...` prints formatted source to stdout;
  - `tegalc fmt --check <FILE>...` exits `1` when a file differs;
  - `tegalc fmt --write <FILE>...` rewrites files in place and exits `0`
    when files were rewritten;
  - parse diagnostics exit `1`; usage or I/O errors exit `2`.
- No line-width wrapping is attempted in this baseline.

### Golden parser tests

- Cases live under `crates/tegal-parser/tests/golden/`:
  - `valid/<name>.tgl` with expected `<name>.ast`, produced by
    `tegal_ast::dump::unit`;
  - `invalid/<name>.tgl` with expected `<name>.diag`, listing severity,
    stable diagnostic code, line:column, message, notes, and suggestions.
- `tegal_ast::dump::unit` is a deterministic, span-free description used for
  tests and tooling inspection; it is not a serialization format.
- Running the golden test with `UPDATE_GOLDEN=1` rewrites expected files.
  Golden changes are reviewed like code.
- A separate test fails when an `.ast` or `.diag` file has no matching
  `.tgl` source, and when a valid source produces diagnostics or an invalid
  source produces none.

### Benchmark harness (`tegal-bench`)

- The harness has no external dependencies (no Criterion) to keep builds
  offline and the workspace dependency-free.
- `generate_source(classes)` deterministically generates a synthetic Tegal
  workload of classes with fields, constructors, methods, expressions, and
  control flow. The generated source must parse without diagnostics.
- `run` warms up once, then times `tegal_lexer::lex` and
  `tegal_parser::parse` (lex plus parse) over `iterations` repetitions and
  reports totals, averages, throughput, workload bytes, profile, OS, arch,
  and the `rustc` version captured at build time.
- `tegal-bench` supports `--classes`, `--iterations`, `--json`, and `--help`.
- `docs/BENCHMARKS.md` records the methodology and any reported numbers with
  hardware, compiler version, profile, flags, and workload. Results are
  smoke measurements, not claims of parity with other compilers or backends.

## Consequences

- Formatting is idempotent and re-parses to the same structural AST for the
  supported subset; tests enforce both properties.
- Comment-preserving formatting remains an open follow-up; the CLI degrades
  safely by refusing in-place rewrites of commented files.
- Golden tests make parser and diagnostic regressions visible as diffs; they
  do not replace the focused unit and integration tests in the parser crate.
- Benchmark numbers are comparable only when hardware, flags, and workload
  are reported together.

## Later updates

- The benchmark harness now also measures `check` (lex, parse, and
  `tegal_typeck::check`), and CI runs a smoke invocation; see
  `docs/BENCHMARKS.md`.
- ADR 0005 added Cranelift and `object` dependencies to the workspace;
  `tegal-bench` remains dependency-free.
