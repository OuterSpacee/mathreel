#!/usr/bin/env node
"use strict";
// Command-line interface and MCP server (same commands as the native binary).

const fs = require("fs");
const path = require("path");
const { spawn, spawnSync } = require("child_process");
const mr = require("../lib/index.js");

const HELP = `mathreel - math explainer animations from a short script

USAGE:
  mathreel render <script> [-o out.gif] [--format gif|apng|png|frames|svg|html|mp4]
                           [--res N] [--fps N] [--theme dark|light] [--aspect 16:9|1:1|9:16]
  mathreel frame <script> --at <seconds> [-o out.png] [--res N]
  mathreel preview <script> [-o sheet.png] [--res 216] [--cols 4] [--max 12]
  mathreel inspect <script> --at <seconds>
  mathreel lint <script>
  mathreel check <script>
  mathreel tex "<formula>" [-o out.png] [--size 96]
  mathreel spec
  mathreel mcp

<script> may be '-' to read from stdin. Add --json to any command for machine-readable output.
Exit codes: 0 ok, 1 script error or lint warnings, 2 usage error, 3 file or encoder error.
`;

function usage(msg) {
  process.stderr.write(`error: ${msg}\n\n${HELP}`);
  process.exit(2);
}

function parse(argv) {
  const c = { cmd: "", input: null, cols: 4, max: 12, size: 96, json: false, quiet: false };
  const pos = [];
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    const val = () => {
      if (i + 1 >= argv.length) usage(`${a} needs a value`);
      return argv[++i];
    };
    const numv = () => {
      const v = Number(val());
      if (!Number.isFinite(v)) usage(`${a} needs a number`);
      return v;
    };
    switch (a) {
      case "-o": case "--out": case "--output": c.out = val(); break;
      case "-f": case "--format": c.format = val(); break;
      case "--res": case "--resolution": c.res = numv(); break;
      case "--fps": c.fps = numv(); break;
      case "--theme": c.theme = val(); break;
      case "--aspect": c.aspect = val(); break;
      case "--at": case "-t": c.at = numv(); break;
      case "--cols": c.cols = numv(); break;
      case "--max": c.max = numv(); break;
      case "--size": c.size = numv(); break;
      case "--json": c.json = true; break;
      case "-q": case "--quiet": c.quiet = true; break;
      case "-h": case "--help": c.cmd = "help"; break;
      case "-V": case "--version": c.cmd = "version"; break;
      default:
        if (a.startsWith("-") && a !== "-") usage(`unknown option '${a}'`);
        pos.push(a);
    }
  }
  if (!c.cmd) c.cmd = pos.length ? pos.shift() : "help";
  if (pos.length) c.input = pos.shift();
  if (pos.length) usage(`unexpected argument '${pos[0]}'`);
  return c;
}

function readScript(input) {
  if (!input) usage("missing script file (use '-' for stdin)");
  try {
    return input === "-" ? fs.readFileSync(0, "utf8") : fs.readFileSync(input, "utf8");
  } catch (e) {
    usage(`cannot read '${input}': ${e.message}`);
  }
}

function defaultOut(name, ext) {
  if (!name || name === "-") return `out.${ext}`;
  const p = path.parse(name);
  return path.join(p.dir, `${p.name}.${ext}`);
}

function human(b) {
  return b >= 1 << 20 ? `${(b / (1 << 20)).toFixed(1)} MB` : b >= 1024 ? `${Math.round(b / 1024)} KB` : `${b} B`;
}

function fail(c, err) {
  if (err instanceof mr.MathreelError) {
    if (c.json) console.log(JSON.stringify({ ok: false, error: { line: err.line, column: err.column, message: err.message.split("\n")[0].replace(/ \(line \d+, column \d+\)$/, ""), hint: err.hint } }));
    else process.stderr.write(`${c.input || "script"}: ${err.report || "error: " + err.message}\n`);
    process.exit(1);
  }
  if (c.json) console.log(JSON.stringify({ ok: false, error: { message: String(err.message || err) } }));
  else process.stderr.write(`error: ${err.message || err}\n`);
  process.exit(3);
}

function write(file, bytes) {
  const dir = path.dirname(file);
  if (dir && !fs.existsSync(dir)) throw new Error(`folder '${dir}' does not exist`);
  fs.writeFileSync(file, bytes);
  return bytes.length;
}

function optsOf(c) {
  const o = {};
  for (const k of ["theme", "aspect", "fps", "res", "at", "cols", "max", "size"]) if (c[k] !== undefined) o[k] = c[k];
  return o;
}

async function mp4(c, script, out) {
  const probe = spawnSync("ffmpeg", ["-version"], { stdio: "ignore" });
  if (probe.status !== 0) throw new Error("MP4 output needs ffmpeg on PATH, and it was not found. Install ffmpeg, or render a GIF, APNG, HTML or PNG frames instead (--format gif|apng|html|frames).");
  const res = c.res || 1080;
  const info = mr.check(script, { ...optsOf(c), res });
  const times = mr.frameTimes(script, optsOf(c));
  const [w, h] = [info.width, info.height];
  const ff = spawn("ffmpeg", ["-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgba", "-s", `${w}x${h}`, "-r", String(info.fps), "-i", "-", "-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "18", "-movflags", "+faststart", out], { stdio: ["pipe", "ignore", "pipe"] });
  let errText = "";
  ff.stderr.on("data", (d) => (errText += d));
  const done = new Promise((resolve) => ff.on("close", resolve));
  const put = (buf) => new Promise((resolve) => (ff.stdin.write(buf) ? resolve() : ff.stdin.once("drain", resolve)));
  for (const t of times) await put(mr.rgba(t, { res }));
  ff.stdin.end();
  const code = await done;
  if (code !== 0) throw new Error(`ffmpeg failed: ${errText.trim()}`);
  return { bytes: fs.statSync(out).size, frames: times.length, w, h, duration: info.duration };
}

async function main() {
  const c = parse(process.argv.slice(2));
  try {
    switch (c.cmd) {
      case "help": process.stdout.write(HELP); return;
      case "version": console.log(`mathreel ${mr.version()}`); return;
      case "spec": c.json ? console.log(JSON.stringify({ spec: mr.spec() })) : process.stdout.write(mr.spec()); return;
      case "mcp": return require("../lib/mcp.js").serve();
      case "tex": {
        if (!c.input) usage('tex needs a formula, e.g. mathreel tex "\\frac{a}{b}"');
        const out = c.out || "tex.png";
        const n = write(out, mr.tex(c.input, optsOf(c)));
        if (c.json) console.log(JSON.stringify({ ok: true, output: out, bytes: n }));
        else if (!c.quiet) console.log(`wrote ${out} (${human(n)})`);
        return;
      }
    }
    if (!["render", "frame", "preview", "inspect", "lint", "check"].includes(c.cmd)) usage(`unknown command '${c.cmd}'`);
    const script = readScript(c.input);
    const o = optsOf(c);
    const t0 = Date.now();
    if (c.cmd === "check") {
      const info = mr.check(script, o);
      if (c.json) console.log(JSON.stringify(info));
      else console.log(`ok: ${info.duration.toFixed(2)}s, ${info.frames} frames at ${info.fps} fps, aspect ${info.aspect}`);
      return;
    }
    if (c.cmd === "inspect") {
      if (c.at === undefined) usage("inspect needs --at <seconds>");
      const j = mr.inspect(script, c.at, o);
      if (c.json) { console.log(JSON.stringify(j)); return; }
      console.log(`t = ${j.time.toFixed(2)}s of ${j.duration.toFixed(2)}s${j.step ? `  (step: ${j.step})` : ""}`);
      for (const [k, v] of Object.entries(j.values)) console.log(`value ${k} = ${v}`);
      if (!j.objects.length) console.log("nothing visible");
      for (const ob of j.objects) {
        console.log(`${ob.name.padEnd(14)} ${ob.kind.padEnd(12)} center ${JSON.stringify(ob.center).padEnd(14)} bbox ${JSON.stringify(ob.bbox)}${ob.color ? "  " + ob.color : ""}${ob.text ? `  "${ob.text.slice(0, 40)}"` : ""}${ob.off_frame ? "  OFF-FRAME" : ""}`);
      }
      return;
    }
    if (c.cmd === "lint") {
      const j = mr.lint(script, o);
      if (c.json) console.log(JSON.stringify(j));
      else if (!j.issues.length) console.log(`${c.input}: no issues`);
      else for (const i of j.issues) console.log(`${c.input}: ${i.level}: line ${i.line}${i.time !== undefined ? ` at t=${i.time.toFixed(2)}s` : ""}: ${i.message} [${i.code}]`);
      process.exit(j.issues.some((i) => i.level !== "info") ? 1 : 0);
    }
    if (c.cmd === "frame") {
      const out = c.out || defaultOut(c.input, "png");
      const n = write(out, mr.frame(script, c.at, o));
      if (c.json) console.log(JSON.stringify({ ok: true, output: out, bytes: n }));
      else if (!c.quiet) console.log(`wrote ${out} (${human(n)})`);
      return;
    }
    if (c.cmd === "preview") {
      const out = c.out || defaultOut(c.input, "preview.png");
      const n = write(out, mr.preview(script, o));
      if (c.json) console.log(JSON.stringify({ ok: true, output: out, bytes: n }));
      else if (!c.quiet) console.log(`wrote ${out} (${human(n)})`);
      return;
    }
    // render
    const fromExt = (f) => {
      const e = path.extname(f || "").slice(1).toLowerCase();
      return ["gif", "apng", "png", "svg", "html", "mp4"].includes(e) ? e : null;
    };
    const format = c.format || fromExt(c.out) || "gif";
    const ext = { gif: "gif", apng: "png", png: "png", svg: "svg", html: "html", mp4: "mp4", frames: "frames" }[format];
    if (!ext) usage(`unknown format '${format}' (use gif, apng, png, frames, svg, html or mp4)`);
    const out = c.out || defaultOut(c.input, ext);
    let result;
    if (format === "mp4") {
      result = await mp4(c, script, out);
    } else if (format === "frames") {
      fs.mkdirSync(out, { recursive: true });
      const times = mr.frameTimes(script, o);
      let bytes = 0;
      times.forEach((t, i) => {
        bytes += write(path.join(out, `frame_${String(i).padStart(5, "0")}.png`), mr.frame(script, t, o));
      });
      result = { bytes, frames: times.length };
    } else {
      const buf = mr.render(script, { ...o, format, title: c.input || "mathreel" });
      result = { bytes: write(out, buf) };
    }
    const info = mr.check(script, o);
    const ms = Date.now() - t0;
    if (c.json) console.log(JSON.stringify({ ok: true, output: out, format, bytes: result.bytes, frames: format === "png" ? 1 : info.frames, duration: info.duration, ms }));
    else if (!c.quiet) console.log(`wrote ${out} (${format === "png" ? 1 : info.frames} frames, ${info.duration.toFixed(2)}s, ${human(result.bytes)}) in ${(ms / 1000).toFixed(2)}s`);
  } catch (e) {
    fail(c, e);
  }
}

main();
