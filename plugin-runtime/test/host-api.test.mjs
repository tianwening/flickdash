import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { mkdirSync, writeFileSync } from "node:fs";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";

const testDir = path.dirname(fileURLToPath(import.meta.url));
const repoRoot = path.resolve(testDir, "../..");
const runtimePath = path.join(repoRoot, "plugin-runtime", "dist", "runtime.cjs");
const fixtureDir = path.join(repoRoot, "src-tauri", "target", "host-api-test-fixtures");

async function runFixture(
  name,
  source,
  mockResult = () => ({ ok: true, value: null }),
  extraContext = {},
) {
  mkdirSync(fixtureDir, { recursive: true });
  const entry = path.join(fixtureDir, `${name}.cjs`);
  writeFileSync(entry, source, "utf8");

  const child = spawn(process.execPath, [runtimePath], {
    stdio: ["pipe", "pipe", "pipe"],
  });
  const calls = [];
  let buffer = "";
  let done = false;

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
                sessionId: name,
                entry,
                mode: "no-view",
                context: { launchType: "userInitiated", arguments: {}, ...extraContext },
              })}\n`,
            );
          } else if (msg.type === "hostCall") {
            calls.push(msg);
            const res = mockResult(msg);
            child.stdin.write(
              `${JSON.stringify({
                type: "hostResult",
                sessionId: msg.sessionId,
                callId: msg.callId,
                ok: res.ok ?? true,
                value: res.value ?? null,
              })}\n`,
            );
          } else if (msg.type === "finished") {
            done = true;
            resolve();
          } else if (msg.type === "failed") {
            reject(new Error(msg.message));
          }
        }
        idx = buffer.indexOf("\n");
      }
    });
    child.once("exit", (code) => {
      if (!done) reject(new Error(`runtime exited early (${code})`));
    });
  });

  child.stdin.write(`${JSON.stringify({ type: "boot", config: {} })}\n`);
  try {
    await finished;
  } finally {
    if (!child.killed) child.stdin.write(`${JSON.stringify({ type: "shutdown" })}\n`);
  }
  return calls;
}

test("host query and navigation APIs dispatch expected hostCall messages", async () => {
  const calls = await runFixture(
    "host-query-apis",
    `const {
      getApplications,
      getFrontmostApplication,
      launchCommand,
      openExtensionPreferences,
      openCommandPreferences,
    } = require("@raycast/api");
    module.exports = async function () {
      await getApplications("/Applications");
      await getApplications();
      await getFrontmostApplication();
      await launchCommand({ name: "search", type: "userInitiated" });
      await openExtensionPreferences();
      await openCommandPreferences();
    };`,
  );

  assert.deepEqual(
    calls.map((call) => [call.api, call.method]),
    [
      ["System", "getApplications"],
      ["System", "getApplications"],
      ["System", "getFrontmostApplication"],
      ["System", "launchCommand"],
      ["System", "openExtensionPreferences"],
      ["System", "openCommandPreferences"],
    ],
  );
  assert.deepEqual(calls[0].args, [{ path: "/Applications" }]);
  assert.deepEqual(calls[1].args, []);
});

test("OAuth.PKCEClient and @raycast/utils showFailureToast dispatch expected hostCalls", async () => {
  const calls = await runFixture(
    "oauth-and-utils",
    `const { OAuth } = require("@raycast/api");
    const { showFailureToast } = require("@raycast/utils");
    module.exports = async function () {
      const client = new OAuth.PKCEClient({
        redirectMethod: OAuth.RedirectMethod.Web,
        providerName: "Demo",
        providerId: "demo-id",
      });
      await client.authorizationRequest({ endpoint: "https://example.invalid/auth", clientId: "cid" });
      await client.authorize({ endpoint: "https://example.invalid/auth", clientId: "cid" });
      await client.setTokens({ accessToken: "a", refreshToken: "r" });
      const tokens = await client.getTokens();
      if (!tokens || tokens.accessToken !== "tok") throw new Error("unexpected tokens");
      await client.removeTokens();
      await showFailureToast(new Error("boom"), { title: "Oops" });
    };`,
    (msg) =>
      msg.api === "OAuth" && msg.method === "getTokens"
        ? { ok: true, value: { accessToken: "tok", refreshToken: "ref" } }
        : { ok: true, value: null },
  );

  assert.deepEqual(
    calls.map((call) => [call.api, call.method]),
    [
      ["OAuth", "authorizationRequest"],
      ["OAuth", "authorize"],
      ["OAuth", "setTokens"],
      ["OAuth", "getTokens"],
      ["OAuth", "removeTokens"],
      ["System", "showToast"],
    ],
  );
});

test("popToRoot forwards clearSearchBar and startSession applies environment context", async () => {
  const calls = await runFixture(
    "pop-and-env",
    `const { environment, popToRoot } = require("@raycast/api");
    module.exports = async function () {
      if (environment.theme !== "light") throw new Error("expected light theme: " + environment.theme);
      if (environment.appearance !== "light") throw new Error("expected light appearance: " + environment.appearance);
      if (environment.textColor !== "#1c1c1e") throw new Error("expected light textColor: " + environment.textColor);
      if (environment.commandName !== "demo-cmd") throw new Error("expected commandName: " + environment.commandName);
      if (environment.commandMode !== "no-view") throw new Error("expected commandMode: " + environment.commandMode);
      if (environment.extensionName !== "demo-ext") throw new Error("expected extensionName: " + environment.extensionName);
      if (environment.locale !== "zh-CN") throw new Error("expected locale: " + environment.locale);
      await popToRoot({ clearSearchBar: true });
    };`,
    () => ({ ok: true, value: null }),
    {
      appearance: "light",
      commandName: "demo-cmd",
      commandMode: "no-view",
      extension: "demo-ext",
      locale: "zh-CN",
    },
  );

  assert.deepEqual(
    calls.map((call) => ({ api: call.api, method: call.method, args: call.args })),
    [
    {
      api: "System",
      method: "popToRoot",
      args: [{ clearSearchBar: true }],
    },
  ],
  );
});
