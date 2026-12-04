---
name: mathreel
description: Make math explainer animations (GIF, MP4, APNG, SVG, HTML) from a short scene script with TeX math, plots, graphs, matrices and morphs. Use when asked to animate or visualise a math idea, an equation derivation, a function, a proof, an algorithm or a data structure.
---

# mathreel

`mathreel` turns a scene script into an animation. It needs nothing else installed;
MP4 output also needs `ffmpeg` on PATH.

## Workflow

1. Read the language once: `mathreel spec` (about 600 tokens). The full guide is
   `docs/guide.md` in the repository.
2. Write the scene to a `.reel` file. Keep it short: build objects, then animate them.
3. Check it: `mathreel lint scene.reel --json`. Fix every error (each has a line, a
   column and a hint) and every warning (overlapping, off-frame, small or brief text).
4. Look at it: `mathreel preview scene.reel -o sheet.png` makes a contact sheet of the
   key moments; open the image and check it as a viewer would. `mathreel inspect
   scene.reel --at 3.5` lists what is on screen at a time, with positions.
5. Render: `mathreel render scene.reel -o out.gif` (or `.mp4`, `.png` for APNG with
   `--format apng`, `.svg`, `.html`, or `--format frames -o dir`).

With the MCP server (`mathreel mcp`) the same steps are the tools `spec`, `lint`,
`preview`, `inspect` and `render`.

## Writing good scenes

* The origin is the middle of the frame and its short side is 8 units: 16:9 is 14.2
  by 8, 9:16 is 8 by 14.2. In 16:9 keep content within x in [-6.5, 6.5] and y in
  [-3.6, 3.6].
* Objects are hidden until an animation shows them. A bare animation line plays it;
  `play(a, b)` plays together; `wait(1)` pauses.
* Use `value()` trackers for anything that changes continuously: objects whose
  arguments read a tracker follow it every frame. Animate the tracker with `set(k, v)`.
* Place labels relative to objects (`below=obj`, `right_of=obj`, `anchor="left"`) so
  they stay clear and follow motion.
* Text sizes are pixels at 1080p: titles 56 to 72, labels 40 to 56. Under 20 is flagged.
* `morph(a, b)` between two `tex()` formulas moves shared symbols into place, which is
  the clearest way to show algebra steps.
* Strings are raw, so write TeX with single backslashes: `tex("\frac{a}{b}")`.

## Example

```
scene(aspect="16:9")
ax = axes(x_range=(-3, 3, 1), y_range=(-1, 5, 1), width=7, height=5)
graph_f = plot(ax, x => x^2, color=blue)
k = value(-2)
d = dot(ax.c2p(k, k^2), color=yellow)
label = tex("f(x) = x^2", size=56, edge="top_right", color=blue)
play(create(ax), write(label))
create(graph_f)
fade_in(d)
set(k, 2, duration=3)
wait(1)
```
