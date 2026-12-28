import fs from "node:fs";
import path from "node:path";
import { createRequire } from "node:module";

import { buildManifest, loadProject, validateSourceManifest } from "./manifest.mjs";
import { atomicWrite, repoRoot } from "./util.mjs";

export const EXTERNALS = Object.freeze([
  "react",
  "react/jsx-runtime",
  "react/jsx-dev-runtime",
  "react-dom",
  "@flickdash/api",
]);

function loadEsbuild() {
  const candidates = [
    createRequire(import.meta.url),
    createRequire(path.join(repoRoot, "plugin-runtime/package.json")),
    createRequire(path.join(repoRoot, "package.json")),
  ];
  for (const requireFrom of candidates) {
    try {
      return requireFrom("esbuild");
    } catch {
      // Try the next installed location.
    }
  }
  throw new Error("esbuild was not found; install dependencies before building plugins");
}

export async function buildPlugin(dir = ".", { outDir = "dist" } = {}) {
  const { projectRoot, manifest } = loadProject(dir);
  const errors = validateSourceManifest(manifest, projectRoot);
  if (errors.length > 0) {
    throw new Error(`invalid manifest:\n- ${errors.join("\n- ")}`);
  }
  const outputDir = path.resolve(projectRoot, outDir);
  fs.mkdirSync(outputDir, { recursive: true });
  const esbuild = loadEsbuild();
  const entryPoints = Object.fromEntries(
    manifest.commands.map((command) => [command.name, path.resolve(projectRoot, command.entry)]),
  );
  const result = await esbuild.build({
    absWorkingDir: projectRoot,
    entryPoints,
    outdir: outputDir,
    entryNames: "[name]",
    outExtension: { ".js": ".js" },
    bundle: true,
    write: false,
    format: "cjs",
    platform: "node",
    target: "node20",
    jsx: "automatic",
    jsxImportSource: "react",
    external: [...EXTERNALS],
    metafile: true,
    logLevel: "silent",
  });
  const written = [];
  for (const output of result.outputFiles) {
    const destination = path.join(outputDir, path.basename(output.path));
    atomicWrite(destination, output.contents);
    written.push(path.relative(projectRoot, destination).split(path.sep).join("/"));
  }
  const outputManifest = buildManifest(manifest);
  atomicWrite(
    path.join(outputDir, "package.json"),
    `${JSON.stringify(outputManifest, null, 2)}\n`,
  );
  return {
    projectRoot,
    outputDir,
    manifest: outputManifest,
    files: written.sort(),
    metafile: result.metafile,
  };
}
