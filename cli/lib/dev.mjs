import fs from "node:fs";
import path from "node:path";

import { buildPlugin } from "./build.mjs";
import { loadProject, validateSourceManifest } from "./manifest.mjs";
import { atomicWrite } from "./util.mjs";

const WATCHED = new Set([".ts", ".tsx", ".js", ".jsx", ".mjs", ".cjs", ".json"]);
const IGNORED_DIRS = new Set([".git", ".flickdash", "dist", "node_modules", "release", "target"]);

function writeDevState(devRoot, state) {
  atomicWrite(
    path.join(devRoot, "dev.json"),
    `${JSON.stringify(state, null, 2)}\n`,
  );
}

function debounce(callback, delay) {
  let timer = null;
  return (...args) => {
    if (timer) clearTimeout(timer);
    timer = setTimeout(() => {
      timer = null;
      callback(...args);
    }, delay);
  };
}

export async function devPlugin(
  dir = ".",
  {
    devDir = ".flickdash/dev",
    debounceMs = 180,
    watch = true,
    launch = false,
    appDir = process.env.FLICKDASH_APP_DIR ?? "",
    log = (message) => process.stdout.write(`${message}\n`),
  } = {},
) {
  const { projectRoot, manifest } = loadProject(dir);
  const errors = validateSourceManifest(manifest, projectRoot);
  if (errors.length > 0) {
    throw new Error(`invalid manifest:\n- ${errors.join("\n- ")}`);
  }
  const devRoot = path.resolve(projectRoot, devDir);
  const pluginRoot = path.join(devRoot, manifest.id);
  const relativeOut = path.relative(projectRoot, pluginRoot);
  let revision = 0;

  const compile = async () => {
    revision += 1;
    const result = await buildPlugin(projectRoot, { outDir: relativeOut });
    const state = {
      schemaVersion: 1,
      revision,
      pluginId: manifest.id,
      pluginDir: pluginRoot,
      outputDir: result.outputDir,
      files: result.files,
      updatedAt: new Date().toISOString(),
      complete: true,
    };
    writeDevState(devRoot, state);
    log(`[dev] built ${manifest.id} revision ${revision}: ${result.files.join(", ")}`);
    return state;
  };

  const state = await compile();
  const env = {
    FLICKDASH_PLUGIN_DIR: devRoot,
    FLICKDASH_DATA_DIR: path.join(projectRoot, ".flickdash/data"),
  };
  log(`[dev] isolated plugin root: ${devRoot}`);
  log(
    `[dev] launch Flickdash with FLICKDASH_PLUGIN_DIR="${devRoot}" ` +
      `FLICKDASH_DATA_DIR="${env.FLICKDASH_DATA_DIR}"`,
  );
  if (launch) {
    const targetApp = path.resolve(appDir || ".");
    if (!appDir || !fs.existsSync(path.join(targetApp, "package.json"))) {
      throw new Error(
        "--launch needs --app-dir pointing at the Flickdash checkout (or FLICKDASH_APP_DIR)",
      );
    }
    const { spawn } = await import("node:child_process");
    const child = spawn("npm", ["run", "app:dev"], {
      cwd: targetApp,
      env: { ...process.env, ...env },
      stdio: "inherit",
    });
    child.on("exit", (code) => {
      if (code) process.exitCode = code;
    });
  }
  if (!watch) {
    return { state, devRoot, pluginRoot, stop: async () => {} };
  }

  const sourceRoot = path.join(projectRoot, "src");
  const manifestPath = path.join(projectRoot, "package.json");
  const rebuild = debounce(() => {
    compile().catch((error) => {
      const message = error instanceof Error ? error.message : String(error);
      writeDevState(devRoot, {
        ...state,
        lastError: message,
        updatedAt: new Date().toISOString(),
      });
      log(`[dev] build failed, keeping the previous build: ${message}`);
    });
  }, debounceMs);

  const watchers = [];
  const addWatcher = (directory, filter) => {
    if (!fs.existsSync(directory)) return;
    const watcher = fs.watch(directory, (_event, filename) => {
      if (filename && !filter(String(filename))) return;
      rebuild();
    });
    watcher.on("error", (error) => log(`[dev] watcher error: ${error.message}`));
    watchers.push(watcher);
  };
  // Recursive watching is not available on every file system Node targets.
  // Walking the source tree and watching each directory keeps the same
  // behaviour on macOS, Windows and Linux without relying on that flag.
  const watchTree = (directory) => {
    addWatcher(directory, (filename) => WATCHED.has(path.extname(filename)));
    for (const entry of fs.readdirSync(directory, { withFileTypes: true })) {
      if (!entry.isDirectory() || IGNORED_DIRS.has(entry.name)) continue;
      watchTree(path.join(directory, entry.name));
    }
  };
  if (fs.existsSync(sourceRoot) && fs.statSync(sourceRoot).isDirectory()) {
    watchTree(sourceRoot);
  }
  addWatcher(path.dirname(manifestPath), (filename) => filename === path.basename(manifestPath));

  const stop = async () => {
    for (const watcher of watchers) watcher.close();
    watchers.length = 0;
  };
  return { state, devRoot, pluginRoot, stop };
}
