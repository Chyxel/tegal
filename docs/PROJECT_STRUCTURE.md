# Tegal Project Structure

## Standard application layout

```text
MyApplication/
├── gresik.properties
├── gresik.yaml
├── gresik.lock
├── settings.yaml
├── config/
│   ├── application.yaml
│   ├── compiler.yaml
│   └── environment.yaml
├── src/
│   ├── main/
│   │   ├── tegal/
│   │   │   └── com/example/Main.tgl
│   │   └── resources/
│   └── test/
│       ├── tegal/
│       │   └── com/example/MainTest.tgl
│       └── resources/
├── build/
└── libs/
```

## Rules

- Source code is under `src/main/tegal`.
- Tests are under `src/test/tegal`.
- Resources are separate from source code.
- Package directory structure mirrors package declarations.
- `build/` is generated and should normally be ignored by version control.
- `libs/` is for explicitly vendored local libraries; dependency resolution should otherwise use
  Gresik.
- `gresik.properties` contains simple Gresik engine properties.
- `gresik.yaml` contains structured build configuration.
- `settings.yaml` contains project and module settings.
- `gresik.lock` pins resolved dependencies.
- No `.grsk` files and no `gradle.properties`.
