"""Builds the font subsets embedded in the binary.

Usage (from the repository root):

    python -m venv .venv
    .venv/Scripts/python -m pip install fonttools      # or .venv/bin/python
    .venv/Scripts/python tools/fonts/subset.py

Source fonts are downloaded into tools/fonts/src/ (gitignored) if missing:

  * STIX Two Math 2.13 b171 (SIL Open Font License 1.1), from the font project's
    repository at the release tag
      https://github.com/stipub/stixfonts/tree/v2.13b171/fonts/static_otf
  * Inter 4.1 Regular and SemiBold (SIL Open Font License 1.1)
      https://github.com/rsms/inter/releases/download/v4.1/Inter-4.1.zip

Outputs go to crates/mathreel/fonts/. The math subset is a Modified Version under the
OFL, so it gets its own name ("Reel Math"); it does not use the font's Reserved Font
Name ("TM Math") or the STIX trademark as its name.
"""

import io
import os
import sys
import urllib.request
import zipfile

from fontTools import subset
from fontTools.ttLib import TTFont

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
SRC = os.path.join(ROOT, "tools", "fonts", "src")
OUT = os.path.join(ROOT, "crates", "mathreel", "fonts")

STIX_URL = "https://raw.githubusercontent.com/stipub/stixfonts/v2.13b171/fonts/static_otf/STIXTwoMath-Regular.otf"
INTER_URL = "https://github.com/rsms/inter/releases/download/v4.1/Inter-4.1.zip"


def fetch():
    os.makedirs(SRC, exist_ok=True)
    stix = os.path.join(SRC, "STIXTwoMath-Regular.otf")
    if not os.path.exists(stix):
        print("downloading", STIX_URL)
        urllib.request.urlretrieve(STIX_URL, stix)
    reg = os.path.join(SRC, "Inter-Regular.ttf")
    if not os.path.exists(reg):
        print("downloading", INTER_URL)
        data = urllib.request.urlopen(INTER_URL).read()
        with zipfile.ZipFile(io.BytesIO(data)) as z:
            for name in ("Inter-Regular.ttf", "Inter-SemiBold.ttf"):
                with open(os.path.join(SRC, name), "wb") as f:
                    f.write(z.read("extras/ttf/" + name))


def ranges(*pairs):
    out = set()
    for p in pairs:
        if isinstance(p, int):
            out.add(p)
        else:
            out.update(range(p[0], p[1] + 1))
    return out


MATH_CODEPOINTS = ranges(
    (0x20, 0x7E),
    0xA0, 0xAC, 0xB1, 0xB7, 0xD7, 0xF7, 0x131, 0x237,
    (0x391, 0x3A9), (0x3B1, 0x3C9), 0x3D1, 0x3D5, 0x3D6, 0x3F0, 0x3F1, 0x3F5,
    (0x300, 0x30C), 0x20D6, 0x20D7, 0x20E1,
    (0x2010, 0x2016), (0x2020, 0x2022), 0x2026, (0x2032, 0x2037), 0x2057,
    0x210B, 0x210C, 0x210E, 0x210F, 0x2110, 0x2111, 0x2112, 0x2113, 0x2115, 0x2118, 0x2119,
    0x211A, 0x211B, 0x211C, 0x211D, 0x2124, 0x2127, 0x2128, 0x212C, 0x212D, 0x212F,
    0x2130, 0x2131, 0x2133, 0x2134, 0x2135, 0x2102, 0x2107, 0x210D,
    (0x2190, 0x21FF),
    (0x2200, 0x22FF),
    (0x2308, 0x230B), 0x2322, 0x2323, (0x23B4, 0x23B5), (0x23DC, 0x23E1),
    0x25A1, 0x25B3, 0x25B7, 0x25C1, 0x25CB, 0x25CF, 0x2605,
    (0x27E6, 0x27EF), (0x27F5, 0x27FF),
    (0x2A00, 0x2A06), 0x2A0C, (0x2A7D, 0x2A7E), (0x2A95, 0x2A96), (0x2AAF, 0x2AB0),
    # Mathematical alphanumeric symbols: bold, italic, script, fraktur, double-struck,
    # bold and italic Greek, bold and double-struck digits.
    (0x1D400, 0x1D467), (0x1D49C, 0x1D4CF), (0x1D504, 0x1D56B),
    (0x1D6A4, 0x1D6A5), (0x1D6A8, 0x1D71B), (0x1D7CE, 0x1D7E1),
)

SANS_CODEPOINTS = ranges(
    (0x20, 0x7E), (0xA0, 0x17F), (0x370, 0x3FF),
    (0x2010, 0x2027), (0x2030, 0x203A), 0x2044, 0x20AC, 0x2122,
    (0x2190, 0x2195), 0x2212, 0x2215, 0x221A, 0x221E, 0x2248, 0x2260, 0x2264, 0x2265,
    0x2022, 0x00B7, 0x2026,
)


def run_subset(src, dst, codepoints, features, rename=None, name_ids=(0, 1, 2, 3, 4, 5, 6)):
    font = TTFont(src)
    opts = subset.Options()
    opts.layout_features = features
    opts.hinting = False
    opts.name_IDs = list(name_ids)
    opts.name_languages = [0x409]
    opts.notdef_outline = True
    opts.glyph_names = False
    opts.drop_tables += ["DSIG", "FFTM"] + (["GSUB", "GPOS", "GDEF"] if not features else [])
    sub = subset.Subsetter(opts)
    cmap = font.getBestCmap()
    sub.populate(unicodes=[c for c in sorted(codepoints) if c in cmap])
    sub.subset(font)
    if rename:
        family, note = rename
        name = font["name"]
        for rec in list(name.names):
            if rec.nameID in (1, 4, 16):
                rec.string = family
            elif rec.nameID == 6:
                rec.string = family.replace(" ", "")
            elif rec.nameID == 3:
                rec.string = family + " " + note
    font.save(dst)
    print(f"{os.path.basename(dst)}: {os.path.getsize(dst)} bytes, {len(font.getGlyphOrder())} glyphs")


def main():
    fetch()
    os.makedirs(OUT, exist_ok=True)
    run_subset(
        os.path.join(SRC, "STIXTwoMath-Regular.otf"),
        os.path.join(OUT, "math.otf"),
        MATH_CODEPOINTS,
        [],
        rename=("Reel Math", "(subset of STIX Two Math 2.13 b171)"),
        # keep the copyright notice and the licence description and URL (13, 14)
        name_ids=(0, 1, 2, 3, 4, 5, 6, 13, 14),
    )
    for weight in ("Regular", "SemiBold"):
        run_subset(
            os.path.join(SRC, f"Inter-{weight}.ttf"),
            os.path.join(OUT, f"inter-{weight.lower()}.ttf"),
            SANS_CODEPOINTS,
            ["kern"],
        )
    return 0


if __name__ == "__main__":
    sys.exit(main())
