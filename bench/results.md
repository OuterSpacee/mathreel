# Benchmark results

Measured by `bench/bench.py` with mathreel 0.1.0, rustc 1.99.0 (b940084d7 2026-09-28).
Machine: Intel(R) Core(TM) i9-10900K CPU @ 3.70GHz (20 hardware threads), Windows 11. Times are the median of 5 runs and include process start.
Rendering uses every core by default; the one-thread column sets `MATHREEL_THREADS=1`.

## Summary

| | |
|---|---|
| Native binary | 1.41 MB |
| WebAssembly module | 1.09 MB, 507 KB gzipped |
| `mathreel spec` | 595 tokens (cl100k_base) |
| 360p GIF of an example (median of the 10) | 0.78 s |
| 1080p frames, PNG encoded | 84 per second |

## Sizes

| Artifact | Size |
|---|---|
| Native binary (`target/release/mathreel`) | 1.41 MB (1,482,752 bytes) |
| WebAssembly module | 1.09 MB (1,145,208 bytes), 507 KB gzipped |
| Embedded font subsets (included above) | 300 KB |

## `mathreel spec`

1,891 characters, 595 tokens (cl100k_base), 598 tokens (o200k_base).

## Examples

GIF at 360p (640x360, 30 fps). `check` compiles the script and plans the timeline.

| Example | Length | Frames | check | GIF render | GIF render, 1 thread | GIF size | one 1080p PNG frame |
|---|---|---|---|---|---|---|---|
| binary_search | 11.8 s | 356 | 10 ms | 0.96 s | 2.26 s | 207 KB | 131 ms |
| bubble_sort | 13.7 s | 411 | 14 ms | 0.86 s | 1.70 s | 424 KB | 92 ms |
| derivative | 11.9 s | 358 | 8 ms | 0.78 s | 1.66 s | 340 KB | 143 ms |
| fourier | 12.3 s | 370 | 12 ms | 0.77 s | 3.25 s | 213 KB | 130 ms |
| matrix | 13.6 s | 410 | 9 ms | 1.00 s | 2.07 s | 1.15 MB | 121 ms |
| neural_network | 12.9 s | 389 | 10 ms | 0.78 s | 1.82 s | 298 KB | 146 ms |
| pythagoras | 12.7 s | 383 | 9 ms | 0.70 s | 1.74 s | 125 KB | 102 ms |
| quadratic | 22.7 s | 683 | 10 ms | 1.11 s | 2.29 s | 728 KB | 87 ms |
| riemann | 12.6 s | 379 | 7 ms | 0.62 s | 1.42 s | 327 KB | 114 ms |
| unit_circle | 10.3 s | 310 | 7 ms | 0.53 s | 1.08 s | 272 KB | 98 ms |

Full-HD frames: 358 PNG frames of `derivative` at 1920x1080 in 4.25 s (84.2 frames per second, including PNG encoding).
MP4 through ffmpeg: `derivative` at 1920x1080, 358 frames, 5.25 s, 451 KB.

## Determinism

Two renders of the same script are byte-identical: yes.
The WebAssembly build produces the same bytes as the native binary: yes.
