# Embedded fonts

These subsets are compiled into the library with `include_bytes!`. They are rebuilt from
the original fonts by `tools/fonts/subset.py` (fontTools, in a local virtualenv). All three
are under the SIL Open Font License 1.1.

| File | Source | Licence | Glyphs | Bytes |
|---|---|---|---|---|
| `math.otf` ("Reel Math") | STIX Two Math 2.13 b171, The STIX Fonts Project Authors | SIL Open Font License 1.1, see `OFL-STIX-Two-Math.txt` | 1386 | 134,932 |
| `inter-regular.ttf` | Inter 4.1 Regular, The Inter Project Authors | SIL Open Font License 1.1, see `OFL-Inter.txt` | 514 | 53,136 |
| `inter-semibold.ttf` | Inter 4.1 SemiBold, The Inter Project Authors | SIL Open Font License 1.1, see `OFL-Inter.txt` | 514 | 53,988 |

What the subsets keep:

* **math.otf**: ASCII, Greek, math operators, arrows, delimiters, the mathematical
  alphanumeric blocks used by `\mathbf`, `\mathcal`, `\mathfrak`, `\mathbb`, and the
  OpenType `MATH` table (constants, italic corrections, accent attachment points, size
  variants and extensible pieces for growing delimiters, radicals and big operators).
  Hinting and layout tables are dropped. The name table keeps the copyright notice and
  the licence description and URL.
* **inter-*.ttf**: Latin, Latin-1, Latin Extended-A, Greek, common punctuation and a few
  symbols, with `kern`. Hinting is dropped.

## Licence texts

* `OFL-STIX-Two-Math.txt`: the `OFL.txt` file of STIX Two 2.13 b171, unmodified, from
  <https://github.com/stipub/stixfonts/blob/v2.13b171/OFL.txt>. It carries the STIX
  copyright line, the Reserved Font Name and the trademark notice.
* `OFL-Inter.txt`: the SIL Open Font License 1.1 with the Inter copyright line.

The npm package carries the same files in its `fonts/` folder, because the WebAssembly
module embeds these fonts.

## Reserved Font Name

The STIX Two licence declares the Reserved Font Name "TM Math", and "STIX Fonts" is a
trademark of The Institute of Electrical and Electronics Engineers, Inc. A subset is a
Modified Version under the OFL, which may not use a Reserved Font Name as its name, so
the subset is named "Reel Math" (family "Reel Math", PostScript name `ReelMath`) and
neither the Reserved Font Name nor the STIX name is used as its font name. The subset is
made by subsetting and renaming only; its glyphs, metrics and `MATH` table values are
those of STIX Two Math 2.13 b171.
