import { existsSync, readdirSync, readFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const localesDir = path.resolve(__dirname, "../src/locales");
const rustDir = path.resolve(__dirname, "../src-tauri");
const baseFile = "zh-CN.json";

/**
 * Collects the Rust sources that may hold a stable message key.
 *
 * The backend hands out error codes and command ids instead of sentences.
 * Every one of them has to exist in the base dictionary, otherwise the
 * front end would show the raw code to the user.
 */
function rustSources(dir, found = []) {
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    if (entry.name === "target" || entry.name === "node_modules") continue;
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) {
      rustSources(full, found);
    } else if (entry.name.endsWith(".rs")) {
      found.push(full);
    }
  }
  return found;
}

function extractPlaceholders(text) {
  const matches = new Set();
  const regex = /\{([a-zA-Z0-9_]+)\}/g;
  let match;
  while ((match = regex.exec(text)) !== null) {
    matches.add(match[1]);
  }
  return [...matches].sort();
}

function readJson(filePath) {
  return JSON.parse(readFileSync(filePath, "utf8"));
}

const files = readdirSync(localesDir)
  .filter((name) => name.endsWith(".json"))
  .sort();

if (!files.includes(baseFile)) {
  console.error(`[check:i18n] Base locale file missing: ${baseFile}`);
  process.exit(1);
}

const baseDict = readJson(path.join(localesDir, baseFile));
const baseKeys = Object.keys(baseDict).sort();
const baseKeySet = new Set(baseKeys);

const errors = [];

for (const file of files) {
  if (file === baseFile) continue;
  const dict = readJson(path.join(localesDir, file));
  const keys = Object.keys(dict).sort();
  const keySet = new Set(keys);

  const missing = baseKeys.filter((key) => !keySet.has(key));
  const extra = keys.filter((key) => !baseKeySet.has(key));

  if (missing.length > 0) {
    errors.push(`${file}: missing keys (${missing.join(", ")})`);
  }
  if (extra.length > 0) {
    errors.push(`${file}: extra keys (${extra.join(", ")})`);
  }

  for (const key of baseKeys) {
    if (!keySet.has(key)) continue;
    const expectedVars = extractPlaceholders(String(baseDict[key]));
    const actualVars = extractPlaceholders(String(dict[key]));
    if (expectedVars.join(",") !== actualVars.join(",")) {
      errors.push(
        `${file}: placeholder mismatch for "${key}" (expected {${expectedVars.join(", ")}}, got {${actualVars.join(", ")}})`,
      );
    }
  }
}

// Every stable key the backend hands out must be in the dictionary. A key is
// always a quoted literal, so only quoted literals are looked at; command
// ids such as "window.left-half" are ids and not dictionary keys.
const rustFiles = rustSources(rustDir);
const rustKeys = new Set();
// A backend key may be emitted bare ("error.x.y") or with a detail suffix
// ("error.x.y: something went wrong"). Only the key part is a dictionary key.
const rustPattern =
  /"((?:error|notice|builtin)\.[A-Za-z0-9_-]+(?:\.[A-Za-z0-9_-]+)*)(?::[^"]*)?"/g;
for (const file of rustFiles) {
  const text = readFileSync(file, "utf8");
  for (const match of text.matchAll(rustPattern)) {
    rustKeys.add(match[1]);
  }
}

for (const key of [...rustKeys].sort()) {
  if (!(key in baseDict)) {
    errors.push(`rust: the key "${key}" is not in the base dictionary`);
  }
}

// The plugin runtime sends stable keys for the wording it owns, so they have
// to exist in the dictionary as well.
const pluginRuntimeDir = path.resolve(__dirname, "../plugin-runtime/src");
const runtimeKeys = new Set();
const runtimePattern =
  /"((?:error|notice|builtin|plugin)\.[A-Za-z0-9_]+(?:\.[A-Za-z0-9_]+)*)"/g;
if (existsSync(pluginRuntimeDir)) {
  for (const name of readdirSync(pluginRuntimeDir)) {
    if (!name.endsWith(".js") || name.endsWith(".test.mjs")) continue;
    const text = readFileSync(path.join(pluginRuntimeDir, name), "utf8");
    for (const match of text.matchAll(runtimePattern)) {
      runtimeKeys.add(match[1]);
    }
  }
}

for (const key of [...runtimeKeys].sort()) {
  if (!(key in baseDict)) {
    errors.push(`plugin-runtime: the key "${key}" is not in the base dictionary`);
  }
}

// The front end maps the window layout ids to dictionary keys; every one of
// those keys has to exist as well.
const layoutMap = path.resolve(__dirname, "../src/windowLayout.ts");
if (existsSync(layoutMap)) {
  const text = readFileSync(layoutMap, "utf8");
  for (const match of text.matchAll(/"(window\.action\.[A-Za-z0-9_]+)"/g)) {
    if (!(match[1] in baseDict)) {
      errors.push(`src/windowLayout.ts: the key "${match[1]}" is not in the base dictionary`);
    }
  }
}

if (errors.length > 0) {
  console.error("[check:i18n] FAILED:");
  for (const err of errors) {
    console.error(`  - ${err}`);
  }
  process.exit(1);
}

console.log(
  `[check:i18n] OK (${files.length} locales, ${baseKeys.length} keys aligned, ${rustKeys.size} backend keys, ${runtimeKeys.size} runtime keys resolved)`,
);
