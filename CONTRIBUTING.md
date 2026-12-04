# Contributing

Thanks for helping. Bug reports with a small scene that shows the problem are the most
useful thing you can send; please include the output of `mathreel --version` and the
command you ran.

## Build and test

You need stable Rust (the manifest declares 1.82 as the minimum). For the WebAssembly build add the target once with
`rustup target add wasm32-unknown-unknown`; for the Node package you need Node 18 or
newer.

```sh
cargo build --release                 # target/release/mathreel
cargo test                            # unit and integration tests
cargo clippy --all-targets -- -D warnings
cargo fmt --check

cargo build --release -p mathreel-wasm --target wasm32-unknown-unknown
cd npm && npm run build && npm test   # Node API, command and packaging
```

`cargo test` renders every scene in `examples/` and fails if one has an error or a lint
warning, so a new example must be clean. It also checks that rendering twice gives the
same bytes.

## Making changes

* Keep the engine (`crates/mathreel`) pure Rust and free of I/O.
* Rendering must stay deterministic. Use the functions in `crate::m` for trigonometry,
  exponentials and logarithms, not the `f64` methods, so native and WebAssembly output
  match.
* Errors are part of the interface: give a line, a column and a hint that says how to
  fix the problem.
* Document new functions and options in `docs/guide.md`. If they belong in the short
  spec, keep `crates/mathreel/src/spec.txt` at 600 tokens or fewer.
* Look at what you changed: `mathreel preview` and `mathreel frame` make images you can
  check quickly. `python tools/render_examples.py` re-renders the README GIFs.
* Numbers in the README come from `python bench/bench.py`, which writes
  `bench/results.md`. Do not add numbers that the script does not measure.

## Fonts

The embedded fonts are subsets made by `tools/fonts/subset.py` (it downloads the
originals and needs `fonttools` in a virtual environment). Their licences are in
`crates/mathreel/fonts/`.

## Licence

By contributing you agree that your contribution is released under the Apache-2.0 licence of
this project.
