#!/usr/bin/env node
// Plugin compatibility report runner for Flickdash.
//
// Drives the repository's plugin runtime sidecar over its JSON-lines wire
// protocol against local self-written fixtures, writes JSON and Markdown
// reports under `src-tauri/target/`, and cleans up all child processes.

import { spawn } from "node:child_process";
import { existsSync, mkdirSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const scriptDir = path.dirname(fileURLToPath(import.meta.url));
const repoRoot = path.resolve(scriptDir, "..");
const defaultRuntimePath = path.join(repoRoot, "plugin-runtime", "dist", "runtime.cjs");
const defaultFixtureDir = path.join(scriptDir, "fixtures", "plugin-compat");
const defaultDataDir = path.join(repoRoot, "src-tauri", "target", "plugin-compat-data");

const STATUS_ENUM = Object.freeze([
  "loaded",
  "rendered",
  "ok",
  "partial",
  "failed",
  "unsupported",
  "untested",
]);

const STATUS_LABELS = Object.freeze({
  loaded: "loaded (加载)",
  rendered: "rendered (渲染)",
  ok: "ok (主流程通过)",
  partial: "partial (部分可用)",
  failed: "failed (失败)",
  unsupported: "unsupported (平台不支持)",
  untested: "untested (未测)",
});

function printHelp() {
  console.log(`Usage: node scripts/plugin-compat.mjs [options]

Options:
  --out-dir <path>      Output directory for report.json and report.md
                        (default: src-tauri/target/plugin-compat-<timestamp>)
  --runtime <path>      Path to plugin runtime bundle
                        (default: plugin-runtime/dist/runtime.cjs)
  --fixture-dir <path>  Directory containing fixture plugin subdirectories
                        (default: scripts/fixtures/plugin-compat)
  --help, -h            Show this help message and exit

Status enum:
  ${STATUS_ENUM.join(", ")}

Notes:
  - Refuses to write reports into /tmp or /private/tmp.
  - Exits with code 1 if any unexpected "failed" status occurs.
  - Simulated-platform checks are explicitly tagged with simulated: true / 模拟平台.`);
}

function formatTimestamp(date = new Date()) {
  return date.toISOString().replace(/[:.]/g, "-");
}

function isTmpPath(targetPath) {
  const resolved = path.resolve(targetPath);
  return (
    resolved === "/tmp" ||
    resolved.startsWith("/tmp/") ||
    resolved === "/private/tmp" ||
    resolved.startsWith("/private/tmp/")
  );
}

function parseArgs(argv) {
  const options = {
    outDir: path.join(repoRoot, "src-tauri", "target", `plugin-compat-${formatTimestamp()}`),
    runtimePath: defaultRuntimePath,
    fixtureDir: defaultFixtureDir,
    help: false,
  };

  for (let index = 0; index < argv.length; index += 1) {
    const arg = argv[index];
    if (arg === "--help" || arg === "-h") {
      options.help = true;
    } else if (arg === "--out-dir") {
      const value = argv[++index];
      if (!value) throw new Error("--out-dir requires a path");
      options.outDir = path.resolve(value);
    } else if (arg.startsWith("--out-dir=")) {
      options.outDir = path.resolve(arg.slice("--out-dir=".length));
    } else if (arg === "--runtime") {
      const value = argv[++index];
      if (!value) throw new Error("--runtime requires a path");
      options.runtimePath = path.resolve(value);
    } else if (arg.startsWith("--runtime=")) {
      options.runtimePath = path.resolve(arg.slice("--runtime=".length));
    } else if (arg === "--fixture-dir") {
      const value = argv[++index];
      if (!value) throw new Error("--fixture-dir requires a path");
      options.fixtureDir = path.resolve(value);
    } else if (arg.startsWith("--fixture-dir=")) {
      options.fixtureDir = path.resolve(arg.slice("--fixture-dir=".length));
    } else {
      throw new Error(`Unknown option: ${arg}`);
    }
  }

  if (isTmpPath(options.outDir)) {
    throw new Error(`Refusing to write report under /tmp: ${options.outDir}`);
  }

  return options;
}

function normalizePlatform(raw) {
  const value = String(raw || "").trim().toLowerCase();
  if (value === "darwin" || value === "macos" || value === "mac") return "macOS";
  if (value === "win32" || value === "windows" || value === "win") return "windows";
  if (value === "linux") return "linux";
  return String(raw || "unknown");
}

function platformMatches(declaredPlatforms, targetPlatform) {
  if (!Array.isArray(declaredPlatforms) || declaredPlatforms.length === 0) return true;
  const target = normalizePlatform(targetPlatform);
  return declaredPlatforms.some((entry) => normalizePlatform(entry) === target);
}

function delay(ms) {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

class RuntimeClient {
  constructor(child) {
    this.child = child;
    this.pid = child.pid ?? null;
    this.messages = [];
    this.stderr = [];
    this.waiters = [];
    this.exited = false;
    this.exitCode = null;
    this.exitPromise = new Promise((resolve) => {
      child.once("exit", (code, signal) => {
        this.exited = true;
        this.exitCode = code ?? signal ?? 0;
        resolve(this.exitCode);
      });
    });
    this.#pump(child.stdout, (line) => {
      let parsed;
      try {
        parsed = JSON.parse(line);
      } catch {
        parsed = { type: "unparseable", raw: line };
      }
      this.#record(parsed);
    });
    this.#pump(child.stderr, (line) => {
      this.stderr.push(line);
    });
  }

  #pump(stream, onLine) {
    let buffer = "";
    stream.setEncoding("utf8");
    stream.on("data", (chunk) => {
      buffer += chunk;
      let newline = buffer.indexOf("\n");
      while (newline >= 0) {
        const line = buffer.slice(0, newline).trim();
        buffer = buffer.slice(newline + 1);
        if (line !== "") onLine(line);
        newline = buffer.indexOf("\n");
      }
    });
  }

  #record(message) {
    this.messages.push(message);
    for (let index = this.waiters.length - 1; index >= 0; index -= 1) {
      const waiter = this.waiters[index];
      if (this.messages.length - 1 < waiter.from) continue;
      if (waiter.predicate(message)) {
        this.waiters.splice(index, 1);
        clearTimeout(waiter.timer);
        waiter.resolve(message);
      }
    }
  }

  mark() {
    return this.messages.length;
  }

  send(message) {
    if (this.exited) throw new Error(`runtime already exited (${this.exitCode})`);
    this.child.stdin.write(`${JSON.stringify(message)}\n`);
  }

  respondHostCall(callId, { ok = true, value = null, error = undefined } = {}) {
    this.send({ type: "hostResult", callId, ok, value, error });
  }

  waitFor(predicate, label, timeoutMs = 8000, from = 0) {
    const already = this.messages.slice(from).find(predicate);
    if (already) return Promise.resolve(already);
    return new Promise((resolve, reject) => {
      const waiter = {
        predicate,
        from,
        resolve,
        timer: setTimeout(() => {
          const pos = this.waiters.indexOf(waiter);
          if (pos >= 0) this.waiters.splice(pos, 1);
          reject(new Error(`timed out waiting for ${label}`));
        }, timeoutMs),
      };
      this.waiters.push(waiter);
    });
  }

  async waitForWithAutoHostCalls(sessionId, predicate, label, recordedHostCalls, timeoutMs = 8000, from = 0) {
    const answered = new Set();
    let confirmCount = 0;
    const deadline = Date.now() + timeoutMs;
    while (Date.now() < deadline) {
      for (const message of this.messages.slice(from)) {
        if (
          message.type === "hostCall" &&
          message.sessionId === sessionId &&
          !answered.has(message.callId)
        ) {
          answered.add(message.callId);
          recordedHostCalls.push({
            api: message.api,
            method: message.method,
            args: message.args ?? [],
          });
          let value = null;
          if (message.api === "System" && message.method === "confirmAlert") {
            confirmCount += 1;
            value = confirmCount === 1;
          } else if (message.api === "OAuth" && message.method === "getTokens") {
            value = { accessToken: "synthetic-token-1", refreshToken: "synthetic-refresh-1" };
          }
          this.respondHostCall(message.callId, { ok: true, value });
        }
      }
      const match = this.messages.slice(from).find(predicate);
      if (match) return match;
      if (this.exited) {
        throw new Error(`runtime exited (${this.exitCode}) waiting for ${label}`);
      }
      await delay(15);
    }
    throw new Error(`timed out waiting for ${label}`);
  }

  async shutdown() {
    if (this.exited) return this.exitCode;
    try {
      this.send({ type: "shutdown" });
    } catch {
      // ignore write errors if process is already closing
    }
    try {
      this.child.stdin.end();
    } catch {
      // ignore
    }
    const graceful = await Promise.race([
      this.exitPromise.then(() => true),
      delay(1500).then(() => false),
    ]);
    if (!graceful && !this.exited) {
      this.child.kill("SIGTERM");
      const afterTerm = await Promise.race([
        this.exitPromise.then(() => true),
        delay(1000).then(() => false),
      ]);
      if (!afterTerm && !this.exited) {
        this.child.kill("SIGKILL");
        await this.exitPromise;
      }
    }
    return this.exitCode;
  }
}

const activeClients = new Set();

async function startRuntime(runtimePath, config) {
  mkdirSync(defaultDataDir, { recursive: true });
  const child = spawn(process.execPath, [runtimePath], {
    cwd: path.dirname(runtimePath),
    stdio: ["pipe", "pipe", "pipe"],
    env: {
      ...process.env,
      FLICKDASH_DATA_DIR: defaultDataDir,
      FLICKDASH_CLIPBOARD: "memory",
    },
  });
  const client = new RuntimeClient(child);
  activeClients.add(client);
  client.exitPromise.finally(() => activeClients.delete(client));
  client.send({ type: "boot", config });
  await client.waitFor((message) => message.type === "ready", "ready");
  return client;
}

async function cleanupAllClients() {
  const clients = [...activeClients];
  await Promise.all(clients.map((client) => client.shutdown()));
}

function findNode(node, predicate) {
  if (!node || typeof node !== "object") return null;
  if (predicate(node)) return node;
  const children = Array.isArray(node.children) ? node.children : [];
  for (const child of children) {
    const found = findNode(child, predicate);
    if (found) return found;
  }
  return null;
}

function collectNodes(node, predicate, out = []) {
  if (!node || typeof node !== "object") return out;
  if (predicate(node)) out.push(node);
  const children = Array.isArray(node.children) ? node.children : [];
  for (const child of children) {
    collectNodes(child, predicate, out);
  }
  return out;
}

function activeScreen(tree) {
  const children = Array.isArray(tree?.children) ? tree.children : [];
  const screens = children.filter((node) => node.type === "__screen");
  if (screens.length === 0) return children[0] ?? tree;
  return screens.find((node) => node.props?.active === true) ?? screens[screens.length - 1];
}

function rootOfActiveScreen(tree) {
  const screen = activeScreen(tree);
  return screen?.type === "__screen" ? screen.children?.[0] ?? null : screen;
}

function handlerOf(node, prop = "onAction") {
  const value = node?.props?.[prop];
  if (value && typeof value === "object" && !Array.isArray(value) && typeof value.$fn === "string") {
    return value.$fn;
  }
  if (typeof value === "string" && value !== "") return value;
  return null;
}

function nodeProp(node, prop) {
  const value = node?.props?.[prop];
  if (
    value &&
    typeof value === "object" &&
    !Array.isArray(value) &&
    typeof value.type === "string" &&
    Array.isArray(value.children)
  ) {
    return value;
  }
  return null;
}

function findActionInNode(node, { titleIncludes = null } = {}) {
  const panel = nodeProp(node, "actions");
  if (!panel) return null;
  const action = findNode(panel, (candidate) => {
    if (candidate.type !== "Action" && !candidate.type?.startsWith("Action.")) return false;
    const handlerId = handlerOf(candidate, "onAction");
    if (!handlerId) return false;
    if (titleIncludes && !String(candidate.props?.title || "").includes(titleIncludes)) return false;
    return true;
  });
  return action ? { node: action, handlerId: handlerOf(action, "onAction") } : null;
}

function findActionHandler(root, { type = null, titleIncludes = null } = {}) {
  const action = findNode(root, (node) => {
    if (type && node.type !== type) return false;
    if (!node.type?.startsWith("Action") && node.type !== "MenuBarExtra.Item") return false;
    const handlerId = handlerOf(node, "onAction");
    if (!handlerId) return false;
    if (titleIncludes && !String(node.props?.title || "").includes(titleIncludes)) return false;
    return true;
  });
  return action ? { node: action, handlerId: handlerOf(action, "onAction") } : null;
}

function discoverFixtures(fixtureDir) {
  if (!existsSync(fixtureDir)) {
    throw new Error(`Fixture directory not found: ${fixtureDir}`);
  }
  const fixtures = [];
  const entries = readdirSync(fixtureDir, { withFileTypes: true }).sort((left, right) =>
    left.name.localeCompare(right.name),
  );
  for (const entry of entries) {
    if (!entry.isDirectory()) continue;
    const manifestPath = path.join(fixtureDir, entry.name, "package.json");
    if (!existsSync(manifestPath)) continue;
    const manifest = JSON.parse(readFileSync(manifestPath, "utf8"));
    fixtures.push({
      dir: path.join(fixtureDir, entry.name),
      manifestPath,
      manifest,
    });
  }
  return fixtures;
}

async function runViewCheck({ runtimePath, entry, platform, sessionId, expectedSimulated }) {
  const startedAt = Date.now();
  const hostCalls = [];
  let client = null;
  let load = "untested";
  let render = "untested";
  let flow = "untested";
  let status = "untested";
  const notes = [];
  let error = null;

  try {
    client = await startRuntime(runtimePath, { platform, appVersion: "0.1.0" });
    const startMark = client.mark();
    client.send({
      type: "start",
      sessionId,
      entry,
      mode: "view",
      context: { launchType: "userInitiated", arguments: {} },
    });
    const first = await client.waitForWithAutoHostCalls(
      sessionId,
      (message) =>
        message.sessionId === sessionId &&
        (message.type === "render" || message.type === "failed"),
      `first render of ${sessionId}`,
      hostCalls,
      8000,
      startMark,
    );
    if (first.type === "failed") {
      load = "failed";
      render = "failed";
      flow = "failed";
      status = "failed";
      error = first.message;
      return { load, render, flow, status, hostCalls, notes, error, durationMs: Date.now() - startedAt };
    }

    load = "loaded";
    const firstRoot = rootOfActiveScreen(first.tree);
    const listItems = collectNodes(firstRoot, (node) => node.type === "List.Item");
    if (!findNode(firstRoot, (node) => node.type === "List")) {
      render = "partial";
      flow = "failed";
      status = "failed";
      error = "Expected List root node in first render";
      return { load, render, flow, status, hostCalls, notes, error, durationMs: Date.now() - startedAt };
    }
    render = "rendered";
    notes.push(`Initial List rendered with ${listItems.length} item(s).`);

    if (expectedSimulated) {
      flow = "ok";
      status = "ok";
      notes.push("Simulated platform runtime load and List render succeeded.");
      return { load, render, flow, status, hostCalls, notes, error, durationMs: Date.now() - startedAt };
    }

    const pushAction = listItems.length > 0
      ? findActionInNode(listItems[0], { titleIncludes: "Open Detail" })
      : null;
    if (!pushAction) {
      flow = "partial";
      status = "partial";
      notes.push("No Action.Push handler found; skipped Detail navigation step.");
      return { load, render, flow, status, hostCalls, notes, error, durationMs: Date.now() - startedAt };
    }

    const detailMark = client.mark();
    client.send({ type: "dispatch", sessionId, handlerId: pushAction.handlerId, args: [] });
    const detailRender = await client.waitForWithAutoHostCalls(
      sessionId,
      (message) =>
        message.sessionId === sessionId &&
        (message.type === "render" || message.type === "failed"),
      `detail render of ${sessionId}`,
      hostCalls,
      8000,
      detailMark,
    );
    if (detailRender.type === "failed") {
      flow = "failed";
      status = "failed";
      error = detailRender.message;
      return { load, render, flow, status, hostCalls, notes, error, durationMs: Date.now() - startedAt };
    }
    const detailRoot = rootOfActiveScreen(detailRender.tree);
    if (!findNode(detailRoot, (node) => node.type === "Detail")) {
      flow = "failed";
      status = "failed";
      error = "Expected Detail node after Action.Push";
      return { load, render, flow, status, hostCalls, notes, error, durationMs: Date.now() - startedAt };
    }
    notes.push("Detail view pushed and rendered.");

    const toastAction = findActionInNode(detailRoot, { titleIncludes: "Mark Reviewed" });
    if (toastAction) {
      const actionMark = client.mark();
      client.send({ type: "dispatch", sessionId, handlerId: toastAction.handlerId, args: [] });
      await client.waitForWithAutoHostCalls(
        sessionId,
        (message) =>
          message.sessionId === sessionId &&
          message.type === "hostCall" &&
          message.method === "showToast",
        `showToast hostCall from ${sessionId}`,
        hostCalls,
        8000,
        actionMark,
      );
      notes.push("Detail action dispatched System.showToast hostCall.");
    }

    const popMark = client.mark();
    client.send({ type: "popNavigation", sessionId });
    const popped = await client.waitForWithAutoHostCalls(
      sessionId,
      (message) =>
        message.sessionId === sessionId &&
        (message.type === "render" || message.type === "failed"),
      `pop navigation render of ${sessionId}`,
      hostCalls,
      8000,
      popMark,
    );
    const poppedRoot = popped.type === "render" ? rootOfActiveScreen(popped.tree) : null;
    if (popped.type === "failed" || !findNode(poppedRoot, (node) => node.type === "List")) {
      flow = "failed";
      status = "failed";
      error = popped.type === "failed" ? popped.message : "Expected List node after popNavigation";
      return { load, render, flow, status, hostCalls, notes, error, durationMs: Date.now() - startedAt };
    }
    notes.push("popNavigation returned to List view.");

    flow = "ok";
    status = "ok";
  } catch (err) {
    if (load === "untested") load = "failed";
    if (render === "untested") render = "failed";
    flow = "failed";
    status = "failed";
    error = err instanceof Error ? err.message : String(err);
  } finally {
    if (client) {
      try {
        if (!client.exited) client.send({ type: "stop", sessionId });
      } catch {
        // ignore
      }
      await client.shutdown();
    }
  }

  return { load, render, flow, status, hostCalls, notes, error, durationMs: Date.now() - startedAt };
}

async function runNoViewCheck({ runtimePath, entry, platform, sessionId }) {
  const startedAt = Date.now();
  const hostCalls = [];
  let client = null;
  let load = "untested";
  const render = "untested";
  let flow = "untested";
  let status = "untested";
  const notes = [];
  let error = null;

  try {
    client = await startRuntime(runtimePath, { platform, appVersion: "0.1.0" });
    const startMark = client.mark();
    client.send({
      type: "start",
      sessionId,
      entry,
      mode: "no-view",
      context: { launchType: "userInitiated", arguments: {} },
      preferences: sessionId.includes("password-pref") ? { apiToken: "synthetic-secret" } : undefined,
    });
    const done = await client.waitForWithAutoHostCalls(
      sessionId,
      (message) =>
        message.sessionId === sessionId &&
        (message.type === "finished" || message.type === "failed"),
      `finish of ${sessionId}`,
      hostCalls,
      8000,
      startMark,
    );
    if (done.type === "failed") {
      load = "failed";
      flow = "failed";
      status = "failed";
      error = done.message;
    } else {
      load = "loaded";
      const callMethods = hostCalls.map((call) => `${call.api}.${call.method}`);
      notes.push(`no-view command finished; hostCalls: ${callMethods.join(", ") || "none"}.`);
      notes.push("Render dimension is untested (N/A for no-view commands).");
      flow = "ok";
      status = "ok";
    }
  } catch (err) {
    load = "failed";
    flow = "failed";
    status = "failed";
    error = err instanceof Error ? err.message : String(err);
  } finally {
    if (client) {
      await client.shutdown();
    }
  }

  return { load, render, flow, status, hostCalls, notes, error, durationMs: Date.now() - startedAt };
}

async function runMenuBarCheck({ runtimePath, entry, platform, sessionId }) {
  const startedAt = Date.now();
  const hostCalls = [];
  let client = null;
  let load = "untested";
  let render = "untested";
  let flow = "untested";
  let status = "untested";
  const notes = [];
  let error = null;

  try {
    client = await startRuntime(runtimePath, { platform, appVersion: "0.1.0" });
    const startMark = client.mark();
    client.send({
      type: "start",
      sessionId,
      entry,
      mode: "menu-bar",
      context: { launchType: "userInitiated", arguments: {} },
    });
    const first = await client.waitForWithAutoHostCalls(
      sessionId,
      (message) =>
        message.sessionId === sessionId &&
        (message.type === "render" || message.type === "failed"),
      `first MenuBarExtra render of ${sessionId}`,
      hostCalls,
      8000,
      startMark,
    );
    if (first.type === "failed") {
      load = "failed";
      render = "failed";
      flow = "failed";
      status = "failed";
      error = first.message;
      return { load, render, flow, status, hostCalls, notes, error, durationMs: Date.now() - startedAt };
    }

    load = "loaded";
    const menuRoot = findNode(first.tree, (node) => node.type === "MenuBarExtra");
    const menuItems = collectNodes(first.tree, (node) => node.type === "MenuBarExtra.Item");
    if (!menuRoot) {
      render = "failed";
      flow = "failed";
      status = "failed";
      error = "Expected MenuBarExtra node in render tree";
      return { load, render, flow, status, hostCalls, notes, error, durationMs: Date.now() - startedAt };
    }
    render = "rendered";
    notes.push(`Runtime rendered MenuBarExtra with ${menuItems.length} item(s).`);

    const itemAction = findActionHandler(first.tree, { type: "MenuBarExtra.Item" });
    if (itemAction) {
      const actionMark = client.mark();
      client.send({ type: "dispatch", sessionId, handlerId: itemAction.handlerId, args: [] });
      await client.waitForWithAutoHostCalls(
        sessionId,
        (message) =>
          message.sessionId === sessionId &&
          message.type === "hostCall" &&
          message.method === "showToast",
        `MenuBarExtra.Item hostCall from ${sessionId}`,
        hostCalls,
        8000,
        actionMark,
      );
      notes.push("MenuBarExtra.Item onAction dispatched System.showToast.");
    }

    notes.push(
      "Capability boundary: runtime supports MenuBarExtra tree/actions, but Flickdash host/frontend does not yet render a native system menu-bar surface.",
    );
    flow = "partial";
    status = "partial";
  } catch (err) {
    if (load === "untested") load = "failed";
    if (render === "untested") render = "failed";
    flow = "failed";
    status = "failed";
    error = err instanceof Error ? err.message : String(err);
  } finally {
    if (client) {
      try {
        if (!client.exited) client.send({ type: "stop", sessionId });
      } catch {
        // ignore
      }
      await client.shutdown();
    }
  }

  return { load, render, flow, status, hostCalls, notes, error, durationMs: Date.now() - startedAt };
}

function renderMarkdown(report) {
  const lines = [];
  lines.push("# Plugin Compatibility Report");
  lines.push("");
  lines.push(`- Generated: \`${report.generatedAt}\``);
  lines.push(`- Host platform: \`${report.hostPlatform}\` (\`${report.nodePlatform}\`)`);
  lines.push(`- Node version: \`${report.nodeVersion}\``);
  lines.push(`- Runtime: \`${report.runtimePath}\``);
  lines.push(`- Fixtures dir: \`${report.fixtureDir}\``);
  lines.push(`- Active child processes at exit: \`${report.processCleanup.activeChildCount}\``);
  lines.push(`- Unexpected failures: \`${report.summary.unexpectedFailures}\``);
  lines.push("");

  if (report.entries.some((entry) => entry.simulated)) {
    lines.push("> **模拟平台说明**: 下表中标记为 **`模拟平台`** (`simulated: true`) 的记录是在当前宿主机上模拟目标平台配置执行的结果，不代表目标平台真实运行验证。");
    lines.push("");
  }

  lines.push("## Summary");
  lines.push("");
  lines.push("| 插件 | 版本 | 命令 | 模式 | 平台 | 模拟 | 加载 | 渲染 | 主流程 | 状态 | 说明 |");
  lines.push("| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |");
  for (const entry of report.entries) {
    const simLabel = entry.simulated ? "**模拟平台**" : "实测";
    const summaryNote = entry.error
      ? entry.error.replace(/\s+/g, " ").slice(0, 120)
      : (entry.notes[entry.notes.length - 1] || "").replace(/\s+/g, " ").slice(0, 120);
    lines.push(
      `| \`${entry.plugin}\` | \`${entry.version}\` | \`${entry.command}\` | \`${entry.mode}\` | \`${entry.platform}\` | ${simLabel} | \`${entry.load}\` | \`${entry.render}\` | \`${entry.flow}\` | \`${entry.status}\` | ${summaryNote} |`,
    );
  }

  lines.push("");
  lines.push("## Status Counts");
  lines.push("");
  for (const status of STATUS_ENUM) {
    lines.push(`- \`${status}\` (${STATUS_LABELS[status]}): ${report.summary.counts[status] ?? 0}`);
  }

  lines.push("");
  lines.push("## Details");
  lines.push("");
  for (const entry of report.entries) {
    const simSuffix = entry.simulated ? " — **模拟平台 (`simulated: true`)**" : "";
    lines.push(`### ${entry.plugin}@${entry.version} / ${entry.command} (${entry.platform})${simSuffix}`);
    lines.push("");
    lines.push(`- Mode: \`${entry.mode}\``);
    lines.push(`- Declared platforms: \`${entry.declaredPlatforms.join(", ") || "all"}\``);
    lines.push(`- Simulated: \`${entry.simulated}\``);
    lines.push(`- Dimensions: load=\`${entry.load}\`, render=\`${entry.render}\`, flow=\`${entry.flow}\`, status=\`${entry.status}\``);
    lines.push(`- Duration: \`${entry.durationMs} ms\``);
    if (entry.hostCalls.length > 0) {
      const calls = entry.hostCalls.map((call) => `${call.api}.${call.method}`).join(", ");
      lines.push(`- Host calls: \`${calls}\``);
    }
    if (entry.error) {
      lines.push(`- Error: \`${entry.error.replace(/\n/g, " ")}\``);
    }
    for (const note of entry.notes) {
      lines.push(`- Note: ${note}`);
    }
    lines.push("");
  }

  return `${lines.join("\n")}\n`;
}

async function main() {
  const options = parseArgs(process.argv.slice(2));
  if (options.help) {
    printHelp();
    return;
  }

  if (!existsSync(options.runtimePath)) {
    throw new Error(`Plugin runtime not found at ${options.runtimePath}`);
  }

  const hostPlatform = normalizePlatform(process.platform);
  const fixtures = discoverFixtures(options.fixtureDir);
  const entries = [];

  const onSignal = async (signal) => {
    await cleanupAllClients();
    process.stderr.write(`Aborted on ${signal}; cleaned up runtime child processes.\n`);
    process.exit(130);
  };
  process.once("SIGINT", () => void onSignal("SIGINT"));
  process.once("SIGTERM", () => void onSignal("SIGTERM"));

  try {
    for (const fixture of fixtures) {
      const { manifest } = fixture;
      const pluginName = manifest.name || path.basename(fixture.dir);
      const pluginVersion = manifest.version || "0.0.0";
      const commands = Array.isArray(manifest.commands) ? manifest.commands : [];

      for (const command of commands) {
        const commandName = command.name || "default";
        const mode = command.mode || "view";
        const declaredPlatforms = command.platforms ?? manifest.platforms ?? [];
        const entryFile = path.join(fixture.dir, command.entry || "index.cjs");
        const supportedOnHost = platformMatches(declaredPlatforms, hostPlatform);

        if (!supportedOnHost) {
          entries.push({
            plugin: pluginName,
            version: pluginVersion,
            command: commandName,
            mode,
            platform: hostPlatform,
            declaredPlatforms,
            simulated: false,
            load: "unsupported",
            render: "unsupported",
            flow: "unsupported",
            status: "unsupported",
            durationMs: 0,
            hostCalls: [],
            notes: [
              `Declared platforms [${declaredPlatforms.join(", ")}] do not include host platform ${hostPlatform}.`,
            ],
            error: null,
          });

          const simTargetRaw = declaredPlatforms[0];
          const simTarget = normalizePlatform(simTargetRaw);
          if (mode === "view") {
            const simResult = await runViewCheck({
              runtimePath: options.runtimePath,
              entry: entryFile,
              platform: simTarget,
              sessionId: `${pluginName}-${commandName}-sim-${simTarget}`,
              expectedSimulated: true,
            });
            entries.push({
              plugin: pluginName,
              version: pluginVersion,
              command: commandName,
              mode,
              platform: `${simTarget} (模拟平台)`,
              declaredPlatforms,
              simulated: true,
              simulatedTargetPlatform: simTarget,
              simulatedLabel: "模拟平台",
              ...simResult,
            });
          } else {
            entries.push({
              plugin: pluginName,
              version: pluginVersion,
              command: commandName,
              mode,
              platform: `${simTarget} (模拟平台)`,
              declaredPlatforms,
              simulated: true,
              simulatedTargetPlatform: simTarget,
              simulatedLabel: "模拟平台",
              load: "untested",
              render: "untested",
              flow: "untested",
              status: "untested",
              durationMs: 0,
              hostCalls: [],
              notes: ["Simulated execution not run for this mode."],
              error: null,
            });
          }
          continue;
        }

        let result;
        const sessionId = `${pluginName}-${commandName}-${hostPlatform}`;
        if (mode === "view") {
          result = await runViewCheck({
            runtimePath: options.runtimePath,
            entry: entryFile,
            platform: hostPlatform,
            sessionId,
            expectedSimulated: false,
          });
        } else if (mode === "no-view") {
          result = await runNoViewCheck({
            runtimePath: options.runtimePath,
            entry: entryFile,
            platform: hostPlatform,
            sessionId,
          });
        } else if (mode === "menu-bar") {
          result = await runMenuBarCheck({
            runtimePath: options.runtimePath,
            entry: entryFile,
            platform: hostPlatform,
            sessionId,
          });
        } else {
          result = {
            load: "unsupported",
            render: "unsupported",
            flow: "unsupported",
            status: "unsupported",
            durationMs: 0,
            hostCalls: [],
            notes: [`Unsupported command mode: ${mode}`],
            error: null,
          };
        }

        entries.push({
          plugin: pluginName,
          version: pluginVersion,
          command: commandName,
          mode,
          platform: hostPlatform,
          declaredPlatforms,
          simulated: false,
          ...result,
        });
      }
    }
  } finally {
    await cleanupAllClients();
  }

  const counts = Object.fromEntries(STATUS_ENUM.map((status) => [status, 0]));
  let unexpectedFailures = 0;
  for (const entry of entries) {
    counts[entry.status] = (counts[entry.status] ?? 0) + 1;
    if (entry.status === "failed") {
      unexpectedFailures += 1;
    }
  }

  const report = {
    schemaVersion: 1,
    generatedAt: new Date().toISOString(),
    hostPlatform,
    nodePlatform: process.platform,
    nodeVersion: process.version,
    runtimePath: path.relative(repoRoot, options.runtimePath) || options.runtimePath,
    fixtureDir: path.relative(repoRoot, options.fixtureDir) || options.fixtureDir,
    statusEnum: [...STATUS_ENUM],
    summary: {
      totalEntries: entries.length,
      unexpectedFailures,
      counts,
    },
    processCleanup: {
      activeChildCount: activeClients.size,
      cleaned: activeClients.size === 0,
    },
    entries,
  };

  mkdirSync(options.outDir, { recursive: true });
  const jsonPath = path.join(options.outDir, "report.json");
  const mdPath = path.join(options.outDir, "report.md");
  writeFileSync(jsonPath, `${JSON.stringify(report, null, 2)}\n`, "utf8");
  writeFileSync(mdPath, renderMarkdown(report), "utf8");

  console.log(`Plugin compat report written:`);
  console.log(`  JSON: ${jsonPath}`);
  console.log(`  MD:   ${mdPath}`);
  console.log(
    `  Summary: ${entries.length} entries, unexpectedFailures=${unexpectedFailures}, activeChildCount=${activeClients.size}`,
  );

  if (unexpectedFailures > 0) {
    process.exitCode = 1;
  }
}

main().catch(async (error) => {
  await cleanupAllClients();
  console.error(`plugin-compat failed: ${error instanceof Error ? error.message : String(error)}`);
  process.exit(1);
});
