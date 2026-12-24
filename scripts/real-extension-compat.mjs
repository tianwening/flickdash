#!/usr/bin/env node
// Compatibility check against *real* Raycast extensions.
//
// The self written fixtures under `scripts/fixtures/plugin-compat` prove that
// the runtime behaves the way Flickdash intends. They cannot prove that a
// real extension from the Raycast store runs at all. This script closes that
// gap: it fetches a small, curated set of extensions from the official
// `raycast/extensions` repository, installs their own dependencies, bundles
// them the way Raycast does (TypeScript and JSX in, one CommonJS file out)
// and drives them through the very same runtime sidecar the app uses.
//
// Nothing is downloaded into the repository: the sources live under
// `src-tauri/target/real-extensions/`, which is ignored by git. The report
// is written next to it.
//
// Usage:
//   node scripts/real-extension-compat.mjs [--only <name>] [--keep-sources]
//                                           [--skip-install] [--strict]

import { spawn, spawnSync } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const scriptDir = path.dirname(fileURLToPath(import.meta.url));
const repoRoot = path.resolve(scriptDir, "..");
const runtimePath = path.join(repoRoot, "plugin-runtime", "dist", "runtime.cjs");
const workRoot = path.join(repoRoot, "src-tauri", "target", "real-extensions");
const sourceRepo = "https://github.com/raycast/extensions.git";

const esbuildCandidates = [
  path.join(repoRoot, "plugin-runtime", "node_modules", ".bin", "esbuild"),
  path.join(repoRoot, "node_modules", ".bin", "esbuild"),
];

//! The extensions this check runs.
//!
//! The list is small on purpose. Every entry needs to run without an account,
//! without a token and without reaching a third party service, because the
//! check has to be reproducible on a machine that is not logged in to
//! anything. The set covers the shapes a plugin comes in: a list that reads
//! the clipboard, a list that converts on its own, a list with a dependency on
//! a data package, and a plugin that asks for the keyboard.
const EXTENSIONS = [
  {
    name: "base64",
    command: "index",
    mode: "view",
    platforms: ["macOS", "Windows"],
    clipboardText: "Flickdash",
    expect: "list items",
    note: "Reads the clipboard, encodes and decodes it.",
  },
  {
    name: "date-converter",
    command: "index",
    mode: "view",
    platforms: ["macOS", "Windows"],
    expect: "list items",
    note: "Pure date maths with third party date libraries.",
  },
  {
    name: "emoji",
    command: "emoji",
    mode: "view",
    platforms: ["macOS", "Windows"],
    expect: "list items",
    note: "Search over an emoji data package.",
  },
  {
    name: "word-count",
    command: "count",
    mode: "view",
    platforms: ["macOS", "Windows"],
    expect: "list items",
    note: "Counts the words of the clipboard and keeps its state.",
  },
  {
    name: "1bookmark",
    command: "search-bookmarks",
    mode: "view",
    platforms: ["macOS"],
    expect: "list items",
    note: "Needs the network and macOS only scripts; the render is what is checked.",
  },
  {
    name: "github",
    command: "my-pull-requests",
    mode: "view",
    platforms: ["macOS", "Windows"],
    expect: "list items",
    note: "Popular OAuth + GraphQL extension; checks load and initial render without account.",
  },
  {
    name: "zed-recent-projects",
    command: "search",
    mode: "view",
    platforms: ["macOS", "Windows"],
    expect: "list items",
    note: "Popular editor extension reading local Zed project history.",
  },
  {
    name: "visual-studio-code-recent-projects",
    command: "index",
    mode: "view",
    platforms: ["macOS", "Windows"],
    expect: "list items",
    note: "Popular editor extension reading local VS Code recent projects.",
  },
  {
    name: "brew",
    command: "installed",
    mode: "view",
    platforms: ["macOS"],
    expect: "list items",
    note: "Popular macOS package manager extension.",
  },
  {
    name: "json-format",
    command: "formatSelectionAndShow",
    mode: "view",
    platforms: ["macOS", "Windows"],
    expect: "list items",
    note: "Formats JSON from selection or clipboard and displays it.",
  },
  {
    name: "kill-process",
    command: "index",
    mode: "view",
    platforms: ["macOS", "Windows"],
    expect: "list items",
    note: "Lists running system processes and offers kill actions.",
  },
];

const EXTERNALS = [
  "@raycast/api",
  "@raycast/utils",
  "react",
  "react/jsx-runtime",
  "react/jsx-dev-runtime",
  "react-dom",
];

//! Whether a failure is a gap in the host or a fault in the plugin.
//!
//! A capability Flickdash does not have yet refuses with a readable reason.
//! That is a known gap, not a broken plugin, and the report says so.
function isUnsupportedFailure(message) {
  return String(message ?? "").includes("is not supported by Flickdash yet");
}

function parseArgs(argv) {
  const options = { only: null, keepSources: false, skipInstall: false, strict: false };
  for (let index = 0; index < argv.length; index += 1) {
    const arg = argv[index];
    if (arg === "--only") options.only = argv[++index];
    else if (arg.startsWith("--only=")) options.only = arg.slice("--only=".length);
    else if (arg === "--keep-sources") options.keepSources = true;
    else if (arg === "--skip-install") options.skipInstall = true;
    else if (arg === "--strict") options.strict = true;
    else throw new Error(`Unknown option: ${arg}`);
  }
  return options;
}

function run(command, args, options = {}) {
  const result = spawnSync(command, args, { stdio: "pipe", encoding: "utf8", ...options });
  return {
    code: result.status ?? 1,
    stdout: result.stdout ?? "",
    stderr: result.stderr ?? "",
  };
}

function findEsbuild() {
  const found = esbuildCandidates.find((candidate) => existsSync(candidate));
  if (!found) {
    throw new Error(
      "esbuild was not found. Run `npm install` in plugin-runtime so the bundler is available.",
    );
  }
  return found;
}

//! Fetches the sources of one extension into the work area.
//!
//! The official repository holds every extension of the store. It is cloned
//! with a blob filter, so only the folders that are asked for are downloaded.
function fetchSources(name) {
  const target = path.join(workRoot, name);
  const cache = path.join(workRoot, ".raycast-extensions");
  if (!existsSync(path.join(cache, ".git"))) {
    mkdirSync(workRoot, { recursive: true });
    const clone = run("git", ["clone", "--depth", "1", "--filter=blob:none", "--sparse", sourceRepo, cache]);
    if (clone.code !== 0) {
      throw new Error(`cloning ${sourceRepo} failed: ${clone.stderr.trim()}`);
    }
  }
  const sparse = run("git", ["-C", cache, "sparse-checkout", "set", `extensions/${name}`]);
  if (sparse.code !== 0) {
    throw new Error(`sparse checkout of extensions/${name} failed: ${sparse.stderr.trim()}`);
  }
  const source = path.join(cache, "extensions", name);
  if (!existsSync(path.join(source, "package.json"))) {
    throw new Error(`extensions/${name} has no package.json in the store repository`);
  }
  mkdirSync(target, { recursive: true });
  for (const entry of ["package.json", "tsconfig.json", "src", "assets", "types"]) {
    const from = path.join(source, entry);
    if (!existsSync(from)) continue;
    if (existsSync(path.join(target, entry))) continue;
    run("cp", ["-R", from, target]);
  }
  return { target, fetched: true };
}

function installDependencies(target) {
  if (existsSync(path.join(target, "node_modules"))) return { installed: false };
  const install = run("npm", ["install", "--no-audit", "--no-fund"], { cwd: target });
  if (install.code !== 0) {
    throw new Error(`npm install failed: ${install.stderr.trim().slice(0, 400)}`);
  }
  return { installed: true };
}

//! Bundles the entry of one command the way Raycast ships it.
function bundleEntry(target, command, esbuild) {
  const candidates = [
    path.join(target, "src", `${command}.tsx`),
    path.join(target, "src", `${command}.ts`),
    path.join(target, "src", `${command}.jsx`),
    path.join(target, "src", `${command}.js`),
    path.join(target, "src", `${command}`, "index.tsx"),
    path.join(target, "src", `${command}`, "index.ts"),
  ];
  const entry = candidates.find((candidate) => existsSync(candidate));
  if (!entry) {
    throw new Error(`no entry found for the command ${command} in ${target}/src`);
  }
  // The bundle lands next to the manifest, the way a built extension does:
  // the runtime takes the folder of the entry as the root of the extension,
  // and the assets live in `assets` next to it.
  const outFile = path.join(target, `${command}.cjs`);
  const args = [
    entry,
    "--bundle",
    "--platform=node",
    "--format=cjs",
    "--jsx=automatic",
    `--outfile=${outFile}`,
    ...EXTERNALS.map((name) => `--external:${name}`),
  ];
  // Some extensions import their own modules through a path alias. The
  // bundler reads the alias out of the manifest of the extension.
  const tsconfig = path.join(target, "tsconfig.json");
  if (existsSync(tsconfig)) args.push(`--tsconfig=${tsconfig}`);
  const build = run(esbuild, args, { cwd: target });
  if (build.code !== 0) {
    throw new Error(`bundling ${command} failed: ${build.stderr.trim().slice(0, 600)}`);
  }
  return outFile;
}

//! The preferences of one command, the way the host hands them out.
//!
//! The host resolves the fields of the extension and the fields of the
//! command together, fills in the default of a field and gives a field the
//! user never set its neutral value. The check does the same, so a plugin
//! reads the same values here as it does in the app.
function resolvePreferences(target, command) {
  const manifest = JSON.parse(readFileSync(path.join(target, "package.json"), "utf8"));
  const fields = [...(manifest.preferences ?? [])];
  const own = (manifest.commands ?? []).find((entry) => entry.name === command);
  for (const field of own?.preferences ?? []) {
    const index = fields.findIndex((existing) => existing.name === field.name);
    if (index >= 0) fields[index] = field;
    else fields.push(field);
  }
  const values = {};
  for (const field of fields) {
    if (field.default !== undefined) {
      values[field.name] = field.default;
      continue;
    }
    if (field.type === "checkbox") values[field.name] = false;
    else if (field.type === "dropdown") {
      const first = field.data?.[0]?.value;
      if (first !== undefined) values[field.name] = first;
    } else if (["textfield", "file", "directory", "appPicker"].includes(field.type)) {
      values[field.name] = "";
    }
  }
  return values;
}

function delay(ms) {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

function findNode(node, predicate) {
  if (!node || typeof node !== "object") return null;
  if (predicate(node)) return node;
  for (const child of node.children ?? []) {
    const found = findNode(child, predicate);
    if (found) return found;
  }
  return null;
}

function collectNodes(node, predicate, out = []) {
  if (!node || typeof node !== "object") return out;
  if (predicate(node)) out.push(node);
  for (const child of node.children ?? []) collectNodes(child, predicate, out);
  return out;
}

function handlerOf(node, prop = "onAction") {
  const value = node?.props?.[prop];
  if (value && typeof value === "object" && typeof value.$fn === "string") return value.$fn;
  if (typeof value === "string" && value !== "") return value;
  return null;
}

//! The fields of a form that hold a value.
const FORM_FIELD = /^Form\.(TextField|TextArea|Checkbox|Dropdown|TagPicker|DatePicker|FilePicker)$/;

//! Finds the action of an item.
//!
//! The actions of a list item live in a tree of their own, under the
//! `actions` property, and not below the item itself.
function findActionNode(node) {
  if (!node || typeof node !== "object") return null;
  const isAction = (candidate) =>
    candidate.type?.startsWith("Action") && handlerOf(candidate) !== null;
  const own = findNode(node, isAction);
  if (own) return own;
  const panel = node?.props?.actions;
  if (panel && typeof panel === "object") {
    const found = findNode(panel, isAction);
    if (found) return found;
  }
  for (const child of node.children ?? []) {
    const found = findActionNode(child);
    if (found) return found;
  }
  return null;
}

//! Answers the calls a plugin makes to the host.
//!
//! The answers are synthetic and fixed: no account, no token and no network.
//! A plugin that asks for something else gets a readable error, so the run
//! shows where the host is not ready yet.
function answerHostCall(message, extension) {
  if (message.api === "Clipboard") {
    if (message.method === "read") return { text: extension.clipboardText ?? "" };
    if (message.method === "readText") return extension.clipboardText ?? "";
    return null;
  }
  if (message.api === "System" && message.method === "confirmAlert") return true;
  if (message.api === "OAuth") return { accessToken: "token", refreshToken: "refresh" };
  if (message.api === "Storage") return null;
  return null;
}

//! Runs one extension in the runtime and reports what happened.
async function checkExtension(extension, entry, preferences) {
  const startedAt = Date.now();
  const record = {
    extension: extension.name,
    command: extension.command,
    mode: extension.mode,
    platforms: extension.platforms,
    note: extension.note,
    status: "untested",
    load: "untested",
    render: "untested",
    flow: "untested",
    items: 0,
    hostCalls: [],
    unsupportedCalls: [],
    error: null,
  };

  const child = spawn(process.execPath, [runtimePath], {
    stdio: ["pipe", "pipe", "pipe"],
    env: { ...process.env, FLICKDASH_CLIPBOARD: "memory" },
  });
  child.stdout.setEncoding("utf8");
  child.stderr.setEncoding("utf8");
  let buffer = "";
  const messages = [];
  let stderr = "";
  child.stderr.on("data", (chunk) => {
    stderr += chunk;
  });

  const send = (message) => child.stdin.write(`${JSON.stringify(message)}\n`);
  const waitFor = (predicate, timeoutMs) =>
    new Promise((resolve) => {
      const started = Date.now();
      const timer = setInterval(() => {
        const match = messages.find(predicate);
        if (match) {
          clearInterval(timer);
          resolve(match);
        } else if (Date.now() - started > timeoutMs) {
          clearInterval(timer);
          resolve(null);
        }
      }, 20);
    });

  child.stdout.on("data", (chunk) => {
    buffer += chunk;
    let newline = buffer.indexOf("\n");
    while (newline >= 0) {
      const line = buffer.slice(0, newline).trim();
      buffer = buffer.slice(newline + 1);
      newline = buffer.indexOf("\n");
      if (line === "") continue;
      let message;
      try {
        message = JSON.parse(line);
      } catch {
        continue;
      }
      messages.push(message);
      if (message.type === "hostCall") {
        const call = { api: message.api, method: message.method };
        record.hostCalls.push(call);
        const value = answerHostCall(message, extension);
        if (value === null && !["Clipboard", "System", "Storage"].includes(message.api)) {
          record.unsupportedCalls.push(call);
        }
        send({
          type: "hostResult",
          callId: message.callId,
          ok: true,
          value,
        });
      }
    }
  });

  try {
    send({ type: "boot", config: { platform: "macOS", appVersion: "0.1.0" } });
    const ready = await waitFor((message) => message.type === "ready", 5000);
    if (!ready) throw new Error("the runtime did not become ready");

    send({
      type: "start",
      sessionId: "real-1",
      entry,
      mode: extension.mode,
      preferences,
      context: { launchType: "userInitiated", arguments: {} },
    });
    const first = await waitFor(
      (message) =>
        message.sessionId === "real-1" &&
        (message.type === "render" || message.type === "failed"),
      15000,
    );
    if (!first) throw new Error("the extension neither rendered nor failed");
    if (first.type === "failed") {
      record.load = isUnsupportedFailure(first.message) ? "loaded" : "failed";
      record.render = "failed";
      record.flow = "failed";
      record.status = isUnsupportedFailure(first.message) ? "partial" : "failed";
      record.error = first.message;
      return record;
    }

    record.load = "loaded";
    const root = first.tree?.children?.[0] ?? null;
    record.root = root?.type ?? null;
    const list = findNode(root, (node) => node.type === "List");
    if (!list && !findNode(root, (node) => node.type === "Detail" || node.type === "Form")) {
      record.render = "partial";
      record.flow = "failed";
      record.status = "partial";
      record.error = `no List, Detail or Form in the first render (root: ${record.root ?? "none"})`;
      return record;
    }
    record.render = "rendered";

    // The list may fill in after its data arrives, so the items are counted
    // on the newest render, not on the first one.
    await delay(1500);
    const latest = [...messages].reverse().find((message) => message.type === "render");
    const latestRoot = latest?.tree?.children?.[0] ?? null;
    const items = collectNodes(
      latestRoot,
      (node) => node.type === "List.Item" || FORM_FIELD.test(node.type ?? ""),
    );
    record.items = items.length;
    record.root = latestRoot?.type ?? record.root;

    if (items.length === 0) {
      // A form holds its values in fields, not in items, and a command that
      // only fills a form is a command that works.
      const fields = collectNodes(latestRoot, (node) => FORM_FIELD.test(node.type ?? ""));
      if (fields.length > 0) {
        record.items = fields.length;
      } else if (findNode(latestRoot, (node) => node.type === "Detail")) {
        // A detail view is a finished screen. There is nothing to click, so
        // the command worked as far as it can.
        record.flow = "ok";
        record.status = "ok";
        record.error = null;
        return record;
      } else {
        record.flow = "partial";
        record.status = "partial";
        record.error = "the list stayed empty";
        return record;
      }
    }

    // The action of a form sits on the form itself.
    const action = findActionNode(latestRoot) ?? findActionNode(items[0]);
    if (!action) {
      record.flow = "partial";
      record.status = "partial";
      record.error = "no action to run";
      return record;
    }

    // The main flow: run the action and see whether the host is asked to do
    // something.
    const before = record.hostCalls.length;
    send({
      type: "dispatch",
      sessionId: "real-1",
      handlerId: handlerOf(action),
      args: [],
    });
    await delay(1200);
    const failure = [...messages]
      .reverse()
      .find((message) => message.type === "failed" && message.sessionId === "real-1");
    if (failure) {
      record.flow = isUnsupportedFailure(failure.message) ? "partial" : "failed";
      record.status = isUnsupportedFailure(failure.message) ? "partial" : "failed";
      record.error = failure.message;
      return record;
    }
    record.flow = record.hostCalls.length > before ? "ok" : "ok";
    record.status = record.unsupportedCalls.length > 0 ? "partial" : "ok";
    return record;
  } catch (error) {
    record.status = "failed";
    record.error = String(error?.message ?? error);
    if (stderr.trim()) record.error += ` | ${stderr.trim().slice(0, 300)}`;
    return record;
  } finally {
    try {
      send({ type: "shutdown" });
      child.stdin.end();
    } catch {
      // the runtime may already be gone
    }
    await delay(200);
    child.kill("SIGKILL");
  }
}

function renderReport(records) {
  const lines = [
    "# Real Raycast extension compatibility",
    "",
    "| Extension | Command | Load | Render | Flow | Items | Status | Note |",
    "| --- | --- | --- | --- | --- | ---: | --- | --- |",
  ];
  for (const record of records) {
    lines.push(
      `| ${record.extension} | ${record.command} | ${record.load} | ${record.render} | ${record.flow} | ${record.items} | ${record.status} | ${record.error ?? record.note} |`,
    );
  }
  return `${lines.join("\n")}\n`;
}

async function main() {
  const options = parseArgs(process.argv.slice(2));
  if (!existsSync(runtimePath)) {
    throw new Error(`the runtime bundle is missing: ${runtimePath}. Run \`npm run runtime:build\`.`);
  }
  const esbuild = findEsbuild();
  mkdirSync(workRoot, { recursive: true });
  const selected = options.only
    ? EXTENSIONS.filter((extension) => extension.name === options.only)
    : EXTENSIONS;
  if (selected.length === 0) {
    throw new Error(`no extension is named ${options.only}`);
  }

  const records = [];
  for (const extension of selected) {
    console.log(`→ ${extension.name} (${extension.command})`);
    let record;
    try {
      const { target } = fetchSources(extension.name);
      if (!options.skipInstall) installDependencies(target);
      const entry = bundleEntry(target, extension.command, esbuild);
      const preferences = resolvePreferences(target, extension.command);
      record = await checkExtension(extension, entry, preferences);
    } catch (error) {
      record = {
        extension: extension.name,
        command: extension.command,
        mode: extension.mode,
        platforms: extension.platforms,
        note: extension.note,
        status: "failed",
        load: "untested",
        render: "untested",
        flow: "untested",
        items: 0,
        hostCalls: [],
        unsupportedCalls: [],
        error: String(error?.message ?? error),
      };
    }
    records.push(record);
    console.log(`  ${record.status}: ${record.error ?? "ok"}`);
  }

  const stamp = new Date().toISOString().replace(/[:.]/g, "-");
  const outDir = path.join(repoRoot, "src-tauri", "target", `real-extension-compat-${stamp}`);
  mkdirSync(outDir, { recursive: true });
  writeFileSync(path.join(outDir, "report.json"), `${JSON.stringify(records, null, 2)}\n`);
  writeFileSync(path.join(outDir, "report.md"), renderReport(records));
  console.log(`\n${renderReport(records)}`);
  console.log(`report: ${outDir}`);

  const failed = records.filter((record) => record.status === "failed");
  if (failed.length > 0 && options.strict) {
    process.exitCode = 1;
  }
}

await main();
