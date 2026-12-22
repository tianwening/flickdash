import { createRequire } from "node:module";
import { cpSync, mkdirSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const require = createRequire(path.join(root, "plugin-runtime/package.json"));
const esbuild = require("esbuild");

// Every fixture extension is built the same way. The list is short on
// purpose: each one exists to cover a single behaviour of the host.
const fixtures = [
  {
    source: "examples/hello-world",
    entries: ["src/greet.tsx", "src/count.ts", "src/hostquery.ts"],
  },
  {
    source: "examples/other-world",
    entries: ["src/other-query.ts", "src/other-self.ts"],
  },
];

for (const fixture of fixtures) {
  const source = path.join(root, fixture.source);
  const output = path.join(root, "plugins", path.basename(fixture.source));

  mkdirSync(output, { recursive: true });

  await esbuild.build({
    entryPoints: fixture.entries.map((entry) => path.join(source, entry)),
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
}
