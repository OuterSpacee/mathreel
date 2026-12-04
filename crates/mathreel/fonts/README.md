# Embedded fonts

These subsets are compiled into the library with `include_bytes!`. They are rebuilt from
the original fonts by `tools/fonts/subset.py` (fontTools, in a local virtualenv).

| File | Source | Licence | Glyphs | Bytes |
|---|---|---|---|---|
| `math.otf` ("Reel Math") | Latin Modern Math 1.959, GUST e-foundry | GUST Font License (LPPL 1.3c), see `GUST-FONT-LICENSE.txt` and `LPPL-1.3c.txt` | 1551 | 200,060 |
| `inter-regular.ttf` | Inter 4.1 Regular, The Inter Project Authors | SIL Open Font License 1.1, see `OFL-Inter.txt` | 514 | 53,136 |
| `inter-semibold.ttf` | Inter 4.1 SemiBold, The Inter Project Authors | SIL Open Font License 1.1, see `OFL-Inter.txt` | 514 | 53,988 |

What the subsets keep:

* **math.otf**: ASCII, Greek, math operators, arrows, delimiters, the mathematical
  alphanumeric blocks used by `\mathbf`, `\mathcal`, `\mathfrak`, `\mathbb`, and the
  OpenType `MATH` table (constants, italic corrections, size variants and extensible
  pieces for growing delimiters, radicals and big operators). Hinting and layout tables
  are dropped. The GUST Font License asks (but does not require) that modified versions
  are renamed, so the subset is named "Reel Math".
* **inter-*.ttf**: Latin, Latin-1, Latin Extended-A, Greek, common punctuation and a few
  symbols, with `kern`. Hinting is dropped.

## Licence texts

* `GUST-FONT-LICENSE.txt`: the GUST Font License notice that Latin Modern Math is
  released under. It places the fonts under the LaTeX Project Public License, version
  1.3c or later, and adds the renaming request described above.
* `LPPL-1.3c.txt`: the full text of the LaTeX Project Public License 1.3c that the GUST
  notice refers to, unmodified, from <https://www.latex-project.org/lppl/lppl-1-3c.txt>.
* `OFL-Inter.txt`: the SIL Open Font License 1.1 with the Inter copyright line.

The npm package carries the same three files in its `fonts/` folder, because the
WebAssembly module embeds these fonts.

## Manifest (GUST Font License)

The Work: `math.otf`, derived from `latinmodern-math.otf` (Latin Modern Math, version
1.959) by subsetting only. Renamed family: "Reel Math".
