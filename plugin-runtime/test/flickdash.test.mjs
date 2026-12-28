import assert from "node:assert/strict";
import path from "node:path";
import { copyFile, mkdir } from "node:fs/promises";
import test from "node:test";
import { build } from "esbuild";
import { startRuntime, repoRoot, fixture, itemActionHandler, delay } from "./helpers/runtime-harness.mjs";

async function compile(source) {
  const dir = path.join(repoRoot, "src-tauri/target/sdk-preview/sdk-sample");
  await mkdir(dir, { recursive: true });
  await copyFile(path.join(repoRoot, "sdk/examples/package.json"), path.join(dir, "package.json"));
  const outfile = path.join(dir, path.parse(source).name + ".js");
  await build({
    entryPoints: [path.join(repoRoot, "sdk/examples", source)], outfile,
    bundle: true, format: "cjs", jsx: "automatic", platform: "node",
    external: ["react", "react/jsx-runtime", "@flickdash/api"],
  });
  return outfile;
}

test("native SDK resolves preferences per session and dispatches the rendered action", async (t) => {
  const host = await startRuntime();
  t.after(() => host.close());
  const entry = await compile("list.tsx");
  for (const sessionId of ["alpha", "beta"]) {
    await host.startView({ sessionId, entry, context: { preferences: { label: sessionId, copyTitle: "copy" } } });
  }
  host.dispatch("alpha", itemActionHandler(host.lastRender("alpha"), "alpha", "copy"));
  const call = await host.waitFor((m) => m.type === "hostCall", "copy");
  assert.deepEqual([call.sessionId, call.api, call.method, call.args], ["alpha", "Clipboard", "copy", [{ text: "alpha" }]]);
  host.respond(call.callId);
});

test("native no-view command uses namespaced storage and finishes after copy", async (t) => {
  const host = await startRuntime();
  t.after(() => host.close());
  host.startCommand({ sessionId: "copy", entry: await compile("copy.ts") });
  const read = await host.call((m) => m.method === "getItem", "read", { value: "fixture" });
  assert.equal(read.api, "Storage");
  const copy = await host.call((m) => m.method === "copy", "copy");
  assert.deepEqual(copy.args, [{ text: "fixture" }]);
  await host.waitFor((m) => m.type === "finished", "finished");
});

test("native SDK rejects a cancelled host call with a stable code", async (t) => {
  const host = await startRuntime();
  t.after(() => host.close());
  await host.startView({ sessionId: "cancel", entry: fixture("flickdash-cancel.cjs") });
  host.dispatch("cancel", itemActionHandler(host.lastRender("cancel"), "Cancel", "Run"));
  const selected = await host.waitFor(
    (m) => m.type === "hostCall" && m.method === "getSelectedText",
    "selected text request",
  );
  assert.equal(selected.sessionId, "cancel");
  const hud = await host.waitFor(
    (m) =>
      m.type === "hostCall" &&
      m.method === "showHud" &&
      m.args?.[0]?.title === "error.cancelled",
    "cancelled code",
  );
  host.respond(hud.callId);
});

test("native SDK preserves stable host error codes", async (t) => {
  const host = await startRuntime();
  t.after(() => host.close());
  await host.startView({ sessionId: "error", entry: fixture("flickdash-error.cjs") });
  host.dispatch("error", itemActionHandler(host.lastRender("error"), "Error", "Run"));
  const selected = await host.waitFor(
    (m) => m.type === "hostCall" && m.method === "getSelectedText",
    "selected text request",
  );
  host.respond(selected.callId, {
    ok: false,
    error: "error.permission.denied: selection",
  });
  const hud = await host.waitFor(
    (m) =>
      m.type === "hostCall" &&
      m.method === "showHud" &&
      m.args?.[0]?.title === "error.permission.denied",
    "stable error code",
  );
  host.respond(hud.callId);
});

test("native SDK invalidates callbacks captured before a session stops", async (t) => {
  const host = await startRuntime();
  t.after(() => host.close());
  await host.startView({ sessionId: "lifecycle", entry: fixture("flickdash-lifecycle.cjs") });
  const mark = host.mark();
  host.stop("lifecycle");
  await delay(160);
  const late = host.messages
    .slice(mark)
    .find((m) => m.type === "hostCall" && m.sessionId === "lifecycle");
  assert.equal(late, undefined, "a callback from a stopped session must not reach the host");
});

test("native SDK withholds Node built-ins and the process environment", async (t) => {
  const host = await startRuntime();
  t.after(() => host.close());
  host.startCommand({ sessionId: "sandbox", entry: fixture("flickdash-sandbox.cjs") });
  const denied = await host.waitFor(
    (m) =>
      m.type === "hostCall" &&
      m.method === "showHud" &&
      String(m.args?.[0]?.title).startsWith("error.plugin.module_denied"),
    "blocked Node module",
  );
  host.respond(denied.callId);
  const env = await host.waitFor(
    (m) =>
      m.type === "hostCall" &&
      m.method === "showHud" &&
      m.args?.[0]?.title === "env:0",
    "empty process environment",
  );
  host.respond(env.callId);
  await host.waitFor((m) => m.type === "finished", "finished");
});

test("native SDK keeps the environment of concurrent sessions apart", async (t) => {
  const host = await startRuntime();
  t.after(() => host.close());
  host.startCommand({
    sessionId: "env-alpha",
    entry: fixture("flickdash-environment.cjs"),
    context: {
      extension: "alpha",
      extensionVersion: "1.2.3",
      locale: "zh-CN",
      appearance: "light",
    },
  });
  host.startCommand({
    sessionId: "env-beta",
    entry: fixture("flickdash-environment.cjs"),
    context: {
      extension: "beta",
      extensionVersion: "4.5.6",
      locale: "en-US",
      appearance: "dark",
    },
  });
  const alpha = await host.waitFor(
    (m) => m.type === "hostCall" && m.sessionId === "env-alpha" && m.method === "showHud",
    "alpha environment",
  );
  const beta = await host.waitFor(
    (m) => m.type === "hostCall" && m.sessionId === "env-beta" && m.method === "showHud",
    "beta environment",
  );
  assert.equal(alpha.args[0].title, "alpha|1.2.3|zh-CN|light");
  assert.equal(beta.args[0].title, "beta|4.5.6|en-US|dark");
  host.respond(alpha.callId);
  host.respond(beta.callId);
  await host.waitFor((m) => m.type === "finished" && m.sessionId === "env-alpha", "alpha finished");
  await host.waitFor((m) => m.type === "finished" && m.sessionId === "env-beta", "beta finished");
});

test("native Network.fetch crosses the host boundary and honours cancellation", async (t) => {
  const host = await startRuntime();
  t.after(() => host.close());
  const session = "network";
  await host.startView({ sessionId: session, entry: fixture("flickdash-network.cjs") });
  host.dispatch(session, itemActionHandler(host.lastRender(session), "Network", "Run"));
  const request = await host.waitFor(
    (m) => m.type === "hostCall" && m.api === "Network" && m.method === "fetch",
    "network fetch",
  );
  assert.deepEqual(request.args, [
    {
      url: "https://api.example.test/v1/items?q=1",
      method: "POST",
      headers: { "x-test": "1" },
      body: "payload",
      timeoutMs: 2500,
    },
  ]);
  host.respond(request.callId, {
    value: {
      ok: true,
      status: 201,
      headers: { "content-type": "application/json" },
      url: "https://api.example.test/v1/items?q=1",
      body: '{"value":"ok"}',
    },
  });
  const done = await host.waitFor(
    (m) =>
      m.type === "hostCall" &&
      m.method === "showHud" &&
      m.args?.[0]?.title === "201:ok:https://api.example.test/v1/items?q=1",
    "network result",
  );
  host.respond(done.callId);

  const mark = host.mark();
  host.dispatch(session, itemActionHandler(host.lastRender(session), "Network", "Cancel"));
  const slow = await host.waitFor(
    (m) =>
      m.type === "hostCall" &&
      m.api === "Network" &&
      m.args?.[0]?.url === "https://api.example.test/slow",
    "slow network request",
    10000,
    mark,
  );
  assert.equal(slow.sessionId, session);
  const cancel = await host.waitFor(
    (m) =>
      m.type === "cancelHostCall" &&
      m.sessionId === session &&
      m.callId === slow.callId,
    "cancel host call",
  );
  assert.equal(cancel.callId, slow.callId);
  const cancelled = await host.waitFor(
    (m) =>
      m.type === "hostCall" &&
      m.method === "showHud" &&
      m.args?.[0]?.title === "error.cancelled",
    "cancelled network code",
    10000,
    mark,
  );
  host.respond(cancelled.callId);
  await host.waitForQuiet(
    (m) => m.type === "failed",
    80,
    "failure after cancelling a network request",
  );
});

test("native Secrets forwards every operation to the host without local fallback", async (t) => {
  const host = await startRuntime();
  t.after(() => host.close());
  const session = "secrets";
  await host.startView({ sessionId: session, entry: fixture("flickdash-secrets.cjs") });
  host.dispatch(session, itemActionHandler(host.lastRender(session), "Secrets", "Run"));

  const set = await host.waitFor(
    (m) => m.type === "hostCall" && m.api === "Secrets" && m.method === "set",
    "secret set",
  );
  assert.deepEqual(set.args, [{ key: "token", value: "synthetic-value" }]);
  host.respond(set.callId);
  const get = await host.waitFor(
    (m) => m.type === "hostCall" && m.api === "Secrets" && m.method === "get",
    "secret get",
  );
  assert.deepEqual(get.args, [{ key: "token" }]);
  host.respond(get.callId, { value: "synthetic-value" });
  const list = await host.waitFor(
    (m) => m.type === "hostCall" && m.api === "Secrets" && m.method === "list",
    "secret list",
  );
  host.respond(list.callId, { value: ["token"] });
  const remove = await host.waitFor(
    (m) => m.type === "hostCall" && m.api === "Secrets" && m.method === "delete",
    "secret delete",
  );
  assert.deepEqual(remove.args, [{ key: "token" }]);
  host.respond(remove.callId);
  const hud = await host.waitFor(
    (m) => m.type === "hostCall" && m.method === "showHud" && m.args?.[0]?.title === "synthetic-value:token",
    "secret result",
  );
  host.respond(hud.callId);
});

test("native OAuth.PKCEClient keeps verifier and token operations on the host", async (t) => {
  const host = await startRuntime();
  t.after(() => host.close());
  const session = "oauth";
  await host.startView({ sessionId: session, entry: fixture("flickdash-oauth.cjs") });
  host.dispatch(session, itemActionHandler(host.lastRender(session), "OAuth", "Run"));

  const request = await host.waitFor(
    (m) => m.type === "hostCall" && m.api === "OAuth" && m.method === "authorizationRequest",
    "oauth request",
  );
  assert.equal(request.args[0].providerId, "example");
  assert.equal(request.args[0].redirectMethod, "web");
  assert.equal(request.args[0].clientId, "client-id");
  assert.equal(request.args[0].extraParameters, undefined);
  host.respond(request.callId, {
    value: {
      state: "synthetic-state",
      codeChallenge: "challenge",
      codeChallengeMethod: "S256",
      codeVerifier: "verifier",
    },
  });
  const authorize = await host.waitFor(
    (m) => m.type === "hostCall" && m.api === "OAuth" && m.method === "authorize",
    "oauth authorize",
  );
  assert.equal(authorize.args[0].state, "synthetic-state");
  assert.equal(authorize.args[0].code, "synthetic-code");
  host.respond(authorize.callId, { value: { code: "synthetic-code" } });
  const set = await host.waitFor(
    (m) => m.type === "hostCall" && m.api === "OAuth" && m.method === "setTokens",
    "oauth setTokens",
  );
  assert.deepEqual(set.args[0], {
    providerId: "example",
    tokens: { accessToken: "access", refreshToken: "refresh", scope: "repo" },
  });
  host.respond(set.callId);
  const get = await host.waitFor(
    (m) => m.type === "hostCall" && m.api === "OAuth" && m.method === "getTokens",
    "oauth getTokens",
  );
  host.respond(get.callId, {
    value: { accessToken: "access", refreshToken: "refresh", scope: "repo", expiresAt: 1800000000 },
  });
  const remove = await host.waitFor(
    (m) => m.type === "hostCall" && m.api === "OAuth" && m.method === "removeTokens",
    "oauth removeTokens",
  );
  host.respond(remove.callId);
  const hud = await host.waitFor(
    (m) => m.type === "hostCall" && m.method === "showHud" && m.args?.[0]?.title === "synthetic-state:access",
    "oauth result",
  );
  host.respond(hud.callId);
  await host.waitForQuiet((m) => m.type === "failed", 80, "oauth failure");
});
