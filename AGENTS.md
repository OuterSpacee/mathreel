# Working on this repository

Notes for coding agents (and people) changing mathreel itself. To *use* mathreel, read
[SKILL.md](SKILL.md) instead.

## Layout

* `crates/mathreel/src/` is the engine and does no I/O.
  * `lang/`: lexer, parser, interpreter (`interp.rs`), built-in functions
    (`builtins.rs`), math objects (`mathobj.rs`), animation scheduling (`anims.rs`).
  * `tex/`: TeX parser, symbol tables and layout (TeX rules plus the OpenType MATH
    table).
  * `scene.rs`: objects, tracks and the frame at time t. `render.rs` and `raster.rs`:
    the rasterizer. `encode/`: GIF, APNG, PNG and SVG/HTML writers.
  * `api.rs`: entry points shared by the command line, MCP and WebAssembly.
  * `spec.txt`: the text of `mathreel spec`. It must stay at 600 tokens or fewer
    (`bench/bench.py` counts them).
* `crates/mathreel-cli/`: the `mathreel` command (`main.rs`), parallel frame rendering
  (`par.rs`) and the MCP server (`mcp.rs`).
* `crates/mathreel-wasm/`: a C-ABI WebAssembly wrapper; `npm/` loads it from Node.

## Rules

* Pure Rust, no C dependencies. Keep the core free of I/O and of threads.
* Output must be deterministic: no hash-map iteration order in output, no time or
  randomness, and transcendental functions only from `crate::m` (libm), never `f64::sin`
  and friends, so native and WebAssembly builds produce identical bytes.
* Every user-facing error needs a line, a column and, where possible, a hint.
* New functions and options go in `docs/guide.md`; keep `spec.txt` under 600 tokens.
* Do not document anything that does not work.

## Checks before a change is done

```sh
cargo build --release
cargo test
cargo clippy --all-targets -- -D warnings
cargo build --release -p mathreel-wasm --target wasm32-unknown-unknown
cd npm && npm run build && npm test
```

Then render the examples (`python tools/render_examples.py`) and look at the frames
(`mathreel preview examples/<name>.reel`). If a change affects sizes or speed, run
`python bench/bench.py` and update the README numbers from `bench/results.md`.
