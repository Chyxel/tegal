<p align="center">
  <img src="../resources/assets/icons/svg/tegal-ikon.svg" alt="Tegal" width="40" height="40">
  <img src="../resources/assets/icons/svg/gresik-ikon.svg" alt="Gresik" width="40" height="40">
</p>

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

## Repository brand assets

The Tegal and Gresik icons and logos for this repository live in `resources/assets/icons/`
(SVG under `resources/assets/icons/svg`, PNG under `resources/assets/icons/png`), outside the
`src/main/resources` layout above. See [`BRANDING.md`](BRANDING.md) for the file list and naming rules.

## Proposed ecosystem package layout (not implemented)

Status: **proposed / planned** coverage-first scope (`docs/LANGUAGE_SPEC.md` §15,
`docs/ROADMAP.md` Phase 7). No `std/` tree exists in this workspace yet; do not create empty
directories for it until the roadmap reaches the relevant sub-track. Package/module names
below are provisional and are open decisions in `docs/DECISIONS.md`.

Proposed logical grouping of the ecosystem primitives:

- `std.memory` — explicit layout/views/spans, allocator interfaces (arena/bump, pool,
  global) with `@NoHeap`-visible contracts, and explicit `unsafe`/C ABI boundaries.
- `std.net` — endianness/bit views, zero-copy buffers, non-blocking/evented I/O, raw
  socket/`pcap`/TUN-TAP boundaries, monotonic time/backpressure, and HTTP/1.1-first protocol
  support (TLS 1.2/1.3 and HTTP/3/QUIC via FFI/native bindings, not hand-rolled crypto).
- `std.math` — numeric/scientific helpers (complex numbers, arbitrary precision,
  multidimensional slicing/broadcasting, SIMD/BLAS/GPU FFI hooks). The formal-verification/
  proof track is a long-term post-core research track, not part of this package.
- `std.gfx` — event loop/message bus, surface/swapchain contracts, graphics math, software
  rasterizer, and thin FFI-backed command-buffer/shader bindings.
- `std.text`, `std.fs`, `std.sync`, `std.meta` — UTF-8/text/format and regex/lexer helpers,
  filesystem/process, concurrency/synchronization, minimal reflection/derive/macros and
  built-in test harness. `Result`/error values are a core language concern.

Gresik packaging and dependency resolution for these modules remain planned (Phase 9); the
compiler workspace currently contains only the crates listed in `README.md` and
`Cargo.toml`.
