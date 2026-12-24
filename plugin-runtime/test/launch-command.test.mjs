import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { mkdirSync, writeFileSync } from "node:fs";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";

const testDir = path.dirname(fileURLToPath(import.meta.url));
const repoRoot = path.resolve(testDir, "../..");
const runtimePath = path.join(repoRoot, "plugin-runtime", "dist", "runtime.cjs");
const fixtureRoot = path.join(repoRoot, "src-tauri", "target", "launch-command-test-fixtures");

function writeDualFixtures(caseName, sourceA, sourceB) {
  const dirA = path.join(fixtureRoot, caseName, "extension-a");
  const dirB = path.join(fixtureRoot, caseName, "extension-b");
  mkdirSync(dirA, { recursive: true });
  mkdirSync(dirB, { recursive: true });
  const entryA = path.join(dirA, "index.cjs");
  const entryB = path.join(dirB, "index.cjs");
  writeFileSync(entryA, sourceA, "utf8");
  writeFileSync(entryB, sourceB, "utf8");
  return { entryA, entryB };
}

async function waitForExit(child, timeoutMs = 2000) {
  if (child.exitCode !== null || child.signalCode !== null) return child.exitCode ?? child.signalCode;
  return await new Promise((resolve) => {
    const timer = setTimeout(() => {
      child.kill("SIGKILL");
    }, timeoutMs);
    child.once("exit", (code, signal) => {
      clearTimeout(timer);
      resolve(code ?? signal ?? 0);
    });
  });
}

async function runSession({ sessionId, entry, onHostCall }) {
  const child = spawn(process.execPath, [runtimePath], {
    stdio: ["pipe", "pipe", "pipe"],
    env: {
      ...process.env,
      FLICKDASH_CLIPBOARD: "memory",
    },
  });
  const calls = [];
  let buffer = "";
  let settled = false;

  const finished = new Promise((resolve, reject) => {
    child.stdout.setEncoding("utf8");
    child.stdout.on("data", (chunk) => {
      buffer += chunk;
      let idx = buffer.indexOf("\n");
      while (idx >= 0) {
        const line = buffer.slice(0, idx).trim();
        buffer = buffer.slice(idx + 1);
        if (line) {
          const msg = JSON.parse(line);
          if (msg.type === "ready") {
            child.stdin.write(
              `${JSON.stringify({
                type: "start",
                sessionId,
                entry,
                mode: "no-view",
                context: { launchType: "userInitiated", arguments: {} },
              })}\n`,
            );
          } else if (msg.type === "hostCall") {
            calls.push(msg);
            const res = onHostCall ? onHostCall(msg, child) : { ok: true, value: null };
            if (res && typeof res.then === "function") {
              res.then((resolved) => {
                if (child.exitCode === null && !child.killed) {
                  child.stdin.write(
                    `${JSON.stringify({
                      type: "hostResult",
                      sessionId: msg.sessionId,
                      callId: msg.callId,
                      ok: resolved.ok ?? true,
                      value: resolved.value ?? null,
                      error: resolved.error ?? undefined,
                    })}\n`,
                  );
                }
              });
            } else {
              child.stdin.write(
                `${JSON.stringify({
                  type: "hostResult",
                  sessionId: msg.sessionId,
                  callId: msg.callId,
                  ok: res.ok ?? true,
                  value: res.value ?? null,
                  error: res.error ?? undefined,
                })}\n`,
              );
            }
          } else if (msg.type === "finished") {
            settled = true;
            resolve({ status: "finished" });
          } else if (msg.type === "failed") {
            settled = true;
            reject(new Error(msg.message));
          }
        }
        idx = buffer.indexOf("\n");
      }
    });
    child.once("exit", (code) => {
      if (!settled) reject(new Error(`runtime exited early (${code})`));
    });
  });

  child.stdin.write(`${JSON.stringify({ type: "boot", config: {} })}\n`);
  try {
    await finished;
  } finally {
    if (child.exitCode === null && !child.killed) {
      try {
        child.stdin.write(`${JSON.stringify({ type: "shutdown" })}\n`);
        child.stdin.end();
      } catch {
        // ignore closing pipe errors
      }
    }
    await waitForExit(child);
  }
  return { calls, exitCode: child.exitCode ?? child.signalCode };
}

test("launchCommand dispatches full cross-extension payload from A to B", async () => {
  const { entryA, entryB } = writeDualFixtures(
    "payload-integrity",
    `const { launchCommand, LaunchType } = require("@raycast/api");
    module.exports = async function () {
      await launchCommand({
        name: "target-cmd",
        type: LaunchType.UserInitiated,
        extensionName: "extension-b",
        arguments: { query: "flickdash", limit: 5 },
        context: { source: "extension-a", traceId: "trace-001" },
      });
    };`,
    `const { showToast, Toast } = require("@raycast/api");
    module.exports = async function () {
      await showToast({ style: Toast.Style.Success, title: "Target ran" });
    };`,
  );

  let targetResult = null;
  const resultA = await runSession({
    sessionId: "session-a",
    entry: entryA,
    onHostCall: async (msg) => {
      if (msg.api === "System" && msg.method === "launchCommand") {
        targetResult = await runSession({
          sessionId: "session-b",
          entry: entryB,
          onHostCall: () => ({ ok: true, value: null }),
        });
        return { ok: true, value: null };
      }
      return { ok: true, value: null };
    },
  });

  assert.equal(resultA.calls.length, 1);
  assert.equal(resultA.calls[0].api, "System");
  assert.equal(resultA.calls[0].method, "launchCommand");
  assert.equal(resultA.calls[0].sessionId, "session-a");
  assert.deepEqual(resultA.calls[0].args, [
    {
      name: "target-cmd",
      type: "userInitiated",
      extensionName: "extension-b",
      arguments: { query: "flickdash", limit: 5 },
      context: { source: "extension-a", traceId: "trace-001" },
    },
  ]);
  assert.ok(targetResult);
  assert.equal(targetResult.calls.length, 1);
  assert.equal(targetResult.calls[0].api, "System");
  assert.equal(targetResult.calls[0].method, "showToast");
  assert.equal(targetResult.calls[0].sessionId, "session-b");
});

test("launchCommand propagates stable host error codes without polluting caller state", async () => {
  const { entryA, entryB } = writeDualFixtures(
    "error-isolation",
    `const { launchCommand, LaunchType, showToast, Toast } = require("@raycast/api");
    module.exports = async function () {
      const seen = [];
      for (const [ext, expected] of [
        ["missing-ext", "error.plugin.not_found"],
        ["denied-ext", "error.plugin.launch_denied"],
      ]) {
        try {
          await launchCommand({
            name: "run",
            type: LaunchType.UserInitiated,
            extensionName: ext,
          });
          throw new Error("expected failure for " + ext);
        } catch (err) {
          if (!String(err && err.message).includes(expected)) {
            throw new Error("expected " + expected + " got " + String(err && err.message));
          }
          seen.push(ext);
        }
      }
      await showToast({ style: Toast.Style.Success, title: "ok:" + seen.join(",") });
    };`,
    `module.exports = async function () {};`,
  );

  assert.ok(entryB);
  const resultA = await runSession({
    sessionId: "caller-isolated",
    entry: entryA,
    onHostCall: (msg) => {
      if (msg.api === "System" && msg.method === "launchCommand") {
        const target = msg.args?.[0]?.extensionName;
        if (target === "missing-ext") {
          return { ok: false, error: "error.plugin.not_found" };
        }
        return { ok: false, error: "error.plugin.launch_denied" };
      }
      return { ok: true, value: null };
    },
  });

  assert.equal(resultA.calls.length, 3);
  assert.deepEqual(
    resultA.calls.map((call) => [call.api, call.method]),
    [
      ["System", "launchCommand"],
      ["System", "launchCommand"],
      ["System", "showToast"],
    ],
  );
  assert.equal(resultA.calls[2].sessionId, "caller-isolated");
  assert.equal(resultA.calls[2].args[0].title, "ok:missing-ext,denied-ext");
});

test("concurrent launchCommand calls isolate callIds and leave no lingering child processes", async () => {
  const { entryA } = writeDualFixtures(
    "concurrent-call-ids",
    `const { launchCommand, LaunchType } = require("@raycast/api");
    module.exports = async function () {
      const [first, second, third] = await Promise.all([
        launchCommand({ name: "cmd-1", type: LaunchType.Background, extensionName: "extension-b", context: { idx: 1 } }),
        launchCommand({ name: "cmd-2", type: LaunchType.Background, extensionName: "extension-b", context: { idx: 2 } }),
        launchCommand({ name: "cmd-1", type: LaunchType.Background, extensionName: "extension-b", context: { idx: 3 } }),
      ]);
      if (first.idx !== 1 || second.idx !== 2 || third.idx !== 3) {
        throw new Error("callId responses crossed over");
      }
    };`,
    `module.exports = async function () {};`,
  );

  const result = await runSession({
    sessionId: "concurrent-session",
    entry: entryA,
    onHostCall: async (msg) => {
      const idx = msg.args?.[0]?.context?.idx;
      // Resolve out of order to verify callId correlation.
      const delayMs = (4 - idx) * 15;
      await new Promise((resolve) => setTimeout(resolve, delayMs));
      return { ok: true, value: { idx } };
    },
  });

  assert.equal(result.calls.length, 3);
  const callIds = new Set(result.calls.map((call) => call.callId));
  assert.equal(callIds.size, 3);
  assert.equal(result.exitCode, 0);
});
