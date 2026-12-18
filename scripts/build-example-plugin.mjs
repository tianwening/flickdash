import { createRequire } from "node:module";
import { cpSync, mkdirSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const require = createRequire(path.join(root, "plugin-runtime/package.json"));
const esbuild = require("esbuild");

const source = path.join(root, "examples/hello-world");
const output = path.join(root, "plugins/hello-world");

mkdirSync(output, { recursive: true });

await esbuild.build({
  entryPoints: [path.join(source, "src/greet.tsx"), path.join(source, "src/count.ts")],
  outdir: output,
  bundle: true,
  platform: "node",
  format: "cjs",
  target: "node20",
  jsx: "automatic",
  external: ["react", "react/*", "@raycast/api", "@raycast/utils"],
  logLevel: "info",
});

cpSync(path.join(source, "package.json"), path.join(output, "package.json"));
console.log(`installed example plugin into ${output}`);
