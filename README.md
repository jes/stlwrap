# stlwrap

`stlwrap` wraps a flat STL mesh around a cylinder and writes a new STL file.

## Prerequisites

### CLI

- Rust toolchain with `cargo` (`rustup` recommended)

### Web/WASM

- Rust toolchain with `cargo`
- Rust target: `wasm32-unknown-unknown`
- `wasm-bindgen` CLI (`cargo install wasm-bindgen-cli`)
- Vendored Three.js files present in `web/vendor/`
- Python 3 (for local static serving with `python3 -m http.server`)

## CLI usage

Build:

```bash
cargo build --release
```

Run:

```bash
cargo run --release -- -m 1.0 input.stl
```

Or with the copied binary from `make`:

```bash
./stlwrap -m 1.0 input.stl
```

Output defaults to:

- `input.stl` -> `input.wrap.stl`
- `input.STL` -> `input.wrap.stl`
- `input` -> `input.wrap.stl`

Or specify a custom output file with `-o/--output`.

Axis mapping options:

- `--angle-axis <x|y|z>`: source axis to unwrap around the cylinder angle
- `--radius-axis <x|y|z>`: source axis to use as radius
- The remaining axis is used as cylinder height (rotation axis)

There are 6 valid axis mappings (3 choices for angle axis, then 2 for radius).
Default is `--angle-axis x --radius-axis y` (so `z` is height), matching the
original behavior.

## Web interface (client-side + wasm)

A browser UI lives in `web/` and runs entirely client-side. It can:

- load an STL file from disk
- set the same wrapping parameters (`max-length`, angle axis, radius axis)
- render a pannable/zoomable 3D preview
- toggle between original and wrapped meshes
- download wrapped STL output

The heavy lifting is done by compiling this crate to WebAssembly.

### Build web assets

Build everything for web:

```bash
make web
```

This will:

- compile wasm from Rust
- generate JS/wasm bindings under `web/wasm/`

### Run locally

Serve the `web/` directory over HTTP (recommended for wasm):

```bash
python3 -m http.server 8000 --directory web
```

Then open <http://localhost:8000/>.

## Library usage

The wrapping logic is available in `src/lib.rs` so it can be reused from other
Rust code (and later exposed to WebAssembly bindings).

```rust
use stlwrap::{wrap_stl_reader_writer, WrapConfig};
use std::fs::File;

let mut input = File::open("input.stl")?;
let mut output = File::create("output.stl")?;
wrap_stl_reader_writer(&mut input, &mut output, WrapConfig { max_length: 1.0 })?;
```

Main APIs:

- `wrap_stl_reader_writer`: stream STL in/out
- `wrap_indexed_mesh`: wrap an `stl_io::IndexedMesh`
- `wrap_triangles`: wrap prebuilt triangles
- `wrap_*_with_config`: same APIs with axis mapping control

## WebAssembly direction

The new library layer is pure Rust geometry logic with no global mutable state
or `unsafe`, which makes it suitable for a future `wasm-bindgen` wrapper crate.
Typical next step is adding a small wasm-facing function that accepts bytes and
returns wrapped STL bytes.

## Tests

Run tests with:

```bash
cargo test
```

Current tests cover:

- x-range mapping behavior
- triangle subdivision constraints
- degenerate triangle normal handling
- invalid configuration validation
