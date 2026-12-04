# mathreel (Node package)

Math explainer animations from a short script, rendered by the mathreel engine compiled to WebAssembly. No Python, LaTeX, Cairo or native build step.

```sh
npx mathreel render scene.reel -o scene.gif
npx mathreel spec           # the scene language in about 600 tokens
npx mathreel mcp            # MCP server over stdio
```

```js
const mr = require("mathreel");
const gif = mr.render('c = circle(1)\ncreate(c)', { format: "gif", res: 360 });
```

MP4 output pipes frames to `ffmpeg` when it is on PATH. See the main repository for the language guide and examples: https://github.com/OuterSpacee/mathreel

Licence: Apache-2.0 (see LICENSE and NOTICE). The WebAssembly module embeds subsets of Latin Modern Math (GUST Font License, that is LPPL 1.3c) and Inter (SIL Open Font License 1.1); their licence texts are in `fonts/`.
