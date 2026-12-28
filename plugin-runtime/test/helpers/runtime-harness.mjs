//! Deterministic harness for the plugin runtime sidecar.
//!
//! Every test here drives the runtime exactly the way the Rust host does: one
//! line of JSON in, lines of JSON out. Nothing touches the system clipboard,
//! the browser or a window, because the runtime only ever *asks* the host to do
//! that with a `hostCall` message. The harness answers those messages itself,
//! so assertions are made against the wire protocol that
//! `src-tauri/crates/core/src/host.rs` validates.
//!
//! The runtime is bundled from `plugin-runtime/src` into a throwaway directory
//! below `src-tauri/target/` instead of using `plugin-runtime/dist/runtime.cjs`,
//! which keeps the tests independent of whatever the last `runtime:build`
//! produced.

import { spawn } from "node:child_process";
import { createHash, randomBytes } from "node:crypto";
import { existsSync, mkdirSync, readFileSync, renameSync } from "node:fs";
import { createRequire } from "node:module";
import path from "node:path";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));

/// `plugin-runtime/`
export const runtimeRoot = path.resolve(here, "../..");
/// repository root
export const repoRoot = path.resolve(runtimeRoot, "..");
/// `plugin-runtime/fixtures/`
///
/// The fixtures live outside `test/` on purpose: `node --test` collects every
/// file below a `test/` directory, and these are plugin sources that only load
/// through the runtime loader (they `require("@raycast/api")`, which the loader
/// shims). Run as test files they would fail for the wrong reason.
export const fixturesDir = path.resolve(here, "../../fixtures");

/// `plugin-runtime/src/`
export const runtimeSrcDir = path.resolve(here, "../../src");

/// Absolute path of a fixture plugin entry.
export function fixture(name) {
  return path.join(fixturesDir, name);
}

/// `plugin-runtime/test/fixtures/`
///
/// The fixtures this batch added live below `test/`, next to the tests that use
/// them. They are plugin sources, not test files: they end in `.cjs`, and
/// `run.mjs` collects only `*.test.mjs`.
export const testFixturesDir = path.resolve(here, "../fixtures");

/// Absolute path of a fixture below `test/fixtures/`.
export function testFixture(name) {
  return path.join(testFixturesDir, name);
}

/// `src-tauri/target/` is the only scratch place the project allows. The runtime
/// itself never reads it: the variables are only there to keep any instance that
/// inherits the environment isolated from user data and the system clipboard.
const dataDir = path.join(repoRoot, "src-tauri", "target", "flickdash-runtime-tests-data");

export function delay(ms) {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

let bundlePromise = null;

/// Bundles `src/main.js` once per test process and returns the entry file.
export function runtimeEntry() {
  if (!bundlePromise) bundlePromise = buildRuntime();
  return bundlePromise;
}

const sources = [
  "api.js", "flickdash.js", "forms.js", "host.js", "icons.js", "loader.js", "main.js", "markdown.js",
  "reconciler.js", "validation.js",
];

/// Hash of everything the bundle depends on.
///
/// The bundle is written below `src-tauri/target/` (the only scratch place the
/// project allows) in a directory named after this hash, so a second run reuses
/// it instead of leaving another copy behind, and a change in `src/` gets its own
/// directory instead of racing with a run that is still using the old one.
function bundleKey() {
  const digest = createHash("sha256");
  for (const name of sources) {
    digest.update(name);
    digest.update(readFileSync(path.join(runtimeSrcDir, name)));
  }
  digest.update(readFileSync(path.join(runtimeRoot, "package.json")));
  return digest.digest("hex").slice(0, 16);
}

async function buildRuntime() {
  const prebuilt = path.join(runtimeRoot, "dist/runtime.cjs");
  const requireFromRuntime = createRequire(path.join(runtimeRoot, "package.json"));
  let esbuild;
  try {
    esbuild = requireFromRuntime("esbuild");
  } catch {
    // esbuild is a devDependency of the runtime; without it the checked out
    // bundle is the only thing that can be tested.
    if (existsSync(prebuilt)) return prebuilt;
    throw new Error(`neither esbuild nor ${prebuilt} is available`);
  }

  const scratch = path.join(
    repoRoot,
    "src-tauri",
    "target",
    `flickdash-runtime-tests-${bundleKey()}`,
  );
  const outfile = path.join(scratch, "runtime.cjs");
  if (existsSync(outfile)) return outfile;
  mkdirSync(scratch, { recursive: true });
  // Several test files run in parallel processes and share the directory, so the
  // bundle is written under a private name and moved into place: a reader either
  // sees no file or a complete one.
  const temporary = path.join(
    scratch,
    `runtime.${process.pid}.${randomBytes(4).toString("hex")}.cjs`,
  );
  await esbuild.build({
    entryPoints: [path.join(runtimeSrcDir, "main.js")],
    outfile: temporary,
    bundle: true,
    platform: "node",
    format: "cjs",
    target: "node20",
    minify: false,
    legalComments: "none",
    logLevel: "silent",
  });
  renameSync(temporary, outfile);
  return outfile;
}

/// Starts the runtime sidecar and waits for `ready`.
export async function startRuntime({ config = { platform: "macOS", appVersion: "0.1.0" } } = {}) {
  const entry = await runtimeEntry();
  const child = spawn(process.execPath, [entry], {
    cwd: runtimeRoot,
    stdio: ["pipe", "pipe", "pipe"],
    env: {
      ...process.env,
      // Isolated state, as required for any instance started by an agent: no
      // user data directory, no system clipboard. Storage and clipboard calls
      // are answered by the harness, so nothing is written anywhere.
      FLICKDASH_DATA_DIR: dataDir,
      FLICKDASH_CLIPBOARD: "memory",
    },
  });
  const runtime = new Runtime(child);
  runtime.send({ type: "boot", config });
  await runtime.waitFor((message) => message.type === "ready", "ready");
  return runtime;
}

export class Runtime {
  constructor(child) {
    this.child = child;
    this.messages = [];
    this.stderr = [];
    this.exitCode = null;
    this.exited = false;
    this.waiters = [];

    this.exit = new Promise((resolve) => {
      child.on("exit", (code, signal) => {
        this.exited = true;
        this.exitCode = code ?? signal;
        resolve(this.exitCode);
      });
    });

    this.#pump(child.stdout, (message) => this.#record(message));
    this.#pump(child.stderr, (line) => this.stderr.push(line));
  }

  #pump(stream, onValue) {
    let buffer = "";
    stream.setEncoding("utf8");
    stream.on("data", (chunk) => {
      buffer += chunk;
      let index = buffer.indexOf("\n");
      while (index >= 0) {
        const line = buffer.slice(0, index).trim();
        buffer = buffer.slice(index + 1);
        if (line !== "") {
          if (stream === this.child.stderr) onValue(line);
          else onValue(this.#parse(line));
        }
        index = buffer.indexOf("\n");
      }
    });
  }

  #parse(line) {
    try {
      return JSON.parse(line);
    } catch {
      // A runtime that writes something unparseable must not break the harness.
      return { type: "unparseable", raw: line };
    }
  }

  #record(message) {
    this.messages.push(message);
    for (const waiter of [...this.waiters]) {
      if (waiter.from >= this.messages.length) continue;
      if (waiter.predicate(message)) {
        this.waiters.splice(this.waiters.indexOf(waiter), 1);
        waiter.resolve(message);
      }
    }
  }

  /// Writes one host message, exactly like `HostMessage` in `protocol.rs`.
  send(message) {
    if (this.exited) throw new Error(`runtime already exited (${this.exitCode})`);
    this.child.stdin.write(`${JSON.stringify(message)}\n`);
  }

  /// Resolves with the first message matching `predicate`. Messages recorded
  /// before index `from` are skipped, so a wait means "the next render", never
  /// "any render this session ever produced".
  waitFor(predicate, label, timeoutMs = 10000, from = 0) {
    const seen = this.messages.slice(from).find(predicate);
    if (seen) return Promise.resolve(seen);
    return new Promise((resolve, reject) => {
      const waiter = {
        predicate,
        from,
        timer: null,
        resolve: (message) => {
          clearTimeout(waiter.timer);
          resolve(message);
        },
      };
      waiter.timer = setTimeout(() => {
        this.waiters.splice(this.waiters.indexOf(waiter), 1);
        reject(new Error(`timed out waiting for ${label}\n${this.report()}`));
      }, timeoutMs);
      this.waiters.push(waiter);
    });
  }

  /// Waits `quietMs` and fails when a *new* message matches `predicate`. Only
  /// messages recorded from now on are considered, so the history of the session
  /// (an earlier render or host call) never trips the assertion.
  async waitForQuiet(predicate, quietMs, label) {
    const mark = this.messages.length;
    const deadline = Date.now() + quietMs;
    for (;;) {
      const match = this.messages.slice(mark).find(predicate);
      if (match) {
        throw new Error(`unexpected ${label}: ${JSON.stringify(match)}\n${this.report()}`);
      }
      if (this.exited) {
        throw new Error(`runtime exited (${this.exitCode}) while waiting for quiet ${label}`);
      }
      if (Date.now() >= deadline) return;
      await delay(10);
    }
  }

  hostCalls(filter = () => true) {
    return this.messages.filter((message) => message.type === "hostCall" && filter(message));
  }

  /// Waits for a host call and answers it, so a handler can continue.
  ///
  /// Host calls are searched in the whole history on purpose: each one carries a
  /// unique `callId`, so "the first call that matches and was not answered yet"
  /// is unambiguous, unlike renders which replace each other.
  async call(filter, label, { value = null, ok = true, error = undefined } = {}) {
    const message = await this.waitFor(
      (candidate) => candidate.type === "hostCall" && filter(candidate),
      label,
    );
    this.respond(message.callId, { ok, value, error });
    return message;
  }

  /// Waits for the next host call matching `filter`, ignoring the history, and
  /// answers it with `response` (successful by default).
  async nextCall(filter, label, response = { ok: true, value: null }) {
    const from = this.mark();
    const message = await this.waitFor(
      (candidate) => candidate.type === "hostCall" && filter(candidate),
      label,
      10000,
      from,
    );
    this.respond(message.callId, response);
    return message;
  }

  respond(callId, { ok = true, value = null, error } = {}) {
    this.send({ type: "hostResult", callId, ok, value, error });
  }

  /// Starts a session and waits for its first render.
  async startView({ sessionId, entry, context = {}, ...rest }) {
    const from = this.mark();
    this.send({
      type: "start",
      sessionId,
      entry,
      mode: "view",
      context: { launchType: "userInitiated", arguments: {}, ...context },
      ...rest,
    });
    await this.waitFor(
      (message) =>
        (message.type === "render" && message.sessionId === sessionId) ||
        (message.type === "failed" && message.sessionId === sessionId),
      `first render of ${sessionId}`,
      10000,
      from,
    );
    const failed = this.messages.slice(from).find(
      (message) => message.type === "failed" && message.sessionId === sessionId,
    );
    if (failed) throw new Error(`session ${sessionId} failed: ${failed.message}`);
    return sessionId;
  }

  /// Starts a no-view session; the caller drives it to `finished`.
  startCommand({ sessionId, entry, context = {} }) {
    this.send({
      type: "start",
      sessionId,
      entry,
      mode: "no-view",
      context: { launchType: "userInitiated", arguments: {}, ...context },
    });
    return sessionId;
  }

  dispatch(sessionId, handlerId, args = []) {
    this.send({ type: "dispatch", sessionId, handlerId, args });
  }

  popNavigation(sessionId) {
    this.send({ type: "popNavigation", sessionId });
  }

  stop(sessionId) {
    this.send({ type: "stop", sessionId });
  }

  renders(sessionId) {
    return this.messages.filter(
      (message) => message.type === "render" && message.sessionId === sessionId,
    );
  }

  lastRender(sessionId) {
    const all = this.renders(sessionId);
    if (all.length === 0) throw new Error(`no render for session ${sessionId}`);
    return all[all.length - 1].tree;
  }

  /// Waits for a render of `sessionId` satisfying `predicate`.
  ///
  /// `from` limits the search to messages recorded at or after that index, which
  /// is what makes a stack assertion deterministic: after a pop back to the root
  /// the tree looks exactly like the first render, so without the mark the old
  /// message would satisfy the wait immediately.
  async renderWhen(sessionId, predicate, label, from = 0) {
    const message = await this.waitFor(
      (candidate) =>
        candidate.type === "render" && candidate.sessionId === sessionId && predicate(candidate.tree),
      label,
      10000,
      from,
    );
    return message.tree;
  }

  /// Index used as the `from` mark of a following wait.
  mark() {
    return this.messages.length;
  }

  /// Runs `act` and waits for the render it causes.
  async afterRender(sessionId, act, predicate, label) {
    const from = this.mark();
    await act();
    return this.renderWhen(sessionId, predicate, label, from);
  }

  failures(sessionId) {
    return this.messages.filter(
      (message) => message.type === "failed" && (sessionId === undefined || message.sessionId === sessionId),
    );
  }

  /// Asserts that nothing unhandled escaped the sidecar.
  ///
  /// `main.js` turns an uncaught exception or an unhandled rejection into a
  /// `failed` message, so a session that dies quietly is not enough: the text of
  /// the rejection has to be absent from stderr as well.
  assertClean(label = "runtime state") {
    const noisy = this.stderr.filter((line) =>
      /UnhandledPromiseRejection|uncaughtException|UnhandledPromiseRejectionWarning|DeprecationWarning|ExperimentalWarning/.test(
        line,
      ),
    );
    if (noisy.length > 0) {
      throw new Error(`${label}: runtime wrote ${JSON.stringify(noisy)}\n${this.report()}`);
    }
    if (this.exited) {
      throw new Error(`${label}: runtime exited (${this.exitCode})\n${this.report()}`);
    }
    if (this.messages.some((message) => message.type === "unparseable")) {
      throw new Error(`${label}: runtime wrote a line that is not JSON\n${this.report()}`);
    }
  }

  report() {
    const lines = [
      `messages: ${JSON.stringify(this.messages, null, 1).slice(0, 3000)}`,
      `stderr: ${this.stderr.join(" | ").slice(0, 1500)}`,
    ];
    return lines.join("\n");
  }

  async close() {
    for (const waiter of this.waiters) clearTimeout(waiter.timer);
    this.waiters.length = 0;
    if (!this.exited) {
      this.send({ type: "shutdown" });
      const exited = await Promise.race([this.exit, delay(3000).then(() => null)]);
      if (exited === null) this.child.kill("SIGKILL");
      await this.exit;
    }
  }
}

// -- render tree helpers -----------------------------------------------------
//
// These mirror `src/pluginTree.ts` on purpose: the tests assert the depth and
// the action handles the launcher UI derives from the very same tree.

export function walk(node, visit) {
  if (!node) return;
  visit(node);
  for (const child of node.children ?? []) walk(child, visit);
}

export function screens(tree) {
  return (tree.children ?? []).filter((node) => node.type === "__screen");
}

/// Number of screens on the navigation stack, never below one.
export function navigationDepth(tree) {
  return Math.max(screens(tree).length, 1);
}

export function activeScreen(tree) {
  const all = screens(tree);
  if (all.length === 0) return tree.children?.[0] ?? null;
  return all.find((node) => node.props.active === true) ?? all[all.length - 1];
}

export function rootComponent(screen) {
  return screen?.children?.[0] ?? null;
}

export function collectItems(root, types = ["List.Item", "Grid.Item"]) {
  const items = [];
  const visit = (node) => {
    if (types.includes(node.type)) {
      items.push(node);
      return;
    }
    for (const child of node.children ?? []) visit(child);
  };
  if (root) visit(root);
  return items;
}

export function handlerOf(node, prop) {
  const value = node?.props?.[prop];
  if (value && typeof value === "object" && !Array.isArray(value)) {
    return typeof value.$fn === "string" ? value.$fn : null;
  }
  return null;
}

export function nodeProp(node, prop) {
  const value = node?.props?.[prop];
  if (value && typeof value === "object" && !Array.isArray(value)) {
    if (typeof value.type === "string" && Array.isArray(value.children)) return value;
  }
  return null;
}

export function actionsOf(node) {
  const panel = nodeProp(node, "actions");
  if (!panel) return [];
  const actions = [];
  walk(panel, (candidate) => {
    if (candidate.type === "Action") actions.push(candidate);
  });
  return actions;
}

/// The action with `title` in the panel of `item`, or null.
export function findActionOfItem(item, title) {
  return actionsOf(item).find((candidate) => candidate.props.title === title) ?? null;
}

/// Items of the active screen, which is what the launcher shows.
export function visibleItems(tree) {
  return collectItems(rootComponent(activeScreen(tree)));
}

export function findItem(tree, title) {
  return (
    visibleItems(tree).find((item) => item.props.title === title) ??
    collectItems(rootComponent(screens(tree)[0])).find((item) => item.props.title === title) ??
    null
  );
}

/// First action with `title`, looking at `roots` (every screen by default).
export function findAction(tree, title, roots = screens(tree)) {
  let found = null;
  for (const root of roots) {
    walk(root, (node) => {
      if (found) return;
      for (const action of actionsOf(node)) {
        if (action.props.title === title) {
          found = action;
          return;
        }
      }
    });
  }
  return found;
}

/// Handler id of the action with `title` on the *active* screen. This is the set
/// the launcher is allowed to offer, because the other screens stay mounted but
/// are not visible.
export function activeActionHandler(tree, title) {
  const screen = activeScreen(tree);
  return handlerOf(findAction(tree, title, screen ? [screen] : []), "onAction");
}

/// Handler id of the action with `title` on the item with `itemTitle`.
export function itemActionHandler(tree, itemTitle, actionTitle) {
  const item = findItem(tree, itemTitle);
  if (!item) return null;
  return handlerOf(findActionOfItem(item, actionTitle), "onAction");
}

/// Every handler id published by the tree, in document order, without repeats.
export function handlerIds(tree) {
  const ids = [];
  walk({ children: tree?.children ?? [], type: "#root", props: {} }, (node) => {
    collectHandles(node.props, ids);
  });
  return ids;
}

function collectHandles(value, ids) {
  if (!value || typeof value !== "object") return;
  if (Array.isArray(value)) {
    for (const item of value) collectHandles(item, ids);
    return;
  }
  if (typeof value.$fn === "string") {
    ids.push(value.$fn);
    return;
  }
  for (const child of value.children ?? []) collectHandles(child, ids);
  for (const [key, item] of Object.entries(value)) {
    if (key !== "children") collectHandles(item, ids);
  }
}
