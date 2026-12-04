"use strict";
// Node API for mathreel, backed by the WebAssembly build of the Rust engine.

const fs = require("fs");
const path = require("path");

let instance = null;

function load() {
  if (instance) return instance;
  const bytes = fs.readFileSync(path.join(__dirname, "..", "mathreel.wasm"));
  const module = new WebAssembly.Module(bytes);
  instance = new WebAssembly.Instance(module, {}).exports;
  return instance;
}

class MathreelError extends Error {
  constructor(info) {
    const e = (info && info.error) || {};
    const where = e.line ? ` (line ${e.line}, column ${e.column})` : "";
    super((e.message || "mathreel failed") + where + (e.hint ? `\nhint: ${e.hint}` : ""));
    this.name = "MathreelError";
    this.line = e.line;
    this.column = e.column;
    this.hint = e.hint;
    this.report = info && info.report;
  }
}

/** Run one raw request against the engine. Returns a Buffer. */
function call(request) {
  const w = load();
  const input = Buffer.from(JSON.stringify(request), "utf8");
  const ptr = w.mr_alloc(input.length);
  new Uint8Array(w.memory.buffer, ptr, input.length).set(input);
  const code = w.mr_run(ptr, input.length);
  w.mr_free(ptr, input.length);
  const out = Buffer.from(new Uint8Array(w.memory.buffer, w.mr_result_ptr(), w.mr_result_len()));
  if (code !== 0) throw new MathreelError(JSON.parse(out.toString("utf8")));
  return out;
}

const json = (req) => JSON.parse(call(req).toString("utf8"));

function opts(o) {
  const r = {};
  for (const k of ["theme", "aspect", "fps", "res", "at", "cols", "max", "size", "title"]) {
    if (o && o[k] !== undefined) r[k] = o[k];
  }
  return r;
}

module.exports = {
  MathreelError,
  call,
  /** The scene language reference (about 600 tokens). */
  spec: () => call({ cmd: "spec" }).toString("utf8"),
  version: () => call({ cmd: "version" }).toString("utf8"),
  /** Compile a script and return a summary (duration, frames, steps). */
  check: (script, o) => json({ cmd: "check", script, ...opts(o) }),
  /** Render to gif | apng | png | svg | html. Returns a Buffer. */
  render: (script, o = {}) => call({ cmd: "render", script, format: o.format || "gif", ...opts(o) }),
  /** One frame as PNG at time `at` (seconds). */
  frame: (script, at, o) => call({ cmd: "frame", script, at, ...opts(o) }),
  /** Contact sheet PNG of the key moments. */
  preview: (script, o) => call({ cmd: "preview", script, ...opts(o) }),
  /** What is on screen at time `at`. */
  inspect: (script, at, o) => json({ cmd: "inspect", script, at, ...opts(o) }),
  /** Layout and readability checks. */
  lint: (script, o) => json({ cmd: "lint", script, ...opts(o) }),
  /** A single formula as a cropped PNG. */
  tex: (formula, o) => call({ cmd: "tex", formula, ...opts(o) }),
  /** Frame times of the last compiled script, then raw RGBA pixels for each (for video encoders). */
  frameTimes: (script, o) => json({ cmd: "times", script, ...opts(o) }),
  rgba: (at, o) => call({ cmd: "rgba", at, ...opts(o) }),
};
