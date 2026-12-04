# Scene language guide

A scene is a plain text file (`.reel` by convention). It builds objects, then plays
animations one after another. This guide covers everything the language does; the
one-page summary is `mathreel spec`.

```
# comments start with #
scene(aspect="16:9", theme="dark")      # optional, must come first

c = circle(1.5, color=teal, fill=blue)
eq = tex("e^{i\pi} + 1 = 0", size=72, below=c)

create(c)                                # a bare animation plays it
write(eq)
play(rotate(c, 90), indicate(eq))        # together
wait(1)
```

## The frame

The origin is the centre of the frame and y points up. The short side of the frame is
8 units: 16:9 is 14.22 by 8, 1:1 is 8 by 8 and 9:16 is 8 wide and 14.22 tall. Stroke widths and
font sizes are in pixels at 1080p, so they look the same at every output resolution.

## Values

| Kind | Examples |
|---|---|
| number | `3`, `-0.25`, `1e3`, `pi`, `tau`, `e`, `inf` |
| boolean | `true`, `false` |
| string | `"text"`, `"""several lines"""` |
| point | `(1, 2)`, `p.x`, `p.y`, `up`, `down`, `left`, `right`, `ul`, `ur`, `dl`, `dr`, `origin` |
| list | `[1, 2, 3]`, `xs[0]`, `xs[-1]`, `len(xs)` |
| colour | `blue`, `"#ff8800"`, `rgb(255, 136, 0)`, `mix(red, blue, 0.3)` |
| object | anything a shape, text or math function returns |
| function | `fn f(x) { ... }`, `x => x^2`, `(a, b) => a + b` |
| value tracker | `k = value(0)` |
| animation | what `create(c)`, `move(c, ...)` and the others return |

Strings are raw: a backslash is kept as typed, so TeX needs no doubling
(`tex("\frac{a}{b}")`). Only `\"` is special, for a quote inside a string.

Operators: `+ - * / %`, `^` or `**` for powers, `== != < <= > >=`, `and or not`.
Points add, subtract and scale (`(1, 2) * 3`); strings join with `+`. Ranges `a..b`
count from `a` up to `b - 1`.

## Statements

```
x = 1                       # assignment
fn area(w, h=1) {           # functions, with default arguments
  return w * h
}
def double(x) = 2 * x       # one-line form; def and fn are the same
sq = x => x * x             # lambda
for i in 0..5 { ... }       # loops over a range or a list
if x > 2 { ... } else { ... }
par { ... }                 # every animation inside starts at the same time
seq { ... }                 # one after another (the default; useful inside par)
```

One statement per line, or several separated by `;`. A loop that runs more than five
million steps, or recursion deeper than 200 calls, stops with an error.

## Objects

Every object is hidden until an animation shows it (`create`, `write`, `fade_in`,
`grow`, `show`, ...). The variable name becomes the object's name in `inspect` and
`lint` output.

### Shapes

| Function | Notes |
|---|---|
| `circle(r)` | |
| `dot(at, r=0.08)` | a filled dot |
| `ellipse(w, h)` | |
| `rect(w, h, radius=0)` | `radius` rounds the corners |
| `square(side)` | |
| `polygon(points)` | closed |
| `regular_polygon(n=6, r=1, start_angle=90)` | |
| `line(a, b)`, `arrow(a, b)`, `double_arrow(a, b)` | `tip=` sets the tip size |
| `vector(v, from=origin)` | an arrow from `from` to `from + v` |
| `arc(r, start=0, end=90, center=origin)` | angles in degrees |
| `sector(r, start=, end=, inner=0)` | a filled wedge or ring segment |
| `curve(points, smooth=true, closed=false)` | a smooth curve through the points |
| `brace(obj, dir=down, label="...")` | or `brace(a, b)` between two points |
| `angle(a, vertex, b, r=0.5, label="...", right=false)` | marks the angle at `vertex` |

Style options (shapes, and most other objects):

| Option | Meaning |
|---|---|
| `color=` | stroke colour (text and TeX: fill colour) |
| `width=` | stroke width, px at 1080p (default 4) |
| `fill=` | `true` (the stroke colour), a colour, or a list of colours for a gradient |
| `fill_opacity=` | default 1 when `fill` is given |
| `gradient_dir=` | direction of a list fill, a point such as `right` or `(1, 1)` |
| `stroke=false` | no outline |
| `dash=true` | dashed outline (or `dash=[on, off]` in units) |
| `opacity=` | whole object |
| `rotate=` | degrees, about the object's centre |
| `scale=` | |
| `z=` | drawing order (higher is in front; default 0, then creation order) |
| `fixed=true` | ignore the camera (titles, panels) |

### Text and math

| Function | Notes |
|---|---|
| `text(s, size=40, font="sans", align="center", line_height=1.2)` | fonts: `sans`, `bold`, `serif`, `italic`, `serif-bold` |
| `tex(s, size=48, display=true)` | TeX math, see below |
| `number(x, digits=2, size=48, prefix="", unit="")` | a typeset number; follows trackers |

Sizes are pixels at 1080p. `lint` warns about text under 20 px.

### Placement

| Option | Meaning |
|---|---|
| `at=(x, y)` | centre position |
| `anchor="left"` | with `at=`: put that edge (`left`, `right`, `top`, `bottom`, or a pair like `top_left`) at `at` |
| `below=obj`, `above=obj`, `left_of=obj`, `right_of=obj` | next to another object (or a point) |
| `buff=0.25` | gap for the options above and for `edge=` |
| `edge="top_left"` | against a frame edge: `top`, `bottom`, `left`, `right` or a pair |
| `shift=(dx, dy)` | extra offset after everything else |

An object placed next to another one follows it when that one moves. So does any object
whose arguments read another object's position (`at=c.top + (0, 0.3)`).

### Reading positions

`obj.center`, `.x`, `.y`, `.top`, `.bottom`, `.left`, `.right`, `.ul`, `.ur`, `.dl`,
`.dr`, `.width`, `.height`; `.start` and `.end` for lines, arrows and vectors; `.value`
for a tracker. Parts of a group: `g[i]`, `len(g)`.

### Groups

`group(a, b, c, arrange="right", buff=0.25)` treats several objects as one. `arrange`
(`right`, `left`, `up`, `down`) lines them up; leave it out to keep their positions.
Animating a group animates its members. `copy(obj, at=...)` duplicates an object.

### Math objects

| Function | Notes |
|---|---|
| `axes(x_range=(a, b, step), y_range=(a, b, step), width=10, height=6)` | options: `numbers=true`, `number_size=34`, `tips=true`, `grid=false`, `x_label=`, `y_label=`, `label_size=` |
| `number_line(x_range=(a, b, step), length=)` | |
| `plane(x_range=(-8, 8, 1), y_range=(-5, 5, 1))` | a grid without numbers; one frame unit per coordinate unit unless `width=`/`height=` are given |
| `plot(ax, f, x_range=, samples=)` | `f` is a function of x; clipped to the axes' y range |
| `parametric(f, t_range=(0, 1), ax=)` | `f` returns a point; in frame units unless `ax=` is given |
| `area(ax, f, x_range=, g=)` | area under `f`, or between `f` and `g` |
| `riemann(ax, f, x_range=, n=8, method="left", colors=[...])` | `method`: `left`, `right`, `mid` |
| `tangent(ax, f, x, length=4)` | tangent line at x |
| `vector_field(f, x_range=, y_range=, length=)` | `f` takes `(x, y)` and returns a vector; coloured by magnitude |
| `bar_chart(values, labels=[...], max=, width=9, height=5, colors=[...], numbers=false)` | a group of bars; `bc[i]` is a bar |
| `graph(n or names, edges=[(0, 1), ...], layout="circle", directed=false)` | layouts: `circle`, `tree`, `line`, or `positions=[...]`; `labels=` is `true`, `false` or a list of names |
| `tree(...)` | `graph` with `layout="tree"` and `root=0` |
| `table(rows, tex=false, size=, pad=, line_color=)` | `rows` is a list of lists |

Methods: `ax.c2p(x, y)` turns axes coordinates into a frame point (`n2p(x)` for number
lines) and `ax.p2c(point)` goes back. `g.node(i)` and `g.edge(k)` return the parts of a
graph, `t.cell(row, col)` a table cell, `obj.get(i)` any part.

## Animations

A bare animation statement plays it; the next one starts when it ends.

| Animation | Notes |
|---|---|
| `create(obj)` | draws the outline, then fills |
| `write(obj)` | text and TeX: glyph by glyph |
| `uncreate(obj)` | reverse of create |
| `fade_in(obj, shift=, scale=)`, `fade_out(obj, shift=, scale=)` | |
| `grow(obj, from=point)`, `shrink(obj, to=point)` | |
| `show(obj)`, `hide(obj)` | instant |
| `move(obj, (x, y))` or `move(obj, by=(dx, dy))`; `shift(obj, (dx, dy))` | |
| `rotate(obj, degrees)`, `scale(obj, k)` | about the centre |
| `recolor(obj, color)` | |
| `indicate(obj, color=, scale=1.2)` | a brief pulse |
| `circumscribe(obj, color=)` | draws a box around it |
| `highlight(obj, color=)` | a marker sweep behind it |
| `flash(obj, color=)` | lines bursting outwards |
| `morph(a, b)` | turns `a` into `b`; TeX glyphs that appear in both slide into place, the rest fade |
| `apply_matrix(obj, [[a, b], [c, d]])` | a linear map about the origin |
| `camera(center=(x, y), zoom=2)` | pans and zooms everything that is not `fixed` |
| `set(k, v)` | moves a value tracker |
| `wait(seconds)` | |

Every animation takes `duration=`, `ease=`, `delay=` and `lag=`. Default durations:
1 s; `write` 1 to 2.5 s depending on length; `fade_*` 0.8 s; `indicate` and `flash`
0.9 s; `morph` 1.2 s; `highlight` and `camera` 1.5 s; `show` and `hide` 0.

`play(a, b, ...)` runs animations together; with `lag=0.2` each starts 0.2 s after the
previous one. `lag=` on an animation of a group staggers its members. Easings:
`smooth` (default), `linear`, `in`, `out`, `in_out`, `back`, `elastic`, `bounce`,
`there_and_back`.

## Value trackers and dynamic objects

```
x0 = value(-2)
dot1 = dot((x0, f(x0)))                         # re-evaluated every frame
slope = number(df(x0), digits=2, right_of=label)
set(x0, 2, duration=3)
```

A call whose arguments read a tracker (or another object's position) is re-evaluated
on every frame, so the object follows. `riemann(ax, f, n=k)` with a tracker `k`
re-slices as `k` changes. Groups follow too: `bar_chart([a, b, c])` with trackers
redraws its bars (and their numbers) every frame, and a function that returns a
`group(...)` built from a tracker does the same. The parts stay separate objects, so
`indicate(chart[0])` still works. The placement made when the group was created (`at=`,
`arrange=`) is kept as it was: a part that grows stays centred where it was put, and the
group is not re-arranged around it.

`apply_matrix` moves an arrow's start and end with the plane but draws its head in its
usual shape along the new direction, so heads do not shear.

## Scene settings

`scene(aspect="16:9" | "1:1" | "9:16", theme="dark" | "light", fps=30, background=colour)`
must be the first statement. The command-line options `--aspect`, `--theme` and
`--fps` override it.

Colours: `blue teal green yellow gold orange red pink purple brown gray` follow the
theme (each has a dark and a light variant), plus `white black fg bg muted none` and
`"#rrggbb"` or `"#rrggbbaa"`.

## Built-in functions

Math: `sin cos tan asin acos atan atan2 sinh cosh tanh sqrt abs exp ln log log10 log2
floor ceil round min max clamp lerp sign mod factorial choose random`. Angles for the
trigonometric functions are radians; `polar(r, degrees)`, `rotate()` and `arc()` use
degrees. `random(seed)` is a deterministic number in [0, 1).

Points, colours, lists and strings: `point polar dist angle_of rotated norm midpoint rgb
mix len range reverse sum append swap str fmt`. `range(n)` or `range(a, b, step)`;
`append(list, x)` and `swap(list, i, j)` return new lists; `fmt(x, digits)` formats a
number.

## TeX

`tex()` typesets a large subset of LaTeX math with the Latin Modern Math font and the
TeX layout rules (the OpenType MATH table drives sizes, spacing and delimiters).

* Structure: `^ _ \frac \dfrac \tfrac \cfrac \binom \dbinom \tbinom \sqrt \sqrt[n]`,
  `\left \middle \right` (any delimiter, or `.`), `\big \Big \bigg \Bigg` and their
  `l/r/m` forms, `\overline \underline \overbrace \underbrace` (with `^`/`_` labels),
  `\overset \underset \stackrel \boxed \cancel \bcancel \xcancel \phantom \hphantom
  \vphantom \xrightarrow \xleftarrow \not \pmod \bmod \limits \nolimits \displaystyle
  \textstyle \scriptstyle`.
* Environments: `matrix pmatrix bmatrix Bmatrix vmatrix Vmatrix smallmatrix cases
  aligned align gathered gather split array equation` (with `*` forms), `&` and `\\`,
  `\hline`, column specs `l c r |` for `array`. Top-level `\\` and `&` make an aligned block.
* Symbols: 228 symbol commands: Greek letters and variants, binary operators, relations, arrows and
  delimiters (`\leq \approx \in \subseteq \to \Rightarrow \mapsto \infty \partial \nabla`
  ...), large operators (`\sum \prod \int \iint \iiint \oint \bigcup \bigoplus` ...),
  39 operator names (`\sin \log \lim \max \det \gcd` ... and `\operatorname{name}`).
* Accents: `\hat \widehat \tilde \widetilde \bar \vec \dot \ddot \check \breve \acute
  \grave \mathring \overrightarrow \overleftarrow`.
* Fonts: `\mathrm \mathbf \mathit \mathbb \mathcal \mathscr \mathfrak \mathsf
  \boldsymbol \bm \text \textbf \textit \textrm \mbox`.
* Spacing: `\, \: \; \! \quad \qquad \  \hspace{1em}`.
* Colour: `\color{red}{...}`, `{\color{red} ...}`, `\textcolor{red}{...}`, with the
  scene's colour names or hex values.

An unknown command is an error that names it, gives its position and suggests the
closest known command:

```
error: in TeX at character 5: unknown TeX command \fracc (near "\fracc{1}{2}") (line 2, column 14)
 2 | t = tex("a + \fracc{1}{2}")
   |              ^
hint: did you mean \frac?
```

## Errors and lint

Every error has a line, a column, a cause and usually a hint; `--json` returns them as
`{"ok": false, "error": {"line", "column", "message", "hint"}}`.

`mathreel lint` compiles the scene and checks the result:

| Code | Level | Finds |
|---|---|---|
| `off-frame` | warning | a solid object partly outside the frame |
| `overlap` | warning | two texts covering each other |
| `small-text` | warning | text under 20 px at 1080p |
| `brief-text` | warning | text on screen for less than 0.8 s |
| `empty` | warning | a scene with nothing in it |
| `never-shown` | info | an object that is never made visible |
