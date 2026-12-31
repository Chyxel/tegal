# Gresik — Build System and Package Manager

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
