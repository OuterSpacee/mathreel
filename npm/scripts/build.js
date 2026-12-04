// Copies the release WebAssembly module and the licences into this package.
// Build the module first:  cargo build --release -p mathreel-wasm --target wasm32-unknown-unknown
const fs = require("fs");
const path = require("path");

const root = path.resolve(__dirname, "..", "..");
const wasm = path.join(root, "target", "wasm32-unknown-unknown", "release", "mathreel_wasm.wasm");
if (!fs.existsSync(wasm)) {
  console.error("missing " + wasm + "\nrun: cargo build --release -p mathreel-wasm --target wasm32-unknown-unknown");
  process.exit(1);
}
fs.copyFileSync(wasm, path.join(__dirname, "..", "mathreel.wasm"));
fs.copyFileSync(path.join(root, "LICENSE"), path.join(__dirname, "..", "LICENSE"));
fs.copyFileSync(path.join(root, "NOTICE"), path.join(__dirname, "..", "NOTICE"));
// the module embeds the fonts, so their licences travel with it
const fontsOut = path.join(__dirname, "..", "fonts");
fs.mkdirSync(fontsOut, { recursive: true });
for (const f of ["README.md", "GUST-FONT-LICENSE.txt", "LPPL-1.3c.txt", "OFL-Inter.txt"]) {
  fs.copyFileSync(path.join(root, "crates", "mathreel", "fonts", f), path.join(fontsOut, f));
}
console.log("copied mathreel.wasm (" + fs.statSync(wasm).size + " bytes), LICENSE and the font licences");
