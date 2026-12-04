# mathreel

Math explainer animations from a short script. One small binary turns a scene file
into a GIF, APNG, PNG frames, an animated SVG or HTML player, or an MP4, with TeX-style
math typesetting built in. No Python, LaTeX, Cairo or FFmpeg needed (MP4 output uses
FFmpeg if you have it). It is written for AI agents as much as for people: the whole
language fits in a 600-token spec, errors point at a line and column with a fix, and
agents can check their work with `lint`, `inspect` and contact-sheet previews.

<table>
<tr>
<td><img src="docs/gifs/pythagoras.gif" alt="Pythagorean theorem"><br><sub><a href="examples/pythagoras.reel">pythagoras.reel</a></sub></td>
<td><img src="docs/gifs/derivative.gif" alt="Derivative as the slope of a tangent"><br><sub><a href="examples/derivative.reel">derivative.reel</a></sub></td>
</tr>
<tr>
<td><img src="docs/gifs/riemann.gif" alt="Riemann sums"><br><sub><a href="examples/riemann.reel">riemann.reel</a></sub></td>
<td><img src="docs/gifs/fourier.gif" alt="Fourier series of a square wave"><br><sub><a href="examples/fourier.reel">fourier.reel</a></sub></td>
</tr>
<tr>
<td><img src="docs/gifs/unit_circle.gif" alt="Sine traced from the unit circle"><br><sub><a href="examples/unit_circle.reel">unit_circle.reel</a></sub></td>
<td><img src="docs/gifs/matrix.gif" alt="A shear, then a quarter turn, and their product"><br><sub><a href="examples/matrix.reel">matrix.reel</a></sub></td>
</tr>
<tr>
<td><img src="docs/gifs/quadratic.gif" alt="Quadratic formula by completing the square"><br><sub><a href="examples/quadratic.reel">quadratic.reel</a></sub></td>
<td><img src="docs/gifs/neural_network.gif" alt="Forward pass through a neural network"><br><sub><a href="examples/neural_network.reel">neural_network.reel</a></sub></td>
</tr>
<tr>
<td><img src="docs/gifs/bubble_sort.gif" alt="Bubble sort"><br><sub><a href="examples/bubble_sort.reel">bubble_sort.reel</a></sub></td>
<td><img src="docs/gifs/binary_search.gif" alt="Binary search"><br><sub><a href="examples/binary_search.reel">binary_search.reel</a></sub></td>
</tr>
</table>

Each GIF above is the unedited output of `mathreel render examples/<name>.reel --res 360`.

## Measured

| | |
|---|---|
| Native binary | 1.41 MB |
| WebAssembly module | 1.09 MB, 507 KB gzipped |
| `mathreel spec` (the whole language) | 595 tokens (cl100k_base) |
| 360p GIF of an example (median of the 10) | 0.78 s |
| 1080p frames, PNG encoded | 84 per second |

Measured on an Intel Core i9-10900K with Windows 11; reproduce with
`python bench/bench.py` after a release build ([more measurements](#more-measurements)).

## A scene

```
# The derivative as the slope of the tangent line
f = x => 0.15*x^3 - 0.9*x + 0.5
df = x => 0.45*x^2 - 0.9

ax = axes(x_range=(-4, 4, 1), y_range=(-3, 3, 1), width=8, height=6, at=(-2.6, -0.2), x_label="x", y_label="y")
curve = plot(ax, f, color=blue)
title = tex("f(x) = 0.15x^3 - 0.9x + 0.5", size=56, edge="top_right", color=blue)

x0 = value(-3)                                   # a value tracker
p = dot(ax.c2p(x0, f(x0)), color=yellow, r=0.09) # follows x0
t = tangent(ax, f, x0, length=3.2, color=yellow)
slope = number(df(x0), digits=2, size=56, color=yellow, at=(4.3, 0.2))
label = tex("f'(x) =", size=56, left_of=slope, buff=0.2)

play(create(ax), write(title), duration=1.5)
create(curve, duration=1.5)
play(grow(p), create(t), write(label), write(slope))
set(x0, 3, duration=4)
set(x0, 1.34, duration=2)
indicate(slope, scale=1.3)
```

```sh
mathreel render derivative.reel              # derivative.gif
mathreel render derivative.reel -o d.mp4     # 1080p MP4 through ffmpeg
mathreel preview derivative.reel             # contact sheet of the key moments
```

The language has variables, math expressions, functions, lambdas, loops and
conditionals; objects follow value trackers and each other; animations run in sequence,
in `play(...)` or `par { }` blocks, with easing, delays and staggering. The
[guide](docs/guide.md) covers all of it, and `mathreel spec` prints the short version.

## What is in the box

* **Rendering**: an exact-area anti-aliased rasterizer, strokes with joins and dashes,
  linear and radial gradients, opacity, z-order, a 2D camera. Dark and light themes;
  16:9, 1:1 and 9:16 frames.
* **Math typesetting**: a TeX subset laid out with the TeX rules and the OpenType MATH
  table of Latin Modern Math: fractions, scripts, roots, big operators with limits,
  growing delimiters, matrices, `cases`, aligned equations, arrays with rules, accents,
  braces, colour. Unknown commands are errors that name the command and its position.
* **Animation**: create, write, fade, grow, move, rotate, scale, recolor, indicate,
  circumscribe, highlight, flash, morph (TeX glyphs move to their new places), apply a
  matrix, camera pan and zoom, value trackers.
* **Math objects**: axes, number lines, planes, function plots, parametric curves,
  areas, Riemann rectangles, tangent lines, vector fields, bar charts, graphs and
  trees, tables, braces and angle marks.
* **Output**: GIF (palette built for vector graphics, changed regions only), APNG,
  numbered PNG frames, a self-contained animated SVG, a self-contained HTML player with
  a scrubber, and MP4 when `ffmpeg` is on PATH. Rendering is deterministic: the same
  script gives byte-identical files. Floating-point math avoids the platform C library,
  so the WebAssembly build produces the same bytes as the native one.

## Install

Nothing is published to a package registry yet. Build from source with stable Rust
(developed with 1.99; the manifest declares 1.82 as the minimum, which the CI workflow
checks):

```sh
git clone https://github.com/OuterSpacee/mathreel
cd mathreel
cargo install --path crates/mathreel-cli     # or: cargo build --release
```

The Node package (`npm/`) wraps the WebAssembly build and needs no compiler on the
machine that uses it:

```sh
cargo build --release -p mathreel-wasm --target wasm32-unknown-unknown
cd npm && npm run build && npm pack           # mathreel-0.1.0.tgz
npm install ./mathreel-0.1.0.tgz              # in your project; gives the same mathreel command
```

## Commands

```
mathreel render <script> [-o out.gif] [--format gif|apng|png|frames|svg|html|mp4]
                         [--res N] [--fps N] [--theme dark|light] [--aspect 16:9|1:1|9:16]
mathreel frame <script> --at <seconds> [-o out.png]     one frame
mathreel preview <script> [-o sheet.png]                contact sheet of the key moments
mathreel inspect <script> --at <seconds>                what is on screen, where
mathreel lint <script>                                  layout and readability problems
mathreel check <script>                                 compile only
mathreel tex "<formula>" [-o out.png]                   a single formula as PNG
mathreel spec                                           the language in about 600 tokens
mathreel mcp                                            MCP server on stdio
```

`<script>` can be `-` for stdin, and `--json` gives machine-readable output for every
command. Exit codes: 0 ok, 1 script error or lint warnings, 2 usage error, 3 file or
encoder error. `--res` is the short side in pixels (GIF 360, APNG 480, others 1080 by
default). Rendering uses every CPU core; `MATHREEL_THREADS=1` limits it to one.

## For agents

* `mathreel spec` prints the whole language in 595 tokens (cl100k_base).
* Errors carry a line, a column, a cause and a fix hint:

  ```
  scene.reel: error: unknown function 'fadein' (line 3, column 6)
   3 | play(fadein(c))
     |      ^
  hint: did you mean 'fade_in'?
  ```

* `lint` finds text that overlaps, runs off the frame, is too small or too brief.
* `inspect --at 4.5` lists every visible object with its position, size, colour and
  text; `preview` returns a labelled contact sheet so a model can look at the result.
* `mathreel mcp` is a Model Context Protocol server over stdio with five tools: `spec`,
  `render`, `preview` (returns an image), `inspect` and `lint`. For example:

  ```json
  { "mcpServers": { "mathreel": { "command": "mathreel", "args": ["mcp"] } } }
  ```

* [SKILL.md](SKILL.md) is a ready-made skill file, [llms.txt](llms.txt) an index for
  language models, and [AGENTS.md](AGENTS.md) the guide for agents working on this
  repository.

## More measurements

On an Intel Core i9-10900K (20 hardware threads) with Windows 11 and Rust 1.99, measured
by [`bench/bench.py`](bench/bench.py) (times are medians of five runs and include
process start; they move by tens of percent on a busy machine). The full table is in
[bench/results.md](bench/results.md).

| | |
|---|---|
| Native binary | 1.41 MB (1,482,752 bytes) |
| WebAssembly module | 1.09 MB (507 KB gzipped) |
| Embedded fonts (part of both) | 300 KB |
| `mathreel spec` | 595 tokens (cl100k_base), 598 (o200k_base) |
| Compile a scene (`check`, including process start) | 7 to 14 ms |
| Render the 10 examples to 360p GIF | 0.53 to 1.11 s each (1.08 to 3.25 s on one thread) |
| GIF sizes of the examples | 125 KB to 1.15 MB |
| 1080p frames, PNG encoded (`derivative`, 358 frames) | 4.25 s, 84 frames per second |
| 1080p MP4 through ffmpeg (same scene) | 5.25 s |
| Same bytes on every run, and native = WebAssembly | yes |

## What it does not do yet

* No 3D scenes, no audio, and no built-in video encoder: MP4 needs `ffmpeg` on PATH.
* TeX is a subset. No `\newcommand` or other macros, no packages, no `\substack`,
  `\genfrac`, `\sideset` or `tikz`, no paragraphs of text mode. Text outside `tex()`
  covers Latin and Greek only (no CJK, emoji or right-to-left scripts) and does not
  wrap by itself.
* No image or SVG import.
* `morph` matches TeX glyphs by identity. Between other objects it pairs parts in order
  and fades the parts left over, so very different shapes can look like a cross-fade.
* The SVG and HTML outputs store every frame's drawing (shared shapes are stored once),
  so they grow with the length of the scene; GIF or MP4 suit long scenes better.
* The GitHub Actions workflow is written for Linux, macOS and Windows, but so far the
  project has only been built and tested on Windows.

## Fonts

The binary embeds subsets of Latin Modern Math (GUST Font License, which is the LaTeX
Project Public License 1.3c plus a request to rename modified versions, so the subset is
called "Reel Math") and Inter Regular and SemiBold (SIL Open Font License 1.1). Details
and the full licence texts, including LPPL 1.3c, are in
[crates/mathreel/fonts](crates/mathreel/fonts/README.md).

## Repository

| Path | |
|---|---|
| `crates/mathreel` | the engine: language, layout, TeX, rasterizer, encoders (no I/O) |
| `crates/mathreel-cli` | the `mathreel` command and the MCP server |
| `crates/mathreel-wasm` | WebAssembly build with a plain C ABI |
| `npm/` | Node package: API, command and MCP server on the WebAssembly build |
| `examples/` | the scenes shown above |
| `bench/` | the script that measures every number in this README |
| `tools/` | font subsetting and example rendering |

See [CONTRIBUTING.md](CONTRIBUTING.md) to build and test.

## Licence

Apache-2.0. See [LICENSE](LICENSE). Copies you pass on, changed or not, keep the [NOTICE](NOTICE) file,
which names the author and the two embedded fonts.
