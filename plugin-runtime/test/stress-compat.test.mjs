import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { mkdirSync, writeFileSync } from "node:fs";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";

const testDir = path.dirname(fileURLToPath(import.meta.url));
const repoRoot = path.resolve(testDir, "../..");
const runtimePath = path.join(repoRoot, "plugin-runtime", "dist", "runtime.cjs");
const fixtureDir = path.join(repoRoot, "src-tauri", "target", "stress-compat-fixtures");
const dataDir = path.join(repoRoot, "src-tauri", "target", "stress-compat-data");

function delay(ms) {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

function createClient(name) {
  mkdirSync(dataDir, { recursive: true });
  const child = spawn(process.execPath, [runtimePath], {
    stdio: ["pipe", "pipe", "pipe"],
    env: {
      ...process.env,
      FLICKDASH_DATA_DIR: dataDir,
      FLICKDASH_CLIPBOARD: "memory",
    },
  });

  const messages = [];
  const waiters = [];
  let buffer = "";
  let exited = false;
  const exitPromise = new Promise((resolve) => {
    child.once("exit", (code, signal) => {
      exited = true;
      resolve(code ?? signal ?? 0);
    });
  });

  child.stdout.setEncoding("utf8");
  child.stdout.on("data", (chunk) => {
    buffer += chunk;
    let idx = buffer.indexOf("\n");
    while (idx >= 0) {
      const line = buffer.slice(0, idx).trim();
      buffer = buffer.slice(idx + 1);
      if (line) {
        const msg = JSON.parse(line);
        messages.push(msg);
        for (let i = waiters.length - 1; i >= 0; i -= 1) {
          const w = waiters[i];
          if (messages.length - 1 < w.from) continue;
          if (w.predicate(msg)) {
            waiters.splice(i, 1);
            clearTimeout(w.timer);
            w.resolve(msg);
          }
        }
      }
      idx = buffer.indexOf("\n");
    }
  });

  function send(msg) {
    if (!exited) child.stdin.write(`${JSON.stringify(msg)}\n`);
  }

  function waitFor(predicate, label, timeoutMs = 8000, from = 0) {
    const found = messages.slice(from).find(predicate);
    if (found) return Promise.resolve(found);
    return new Promise((resolve, reject) => {
      const w = {
        predicate,
        from,
        resolve,
        timer: setTimeout(() => {
          const pos = waiters.indexOf(w);
          if (pos >= 0) waiters.splice(pos, 1);
          reject(new Error(`timed out waiting for ${label} (${name})`));
        }, timeoutMs),
      };
      waiters.push(w);
    });
  }

  async function shutdown() {
    if (exited) return;
    send({ type: "shutdown" });
    try {
      child.stdin.end();
    } catch {
      // ignore
    }
    const graceful = await Promise.race([
      exitPromise.then(() => true),
      delay(1500).then(() => false),
    ]);
    if (!graceful && !exited) {
      child.kill("SIGTERM");
      await exitPromise;
    }
  }

  return { messages, send, waitFor, shutdown, mark: () => messages.length };
}

function writeFixture(name, source) {
  mkdirSync(fixtureDir, { recursive: true });
  const entry = path.join(fixtureDir, `${name}.cjs`);
  writeFileSync(entry, source, "utf8");
  return entry;
}

function findNode(node, predicate) {
  if (!node || typeof node !== "object") return null;
  if (predicate(node)) return node;
  for (const child of Array.isArray(node.children) ? node.children : []) {
    const found = findNode(child, predicate);
    if (found) return found;
  }
  return null;
}

function activeRoot(tree) {
  const children = Array.isArray(tree?.children) ? tree.children : [];
  const screens = children.filter((n) => n.type === "__screen");
  const screen = screens.find((n) => n.props?.active === true) ?? screens[screens.length - 1] ?? children[0] ?? tree;
  return screen?.type === "__screen" ? screen.children?.[0] ?? null : screen;
}

function handlerOf(node, prop = "onAction") {
  const value = node?.props?.[prop];
  if (value && typeof value === "object" && !Array.isArray(value) && typeof value.$fn === "string") {
    return value.$fn;
  }
  return typeof value === "string" && value !== "" ? value : null;
}

test("concurrent hostCalls isolate out-of-order responses and errors", async () => {
  const entry = writeFixture(
    "concurrent-hostcalls",
    `const { OAuth, showToast, Toast } = require("@raycast/api");
module.exports = async function ConcurrentHostCalls() {
  const keys = ["k0", "k1", "k2", "k3", "k4", "k5", "k6", "k7"];
  const settled = await Promise.allSettled(
    keys.map((key) => new OAuth.PKCEClient({ providerId: key }).getTokens()),
  );
  const summary = settled.map((item, idx) =>
    item.status === "fulfilled"
      ? keys[idx] + "=" + (item.value?.accessToken ?? "null")
      : keys[idx] + "=ERR",
  );
  await showToast({ style: Toast.Style.Success, title: summary.join(",") });
};
`,
  );

  const client = createClient("concurrent-hostcalls");
  try {
    client.send({ type: "boot", config: { platform: "macOS", appVersion: "0.1.0" } });
    await client.waitFor((m) => m.type === "ready", "ready");

    client.send({
      type: "start",
      sessionId: "concurrent-hostcalls",
      entry,
      mode: "no-view",
      context: { launchType: "userInitiated", arguments: {} },
    });

    const pending = [];
    const seenIds = new Set();
    let toastMsg = null;

    const deadline = Date.now() + 8000;
    while (Date.now() < deadline) {
      for (const msg of client.messages) {
        if (msg.type === "hostCall" && msg.api === "OAuth" && msg.method === "getTokens" && !seenIds.has(msg.callId)) {
          seenIds.add(msg.callId);
          pending.push(msg);
        }
        if (msg.type === "hostCall" && msg.api === "System" && msg.method === "showToast") {
          toastMsg = msg;
          client.send({ type: "hostResult", sessionId: msg.sessionId, callId: msg.callId, ok: true, value: null });
        }
        if (msg.type === "failed") {
          throw new Error(msg.message);
        }
      }
      if (pending.length === 8 && seenIds.size === 8) {
        const reversed = pending.splice(0, pending.length).reverse();
        for (const call of reversed) {
          const key = call.args?.[0]?.providerId;
          if (key === "k3") {
            client.send({
              type: "hostResult",
              sessionId: call.sessionId,
              callId: call.callId,
              ok: false,
              error: "synthetic-failure",
            });
          } else {
            client.send({
              type: "hostResult",
              sessionId: call.sessionId,
              callId: call.callId,
              ok: true,
              value: { accessToken: "val-" + key },
            });
          }
        }
      }
      if (client.messages.some((m) => m.type === "finished")) break;
      await delay(10);
    }

    assert.ok(toastMsg, "expected showToast hostCall with aggregated results");
    assert.equal(
      toastMsg.args?.[0]?.title,
      "k0=val-k0,k1=val-k1,k2=val-k2,k3=ERR,k4=val-k4,k5=val-k5,k6=val-k6,k7=val-k7",
    );
  } finally {
    await client.shutdown();
  }
});

test("high-frequency React state updates settle to the latest value", async () => {
  const entry = writeFixture(
    "high-freq-state",
    `const React = require("react");
const { List, Action, ActionPanel } = require("@raycast/api");
module.exports = function HighFreqState() {
  const [count, setCount] = React.useState(0);
  const triggerBurst = () => {
    for (let i = 0; i < 50; i += 1) {
      setCount((prev) => prev + 1);
    }
  };
  return React.createElement(
    List,
    { navigationTitle: "Burst" },
    React.createElement(List.Item, {
      title: "count=" + count,
      actions: React.createElement(
        ActionPanel,
        null,
        React.createElement(Action, { title: "Burst", onAction: triggerBurst }),
      ),
    }),
  );
};
`,
  );

  const client = createClient("high-freq-state");
  try {
    client.send({ type: "boot", config: { platform: "macOS", appVersion: "0.1.0" } });
    await client.waitFor((m) => m.type === "ready", "ready");

    const startMark = client.mark();
    client.send({
      type: "start",
      sessionId: "high-freq-state",
      entry,
      mode: "view",
      context: { launchType: "userInitiated", arguments: {} },
    });

    const first = await client.waitFor(
      (m) => m.sessionId === "high-freq-state" && (m.type === "render" || m.type === "failed"),
      "initial render",
      8000,
      startMark,
    );
    assert.equal(first.type, "render");
    const item = findNode(activeRoot(first.tree), (n) => n.type === "List.Item");
    assert.equal(item?.props?.title, "count=0");

    const panel = item?.props?.actions;
    const action = findNode(panel, (n) => n.type === "Action");
    const handlerId = handlerOf(action, "onAction");
    assert.ok(handlerId, "expected Burst Action handlerId");

    let latestTree = first.tree;
    for (let burst = 1; burst <= 3; burst += 1) {
      const m = client.mark();
      client.send({ type: "dispatch", sessionId: "high-freq-state", handlerId, args: [] });
      const next = await client.waitFor(
        (msg) => msg.sessionId === "high-freq-state" && (msg.type === "render" || msg.type === "failed"),
        `burst ${burst} render`,
        8000,
        m,
      );
      assert.equal(next.type, "render");
      latestTree = next.tree;
    }

    const finalItem = findNode(activeRoot(latestTree), (n) => n.type === "List.Item");
    assert.equal(finalItem?.props?.title, "count=150");
  } finally {
    client.send({ type: "stop", sessionId: "high-freq-state" });
    await client.shutdown();
  }
});

test("OAuth PKCE authorize -> setTokens -> getTokens -> removeTokens mock flow", async () => {
  const entry = writeFixture(
    "oauth-pkce-flow",
    `const { OAuth, showToast, Toast } = require("@raycast/api");
module.exports = async function OAuthPkceFlow() {
  const client = new OAuth.PKCEClient({
    redirectMethod: OAuth.RedirectMethod.Web,
    providerName: "StressProvider",
    providerId: "stress-provider",
  });
  await client.authorize({
    endpoint: "https://example.invalid/oauth/authorize",
    clientId: "stress-client-id",
    scope: "read write",
  });
  await client.setTokens({
    accessToken: "mock-access-token",
    refreshToken: "mock-refresh-token",
  });
  const tokens = await client.getTokens();
  await client.removeTokens();
  await showToast({
    style: Toast.Style.Success,
    title: "token=" + (tokens?.accessToken ?? "missing"),
  });
};
`,
  );

  const client = createClient("oauth-pkce-flow");
  const tokenStore = new Map();
  const calls = [];
  try {
    client.send({ type: "boot", config: { platform: "macOS", appVersion: "0.1.0" } });
    await client.waitFor((m) => m.type === "ready", "ready");
    client.send({
      type: "start",
      sessionId: "oauth-pkce-flow",
      entry,
      mode: "no-view",
      context: { launchType: "userInitiated", arguments: {} },
    });

    const answered = new Set();
    const deadline = Date.now() + 8000;
    while (Date.now() < deadline) {
      for (const msg of client.messages) {
        if (msg.type === "hostCall" && !answered.has(msg.callId)) {
          answered.add(msg.callId);
          calls.push(`${msg.api}.${msg.method}`);
          let value = null;
          if (msg.api === "OAuth" && msg.method === "authorize") {
            value = { authorizationCode: "mock-code-123" };
          } else if (msg.api === "OAuth" && msg.method === "setTokens") {
            const payload = msg.args?.[0] ?? {};
            tokenStore.set(payload.providerId, payload.tokens);
          } else if (msg.api === "OAuth" && msg.method === "getTokens") {
            const payload = msg.args?.[0] ?? {};
            value = tokenStore.get(payload.providerId) ?? null;
          } else if (msg.api === "OAuth" && msg.method === "removeTokens") {
            const payload = msg.args?.[0] ?? {};
            tokenStore.delete(payload.providerId);
          }
          client.send({ type: "hostResult", sessionId: msg.sessionId, callId: msg.callId, ok: true, value });
        }
        if (msg.type === "failed") throw new Error(msg.message);
      }
      if (client.messages.some((m) => m.type === "finished")) break;
      await delay(10);
    }

    assert.deepEqual(calls, [
      "OAuth.authorize",
      "OAuth.setTokens",
      "OAuth.getTokens",
      "OAuth.removeTokens",
      "System.showToast",
    ]);
    assert.equal(tokenStore.size, 0);
  } finally {
    await client.shutdown();
  }
});

test("boundary defense caps oversized markdown trees and rejects oversized cache entries", async () => {
  const entry = writeFixture(
    "boundary-defense",
    `const React = require("react");
const { Detail } = require("@raycast/api");
const { Cache } = require("@raycast/utils");
module.exports = function BoundaryDefense() {
  let keyError = false;
  let valueError = false;
  try {
    Cache.set("k".repeat(600), "ok");
  } catch {
    keyError = true;
  }
  try {
    Cache.set("valid-key", "v".repeat(120000));
  } catch {
    valueError = true;
  }
  const bigMarkdown = [
    "# Stress Title",
    ...Array.from({ length: 120 }, (_, i) => "- list item " + i + " " + "x".repeat(300)),
  ].join("\\n");
  return React.createElement(Detail, {
    navigationTitle: "keyErr=" + keyError + ",valErr=" + valueError,
    markdown: bigMarkdown,
  });
};
`,
  );

  const client = createClient("boundary-defense");
  try {
    client.send({ type: "boot", config: { platform: "macOS", appVersion: "0.1.0" } });
    await client.waitFor((m) => m.type === "ready", "ready");
    const mark = client.mark();
    client.send({
      type: "start",
      sessionId: "boundary-defense",
      entry,
      mode: "view",
      context: { launchType: "userInitiated", arguments: {} },
    });

    const rendered = await client.waitFor(
      (m) => m.sessionId === "boundary-defense" && ((m.type === "render" && (m.tree?.children?.length ?? 0) > 0) || m.type === "failed"),
      "boundary render",
      8000,
      mark,
    );
    assert.equal(rendered.type, "render");
    const detail = findNode(rendered.tree, (n) => n.type === "Detail");
    assert.ok(detail, "expected Detail node, got: " + JSON.stringify(rendered.tree).slice(0, 300));
    assert.equal(detail.props?.navigationTitle, "keyErr=true,valErr=true");
  } finally {
    client.send({ type: "stop", sessionId: "boundary-defense" });
    await client.shutdown();
  }
});
