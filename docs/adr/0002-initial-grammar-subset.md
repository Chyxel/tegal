# ADR 0002 — Initial grammar subset

**Status:** Accepted  
**Roadmap milestone:** Phase 0 / Phase 1 — initial grammar and frontend core

## Context

The language specification is a draft. Phase 1 needs a concrete, testable
frontend subset before later phases add type checking and execution. The
subset must cover the documented Hello World, classes, interfaces, fields,
constructors, methods, local variables, and common control flow, while
leaving speculative syntax out.

## Decision

The initial lexer and parser support the following subset.

### Lexical rules

- Source is UTF-8. Spans are half-open byte ranges in a file. A leading UTF-8 byte
  order mark is currently rejected as an unexpected character (`TGL-E0001`); whether to
  accept it is an open decision in `DECISIONS.md`.
- Identifiers are ASCII letters or `_`, followed by ASCII letters, digits, or
  `_`. Non-ASCII identifiers are rejected with `TGL-E0001`; Unicode is allowed
  inside comments and string/character literals.
- Whitespace separates tokens. `//` line comments and non-nested `/* ... */`
  block comments are trivia and are not represented in the token stream.
- Keywords include the documented modifiers, primitive types (`void`,
  `boolean`, `byte`, `short`, `int`, `long`, `u8`, `u16`, `u32`, `u64`,
  `isize`, `usize`, `float`, `double`, `char`), control-flow keywords,
  literals (`true`, `false`, `null`), and reserved systems keywords (`move`,
  `borrow`, `mut`, `shared`, `weak`, `stack`, `heap`, `inline`, `unsafe`).
  ADR 0009 adds the `struct` and `enum` declaration keywords.
- Integer literals support decimal, `0x`/`0X` hexadecimal, and `0b`/`0B`
  binary digits with `_` separators between digits. Floating-point literals
  support a decimal point or an exponent. Numeric suffixes, shifts, and
  nested comments are not part of this subset.
- String literals support `\b`, `\f`, `\n`, `\r`, `\t`, `\\`, `\'`, `\"`,
  `\0`, and `\uXXXX` escapes. Character literals must contain exactly one
  character after escape decoding.
- Punctuation and operators are tokenized with longest match.

### Syntactic rules

- A compilation unit is: optional `package` declaration, zero or more
  `import` declarations, then zero or more `class`/`interface` declarations
  (plus `struct`/`enum` declarations added by ADR 0009).
- Type declarations accept annotations (`@Name`, also `@A.B`), the modifiers
  `public`, `private`, `protected`, `static`, `final`, and `abstract`, an
  optional type-parameter list (`<T, U>`), optional `extends`, optional
  `implements`, and a brace-delimited body.
- Members are fields, constructors, and methods. Constructors are recognized
  by an identifier followed by `(`. Methods may omit their body (ending in
  `;`), which is required for interface declarations in the documented
  examples.
- Types are primitive keywords or possibly qualified named types with
  optional generic arguments `<...>`, an optional nullable marker `?`, and
  zero or more `[]` array dimensions (`String[] args` is therefore parsed).
- Statements: blocks, local declarations (`var` or explicit type, optional
  `final`), expression statements, `return`, `if`/`else`, `while`, `break`,
  `continue`, and empty statements.
- Expressions: literals, identifiers, `this`, `super`, parenthesized
  expressions, member access, calls, `new Type(args)`, prefix unary
  operators (`!`, `-`, `+`, `~`), `move`, binary operators with Java-style
  precedence (multiplicative, additive, relational, equality, bitwise,
  logical), and right-associative assignment operators (`=`, `+=`, `-=`,
  `*=`, `/=`, `%=`, `&=`, `|=`, `^=`).
- Expressions include `null`. Optional chaining (`?.`) is **not** yet
  parsed; `@NoHeap` is parsed as an annotation but has no semantics yet.
- `for`, `do`, `switch`, array-index expressions, casts, `borrow`
  declarations, `shared`/`weak` declarations, `stack`/`heap`/`inline`
  declarations, `unsafe` blocks, lambdas, and package/import wildcards are
  reserved for later phases. Encountering them currently produces a syntax
  diagnostic.
- Logical operators `&&` and `||` are parsed into binary expressions; type
  checking and short-circuit code generation are later phases.

### Error handling

- Lexical errors use codes `TGL-E0001` through `TGL-E0007` (described in the
  `tegal-lexer` crate docs).
- Parser syntax errors use `TGL-E1000`. Recovery skips to a statement,
  member, or top-level boundary and continues parsing. Every token retains
  its `SourceSpan`, and recovered declarations/statements remain in the AST
  when they are structurally complete.
- Lexical diagnostics are reported before parser diagnostics in
  `ParseResult::diagnostics()`.

## Consequences

- The documented Hello World and core OOP examples parse into a typed AST
  with spans and are covered by integration tests.
- Unsupported syntax is rejected with clear diagnostics rather than being
  silently accepted.
- Type checking, name resolution, and code generation are separate later
  phases; this ADR does not claim semantic validity for a parsed tree.

## Later updates

- ADR 0004 added typed HIR and type checking for this initial subset; ADR 0005
  added MIR, Cranelift code generation, and linking; ADR 0006 made single-type
  imports resolve across explicitly listed source files. No new grammar was
  added by those phases; the subset above remains the baseline.
- The leading UTF-8 BOM decision remains open in `docs/DECISIONS.md` (currently
  rejected as `TGL-E0001`).
- ADR 0009 adds the `struct` and `enum` keywords and declarations:
  `struct Name { field* }` (field declarations only) and
  `enum Name { CONST (, CONST)* }` with an optional trailing comma or semicolon.
  It also adds `TypeDeclKind::{Struct, Enum}`, `TypeDecl::variants`, and
  `HirExprKind::EnumConstant`; the rest of the subset above is unchanged.
- Proposed ecosystem primitives (`docs/LANGUAGE_SPEC.md` §15, ADR 0007) are not
  part of this grammar and are not implemented.
