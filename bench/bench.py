"""Measures everything the README quotes, on the machine it runs on.

Usage, from the repository root, after building:

    cargo build --release
    cargo build --release -p mathreel-wasm --target wasm32-unknown-unknown
    python bench/bench.py            # writes bench/results.md and bench/results.json

Optional: `pip install tiktoken` (in a virtualenv) to count the tokens of `mathreel spec`.
Without it the token count is skipped. Node.js is used, if found, to compare the
WebAssembly build with the native binary byte for byte.

Only the Python standard library is required.
"""

import gzip
import hashlib
import json
import os
import platform
import shutil
import statistics
import subprocess
import sys
import tempfile
import time

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
EXE = os.path.join(ROOT, "target", "release", "mathreel" + (".exe" if os.name == "nt" else ""))
WASM = os.path.join(ROOT, "target", "wasm32-unknown-unknown", "release", "mathreel_wasm.wasm")
EXAMPLES = os.path.join(ROOT, "examples")
REPEAT = 5


def run(args, env=None):
    r = subprocess.run([EXE] + args, capture_output=True, text=True, cwd=ROOT, env=env)
    if r.returncode != 0:
        sys.exit(f"failed: mathreel {' '.join(args)}\n{r.stderr}")
    return r.stdout


def timed(args, env=None):
    """Median wall time in ms over REPEAT runs, and the last stdout."""
    times, out = [], ""
    for _ in range(REPEAT):
        t0 = time.perf_counter()
        out = run(args, env)
        times.append((time.perf_counter() - t0) * 1000)
    return statistics.median(times), out


def sha(path):
    with open(path, "rb") as f:
        return hashlib.sha256(f.read()).hexdigest()


def cpu_name():
    if os.name == "nt":
        try:
            r = subprocess.run(["powershell", "-NoProfile", "-Command", "(Get-CimInstance Win32_Processor).Name"], capture_output=True, text=True)
            if r.stdout.strip():
                return r.stdout.strip().splitlines()[0]
        except OSError:
            pass
    if os.path.exists("/proc/cpuinfo"):
        for line in open("/proc/cpuinfo"):
            if line.startswith("model name"):
                return line.split(":", 1)[1].strip()
    if sys.platform == "darwin":
        r = subprocess.run(["sysctl", "-n", "machdep.cpu.brand_string"], capture_output=True, text=True)
        if r.stdout.strip():
            return r.stdout.strip()
    return platform.processor() or "unknown"


def main():
    if not os.path.exists(EXE):
        sys.exit("build first: cargo build --release")
    res = {"machine": {"os": f"{platform.system()} {platform.release()}", "cpu": cpu_name(), "threads": os.cpu_count(), "python": platform.python_version()}}
    res["version"] = run(["--version"]).strip()
    rustc = subprocess.run(["rustc", "--version"], capture_output=True, text=True)
    res["machine"]["rustc"] = rustc.stdout.strip()

    # sizes
    sizes = {"native_binary": os.path.getsize(EXE)}
    if os.path.exists(WASM):
        data = open(WASM, "rb").read()
        sizes["wasm"] = len(data)
        sizes["wasm_gzip"] = len(gzip.compress(data, 9))
    fonts = os.path.join(ROOT, "crates", "mathreel", "fonts")
    sizes["embedded_fonts"] = sum(os.path.getsize(os.path.join(fonts, f)) for f in os.listdir(fonts) if f.endswith((".otf", ".ttf")))
    res["sizes"] = sizes

    # spec tokens
    spec = run(["spec"])
    res["spec"] = {"chars": len(spec)}
    try:
        import tiktoken

        for enc in ("cl100k_base", "o200k_base"):
            res["spec"][enc] = len(tiktoken.get_encoding(enc).encode(spec))
    except ImportError:
        print("tiktoken not installed: skipping the spec token count")

    tmp = tempfile.mkdtemp(prefix="mathreel-bench-")
    try:
        # startup: compile and check the smallest example
        rows = []
        names = sorted(f[:-5] for f in os.listdir(EXAMPLES) if f.endswith(".reel"))
        for name in names:
            src = os.path.join(EXAMPLES, name + ".reel")
            check_ms, out = timed(["check", src, "--json"])
            info = json.loads(out)
            gif = os.path.join(tmp, name + ".gif")
            gif_ms, out = timed(["render", src, "-o", gif, "--res", "360", "--json"])
            g = json.loads(out)
            one_ms, _ = timed(["render", src, "-o", gif, "--res", "360", "--json"], dict(os.environ, MATHREEL_THREADS="1"))
            png = os.path.join(tmp, name + ".png")
            png_ms, _ = timed(["frame", src, "--at", str(info["duration"] / 2), "-o", png, "--res", "1080"])
            rows.append({
                "example": name,
                "duration_s": info["duration"],
                "frames": g["frames"],
                "check_ms": round(check_ms, 1),
                "gif360_ms": round(gif_ms),
                "gif360_bytes": g["bytes"],
                "gif360_fps_rendered": round(g["frames"] / (gif_ms / 1000), 1),
                "gif360_one_thread_ms": round(one_ms),
                "png1080_ms": round(png_ms, 1),
            })
            print(f"{name}: {rows[-1]}")
        res["examples"] = rows
        res["summary"] = {"gif360_median_ms": round(statistics.median(r["gif360_ms"] for r in rows))}

        # 1080p throughput: every frame of one example as PNG files
        src = os.path.join(EXAMPLES, "derivative.reel")
        frames_dir = os.path.join(tmp, "frames")
        t0 = time.perf_counter()
        out = json.loads(run(["render", src, "--format", "frames", "-o", frames_dir, "--res", "1080", "--json"]))
        ms = (time.perf_counter() - t0) * 1000
        res["frames1080"] = {"example": "derivative", "frames": out["frames"], "ms": round(ms), "fps": round(out["frames"] / (ms / 1000), 1)}
        res["summary"]["frames1080_fps"] = res["frames1080"]["fps"]

        # mp4 via ffmpeg, if present
        if shutil.which("ffmpeg"):
            mp4 = os.path.join(tmp, "d.mp4")
            t0 = time.perf_counter()
            out = json.loads(run(["render", src, "-o", mp4, "--res", "1080", "--json"]))
            ms = (time.perf_counter() - t0) * 1000
            res["mp4_1080"] = {"example": "derivative", "frames": out["frames"], "ms": round(ms), "bytes": out["bytes"]}

        # determinism: two renders are byte-identical; the WebAssembly build matches
        a, b = os.path.join(tmp, "a.gif"), os.path.join(tmp, "b.gif")
        run(["render", src, "-o", a, "--res", "240", "-q"])
        run(["render", src, "-o", b, "--res", "240", "-q"])
        det = {"native_repeat_identical": sha(a) == sha(b)}
        node = shutil.which("node")
        npm_bin = os.path.join(ROOT, "npm", "bin", "mathreel.js")
        if node and os.path.exists(os.path.join(ROOT, "npm", "mathreel.wasm")):
            w = os.path.join(tmp, "w.gif")
            subprocess.run([node, npm_bin, "render", src, "-o", w, "--res", "240", "-q"], check=True)
            det["wasm_matches_native"] = sha(a) == sha(w)
        res["determinism"] = det
    finally:
        shutil.rmtree(tmp, ignore_errors=True)

    with open(os.path.join(ROOT, "bench", "results.json"), "w") as f:
        json.dump(res, f, indent=1)
    write_md(res)
    print("wrote bench/results.md and bench/results.json")


def kb(n):
    return f"{n / 1024:,.0f} KB" if n < 1 << 20 else f"{n / (1 << 20):.2f} MB"


def write_md(res):
    m, s = res["machine"], res["sizes"]
    lines = [
        "# Benchmark results",
        "",
        f"Measured by `bench/bench.py` with {res['version']}, {m['rustc']}.",
        f"Machine: {m['cpu']} ({m['threads']} hardware threads), {m['os']}. Times are the median of {REPEAT} runs and include process start.",
        "Rendering uses every core by default; the one-thread column sets `MATHREEL_THREADS=1`.",
        "",
        "## Summary",
        "",
        "| | |",
        "|---|---|",
        f"| Native binary | {kb(s['native_binary'])} |",
    ]
    if "wasm" in s:
        lines.append(f"| WebAssembly module | {kb(s['wasm'])}, {kb(s['wasm_gzip'])} gzipped |")
    if "cl100k_base" in res["spec"]:
        lines.append(f"| `mathreel spec` | {res['spec']['cl100k_base']} tokens (cl100k_base) |")
    lines += [
        f"| 360p GIF of an example (median of the {len(res['examples'])}) | {res['summary']['gif360_median_ms'] / 1000:.2f} s |",
        f"| 1080p frames, PNG encoded | {res['summary']['frames1080_fps']:.0f} per second |",
        "",
        "## Sizes",
        "",
        "| Artifact | Size |",
        "|---|---|",
        f"| Native binary (`target/release/mathreel`) | {kb(s['native_binary'])} ({s['native_binary']:,} bytes) |",
    ]
    if "wasm" in s:
        lines.append(f"| WebAssembly module | {kb(s['wasm'])} ({s['wasm']:,} bytes), {kb(s['wasm_gzip'])} gzipped |")
    lines.append(f"| Embedded font subsets (included above) | {kb(s['embedded_fonts'])} |")
    sp = res["spec"]
    lines += ["", "## `mathreel spec`", "", f"{sp['chars']:,} characters"]
    if "cl100k_base" in sp:
        lines[-1] += f", {sp['cl100k_base']} tokens (cl100k_base), {sp['o200k_base']} tokens (o200k_base)."
    lines += [
        "",
        "## Examples",
        "",
        "GIF at 360p (640x360, 30 fps). `check` compiles the script and plans the timeline.",
        "",
        "| Example | Length | Frames | check | GIF render | GIF render, 1 thread | GIF size | one 1080p PNG frame |",
        "|---|---|---|---|---|---|---|---|",
    ]
    for r in res["examples"]:
        lines.append(f"| {r['example']} | {r['duration_s']:.1f} s | {r['frames']} | {r['check_ms']:.0f} ms | {r['gif360_ms'] / 1000:.2f} s | {r['gif360_one_thread_ms'] / 1000:.2f} s | {kb(r['gif360_bytes'])} | {r['png1080_ms']:.0f} ms |")
    f = res["frames1080"]
    lines += ["", f"Full-HD frames: {f['frames']} PNG frames of `{f['example']}` at 1920x1080 in {f['ms'] / 1000:.2f} s ({f['fps']} frames per second, including PNG encoding)."]
    if "mp4_1080" in res:
        v = res["mp4_1080"]
        lines.append(f"MP4 through ffmpeg: `{v['example']}` at 1920x1080, {v['frames']} frames, {v['ms'] / 1000:.2f} s, {kb(v['bytes'])}.")
    d = res["determinism"]
    lines += ["", "## Determinism", "", f"Two renders of the same script are byte-identical: {'yes' if d['native_repeat_identical'] else 'NO'}."]
    if "wasm_matches_native" in d:
        lines.append(f"The WebAssembly build produces the same bytes as the native binary: {'yes' if d['wasm_matches_native'] else 'NO'}.")
    with open(os.path.join(ROOT, "bench", "results.md"), "w", encoding="utf-8") as fh:
        fh.write("\n".join(lines) + "\n")


if __name__ == "__main__":
    main()
