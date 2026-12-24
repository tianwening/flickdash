//! Loads a component of the panel without a browser.
//!
//! The tests render a component with `react-dom/server`, so the component
//! has to run in Node. It is written in TypeScript, and it imports its
//! neighbours — a button, an icon — which are TypeScript as well, so the
//! loader has to do what the bundler does: find the file of an import and
//! read it.
//!
//! The loader is the same for every test: a component is loaded by its path
//! relative to `src`, and the modules the test wants to replace — the
//! translations, the bridge to the backend — are handed in.

import { existsSync, readFileSync, statSync } from "node:fs";
import { createRequire } from "node:module";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

import ts from "typescript";

const SRC_DIR = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");

/** The files a module may be written in, in the order the bundler tries. */
const EXTENSIONS = ["", ".ts", ".tsx", ".mjs", ".js", ".json"];
const INDEX_FILES = ["index.ts", "index.tsx", "index.mjs", "index.js"];

/** The file an import names, or null when there is none. */
function resolveFile(fromDir, id) {
  const base = path.resolve(fromDir, id);
  for (const extension of EXTENSIONS) {
    const candidate = `${base}${extension}`;
    if (existsSync(candidate) && statSync(candidate).isFile()) return candidate;
  }
  for (const name of INDEX_FILES) {
    const candidate = path.join(base, name);
    if (existsSync(candidate) && statSync(candidate).isFile()) return candidate;
  }
  return null;
}

/** Reads a file of the panel and runs it. */
function loadFile(file, mocks, cache) {
  const cached = cache.get(file);
  if (cached) return cached;
  const source = readFileSync(file, "utf8");
  if (file.endsWith(".json")) {
    const parsed = JSON.parse(source);
    const wrapped = Object.assign({ default: parsed }, parsed);
    cache.set(file, wrapped);
    return wrapped;
  }
  const { outputText } = ts.transpileModule(source, {
    fileName: file,
    compilerOptions: {
      jsx: ts.JsxEmit.ReactJSX,
      module: ts.ModuleKind.CommonJS,
      target: ts.ScriptTarget.ES2022,
      esModuleInterop: true,
    },
  });
  const dir = path.dirname(file);
  const nodeRequire = createRequire(pathToFileURL(file));
  const exports = {};
  // The exports are put in the cache before the file runs, so a module that
  // imports its neighbour in a circle sees the same object.
  cache.set(file, exports);
  const require_ = (id) => {
    if (Object.prototype.hasOwnProperty.call(mocks, id)) return mocks[id];
    if (typeof id === "string" && id.startsWith(".")) {
      const resolved = resolveFile(dir, id);
      if (resolved) return loadFile(resolved, mocks, cache);
    }
    // A stylesheet is not part of the markup, so it is worth nothing here.
    if (typeof id === "string" && id.endsWith(".css")) return {};
    return nodeRequire(id);
  };
  const runnable = outputText.replace(/\bimport\.meta\b/g, "({ env: {} })");
  new Function("require", "exports", "module", runnable)(
    require_,
    exports,
    { exports },
  );
  return exports;
}

/**
 * Loads a module of the panel.
 *
 * `relativePath` is relative to `src`, for example "./components/App.tsx".
 * `mocks` replaces the modules the test does not want to run for real: the
 * key is the import as it is written in the component.
 */
export function loadTsx(relativePath, mocks = {}) {
  const file = resolveFile(SRC_DIR, relativePath);
  if (!file) {
    throw new Error(`the module ${relativePath} does not exist`);
  }
  // Every call has its own cache: a test that replaces a module must not
  // find the module of another test in the cache.
  return loadFile(file, mocks, new Map());
}
