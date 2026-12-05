# Benchmark results

Measured by `bench/bench.py` with mathreel 0.1.0, rustc 1.99.0 (b940084d7 2026-09-28).
Machine: Intel(R) Core(TM) i9-10900K CPU @ 3.70GHz (20 hardware threads), Windows 11. Times are the median of 5 runs and include process start.
Rendering uses every core by default; the one-thread column sets `MATHREEL_THREADS=1`.

## Summary

| | |
|---|---|
| Native binary | 1.35 MB |
| WebAssembly module | 1.03 MB, 491 KB gzipped |
| `mathreel spec` | 595 tokens (cl100k_base) |
| 360p GIF of an example (median of the 10) | 0.71 s |
| 1080p frames, PNG encoded | 90 per second |

## Sizes

| Artifact | Size |
|---|---|
| Native binary (`target/release/mathreel`) | 1.35 MB (1,419,264 bytes) |
| WebAssembly module | 1.03 MB (1,081,921 bytes), 491 KB gzipped |
| Embedded font subsets (included above) | 236 KB |

## `mathreel spec`

1,891 characters, 595 tokens (cl100k_base), 598 tokens (o200k_base).

## Examples

GIF at 360p (640x360, 30 fps). `check` compiles the script and plans the timeline.

| Example | Length | Frames | check | GIF render | GIF render, 1 thread | GIF size | one 1080p PNG frame |
|---|---|---|---|---|---|---|---|
| binary_search | 11.8 s | 356 | 9 ms | 0.57 s | 2.19 s | 210 KB | 95 ms |
| bubble_sort | 13.7 s | 411 | 8 ms | 0.74 s | 1.85 s | 418 KB | 133 ms |
| derivative | 11.9 s | 358 | 13 ms | 0.77 s | 1.85 s | 347 KB | 134 ms |
| fourier | 12.3 s | 370 | 11 ms | 0.68 s | 3.56 s | 213 KB | 134 ms |
| matrix | 13.6 s | 410 | 9 ms | 0.90 s | 2.50 s | 1.12 MB | 144 ms |
| neural_network | 12.9 s | 389 | 17 ms | 0.74 s | 2.06 s | 300 KB | 149 ms |
| pythagoras | 12.7 s | 383 | 8 ms | 0.56 s | 1.32 s | 127 KB | 98 ms |
| quadratic | 22.7 s | 683 | 8 ms | 0.82 s | 2.06 s | 752 KB | 93 ms |
| riemann | 12.6 s | 379 | 9 ms | 0.63 s | 1.53 s | 326 KB | 150 ms |
| unit_circle | 10.3 s | 310 | 8 ms | 0.53 s | 1.11 s | 274 KB | 98 ms |

Full-HD frames: 358 PNG frames of `derivative` at 1920x1080 in 3.95 s (90.5 frames per second, including PNG encoding).
MP4 through ffmpeg: `derivative` at 1920x1080, 358 frames, 7.08 s, 448 KB.

## Determinism

Two renders of the same script are byte-identical: yes.
The WebAssembly build produces the same bytes as the native binary: yes.
