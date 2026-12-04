"use strict";
// Model Context Protocol server over stdio (JSON-RPC 2.0, one message per line).
// Same five tools as the native `mathreel mcp`.

const fs = require("fs");
const readline = require("readline");
const mr = require("./index.js");

const PROTOCOL = "2024-11-05";

const common = {
  script: { type: "string", description: "Scene script (see the spec tool)" },
  path: { type: "string", description: "Read the script from this file instead" },
  theme: { type: "string", enum: ["dark", "light"] },
  aspect: { type: "string", enum: ["16:9", "1:1", "9:16"] },
};
const schema = (extra) => ({ type: "object", properties: { ...common, ...extra } });
const num = (description) => ({ type: "number", description });

const TOOLS = [
  { name: "spec", description: "The scene language reference (read this first). Returns about 600 tokens of text.", inputSchema: { type: "object", properties: {} } },
  {
    name: "render",
    description: "Render a script to a file: gif, apng, png (last frame or at=), svg, html. Returns the output path and size.",
    inputSchema: schema({
      output: { type: "string", description: "Output file path; the extension picks the format" },
      format: { type: "string", enum: ["gif", "apng", "png", "svg", "html"] },
      res: num("Short side in pixels (default depends on format)"),
      at: num("Time in seconds for png"),
    }),
  },
  {
    name: "preview",
    description: "Look at the animation: a contact sheet of key moments (default) or one frame at time 'at', returned as a PNG image.",
    inputSchema: schema({ at: num("Time in seconds for a single frame"), res: num("Thumbnail short side in pixels (default 216)") }),
  },
  { name: "inspect", description: "List what is on screen at time 'at': names, kinds, positions, colours, text, and values.", inputSchema: schema({ at: num("Time in seconds") }) },
  { name: "lint", description: "Check a script: errors with line, column and hint; overlapping text, off-frame objects, small or brief text.", inputSchema: schema({}) },
];

const text = (t, isError = false) => ({ content: [{ type: "text", text: t }], isError });

function callTool(name, args) {
  if (name === "spec") return text(mr.spec());
  let script = args.script;
  if (script === undefined && args.path) {
    try {
      script = fs.readFileSync(args.path, "utf8");
    } catch (e) {
      return text(`cannot read '${args.path}': ${e.message}`, true);
    }
  }
  if (script === undefined) return text("give the scene as 'script' (text) or 'path' (file)", true);
  const o = {};
  if (args.theme) o.theme = args.theme;
  if (args.aspect) o.aspect = args.aspect;
  try {
    const info = mr.check(script, o);
    switch (name) {
      case "lint": {
        const j = mr.lint(script, o);
        const lines = j.issues.map((i) => `${i.level}: line ${i.line}${i.time !== undefined ? ` at t=${i.time.toFixed(2)}s` : ""}: ${i.message} [${i.code}]`);
        return text(`compiled: ${info.duration.toFixed(2)}s, ${info.steps.length} steps\n${lines.length ? lines.join("\n") : "no issues"}`);
      }
      case "inspect": {
        const j = mr.inspect(script, args.at !== undefined ? args.at : info.duration, o);
        return text(JSON.stringify(j, null, 1));
      }
      case "preview": {
        const png = args.at !== undefined ? mr.frame(script, args.at, { ...o, res: args.res || 360 }) : mr.preview(script, { ...o, res: args.res || 216 });
        const caption = args.at !== undefined ? `frame at t=${args.at}s of ${info.duration.toFixed(2)}s` : `${info.duration.toFixed(2)}s total. ` + info.steps.map((s, i) => `${i + 1}: t=${s.time}s ${s.label}`).join("; ");
        return { content: [{ type: "image", data: png.toString("base64"), mimeType: "image/png" }, { type: "text", text: caption }], isError: false };
      }
      case "render": {
        if (!args.output) return text("give 'output', the file path to write", true);
        const ext = (args.output.split(".").pop() || "").toLowerCase();
        const format = args.format || (["gif", "apng", "png", "svg", "html"].includes(ext) ? ext : "gif");
        const buf = mr.render(script, { ...o, format, res: args.res, at: args.at });
        fs.writeFileSync(args.output, buf);
        return text(`wrote ${args.output} (${buf.length} bytes, ${info.duration.toFixed(2)}s, ${info.frames} frames)`);
      }
      default:
        return text(`unknown tool '${name}'`, true);
    }
  } catch (e) {
    return text(e.report || e.message, true);
  }
}

function serve() {
  const rl = readline.createInterface({ input: process.stdin, terminal: false });
  const send = (m) => process.stdout.write(JSON.stringify(m) + "\n");
  rl.on("line", (line) => {
    if (!line.trim()) return;
    let msg;
    try {
      msg = JSON.parse(line);
    } catch (e) {
      send({ jsonrpc: "2.0", id: null, error: { code: -32700, message: `parse error: ${e.message}` } });
      return;
    }
    if (msg.id === undefined) return; // notification
    const reply = (result) => send({ jsonrpc: "2.0", id: msg.id, result });
    const params = msg.params || {};
    switch (msg.method) {
      case "initialize":
        reply({
          protocolVersion: params.protocolVersion || PROTOCOL,
          capabilities: { tools: {} },
          serverInfo: { name: "mathreel", version: mr.version() },
          instructions: "Call spec once, write a script, check it with lint and preview, then render.",
        });
        break;
      case "ping":
        reply({});
        break;
      case "tools/list":
        reply({ tools: TOOLS });
        break;
      case "tools/call":
        reply(callTool(params.name, params.arguments || {}));
        break;
      default:
        send({ jsonrpc: "2.0", id: msg.id, error: { code: -32601, message: `method not found: ${msg.method}` } });
    }
  });
}

module.exports = { serve, TOOLS };
