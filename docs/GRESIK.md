<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="../resources/assets/icons/svg/gresik-logo-latar-gelap.svg">
    <source media="(prefers-color-scheme: light)" srcset="../resources/assets/icons/svg/gresik-logo-latar-terang.svg">
    <img src="../resources/assets/icons/svg/gresik-logo-latar-terang.svg" alt="Gresik" height="56">
  </picture>
</p>

# Gresik — Build System and Package Manager

**Status:** planned design (Phase 9; deferred to the end of the roadmap from the original
Phase 6 slot). Gresik is not implemented yet; no Gresik executable, configuration parser,
or lockfile tool exists in this repository. All commands and schemas below are proposed
interfaces and must not be described as available. Gresik will be implemented in Tegal
itself after self-hosting instead of as an early Rust tool (ADR 0014).

## 1. Role

Gresik is the independent build system and package manager for Tegal. It is inspired by useful
capabilities found in modern build tools, but it is not Gradle and does not reuse Gradle's name
or file extension.

## 2. Configuration files

### `gresik.properties`

Simple engine settings:

```properties
gresik.parallel=true
gresik.incremental=true
gresik.cache=true
gresik.workers=auto
gresik.build.directory=build
tegal.compiler.backend=cranelift
tegal.compiler.optimization=development
```

### `gresik.yaml`

Structured build configuration:

```yaml
project:
  name: MyApplication
  group: com.example
  version: "1.0.0"

application:
  mainClass: com.example.Main

compile:
  backend:
    development: cranelift
    release: llvm
  incremental: true
  parallel: true

dependencies:
  implementation:
    - "com.example:json:1.0.0"
  testImplementation:
    - "com.example:test:1.0.0"
```

### `settings.yaml`

Project/module configuration:

```yaml
rootProject: MyApplication
modules:
  - app
  - core
```

The exact schema is provisional. A single canonical schema and validation rules must be
implemented before compatibility is promised.

## 3. Dependency scopes

Planned scopes:
- `api`
- `implementation`
- `compileOnly`
- `runtimeOnly`
- `testImplementation`

## 4. Lockfile

`gresik.lock` must record:
- Package coordinates and resolved versions.
- Registry/source identity.
- Content checksum.
- Transitive dependency edges.
- Relevant target/platform constraints.
- Lockfile schema version.

## 5. CLI

Planned commands:

```bash
gresik init
gresik build
gresik run
gresik check
gresik test
gresik add
gresik remove
gresik update
gresik clean
gresik package
gresik doctor
```

## 6. Build model

Gresik should use a task graph with declared inputs and outputs. Cache keys must include source
hashes, compiler version, target triple, build profile, dependency identities, and relevant
configuration. A task must not be cached if it has undeclared side effects.

## 7. Configuration precedence

Proposed precedence:
1. CLI arguments.
2. `gresik.yaml` task/profile values.
3. `settings.yaml`.
4. `gresik.properties`.
5. Built-in defaults.

Schema ownership should avoid duplicate keys. Invalid or conflicting settings should produce
clear diagnostics.

## 8. Proposed ecosystem packages (not implemented)

The coverage-first ecosystem primitives in `docs/LANGUAGE_SPEC.md` §15 and
`docs/ROADMAP.md` Phase 7 (layout/allocators, packet/networking, window/graphics,
numeric/formal-proof math, and general ecosystem basics) are **proposed / planned** and not
implemented. If they are delivered through Gresik, they should be versioned packages or
bundled standard-library modules with the dependency scopes above, checksums and transitive
edges in `gresik.lock`, and reproducible build inputs. Package names, registry protocol,
and stdlib-versus-package ownership remain open decisions in `docs/DECISIONS.md`; no
`.grsk` extension or `gradle.properties` is introduced, and these modules must preserve the
no-GC, explicit-`unsafe`/C-ABI, and `@NoHeap` rules.
