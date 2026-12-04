// Smoke tests for the Node package. Run after `npm run build`.
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const os = require("os");
const { spawnSync } = require("child_process");
const mr = require("../lib/index.js");

const script = 'c = circle(1, color=teal)\nt = tex("\\frac{a}{b}", below=c)\ncreate(c)\nwrite(t)\nwait(0.3)';
let n = 0;
const ok = (name, fn) => { fn(); n++; console.log("ok - " + name); };

ok("spec is text", () => assert(mr.spec().includes("circle(r)")));
ok("check summarises", () => {
  const s = mr.check(script);
  assert.strictEqual(s.ok, true);
  assert(s.duration > 1 && s.frames > 30);
});
ok("gif renders", () => assert.strictEqual(mr.render(script, { res: 90 }).subarray(0, 6).toString(), "GIF89a"));
ok("png frame", () => assert.strictEqual(mr.frame(script, 0.5, { res: 90 }).subarray(1, 4).toString(), "PNG"));
ok("svg renders", () => assert(mr.render(script, { format: "svg", fps: 5 }).toString().startsWith("<svg")));
ok("inspect lists objects", () => assert(mr.inspect(script, 2.5).objects.some((o) => o.name === "c")));
ok("lint runs", () => assert(Array.isArray(mr.lint(script).issues)));
ok("errors carry line and hint", () => {
  try {
    mr.check("c = circel(1)");
    assert.fail("expected an error");
  } catch (e) {
    assert(e instanceof mr.MathreelError);
    assert.strictEqual(e.line, 1);
    assert.strictEqual(e.hint, "did you mean 'circle'?");
  }
});
ok("cli renders", () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "mathreel-"));
  const src = path.join(dir, "s.reel");
  fs.writeFileSync(src, script);
  const r = spawnSync(process.execPath, [path.join(__dirname, "..", "bin", "mathreel.js"), "render", src, "-o", path.join(dir, "s.gif"), "--res", "90", "--json"], { encoding: "utf8" });
  assert.strictEqual(r.status, 0, r.stderr);
  assert.strictEqual(JSON.parse(r.stdout).ok, true);
  fs.rmSync(dir, { recursive: true, force: true });
});
console.log(`${n} passed`);
