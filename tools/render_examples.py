"""Renders every example to the GIFs shown in the README (docs/gifs/, 360p, 30 fps).

    cargo build --release
    python tools/render_examples.py
"""

import os
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
EXE = os.path.join(ROOT, "target", "release", "mathreel" + (".exe" if os.name == "nt" else ""))
OUT = os.path.join(ROOT, "docs", "gifs")


def main():
    os.makedirs(OUT, exist_ok=True)
    for f in sorted(os.listdir(os.path.join(ROOT, "examples"))):
        if not f.endswith(".reel"):
            continue
        src = os.path.join(ROOT, "examples", f)
        out = os.path.join(OUT, f[:-5] + ".gif")
        r = subprocess.run([EXE, "render", src, "-o", out, "--res", "360"], capture_output=True, text=True)
        if r.returncode != 0:
            sys.exit(r.stderr)
        print(r.stdout.strip())


if __name__ == "__main__":
    main()
