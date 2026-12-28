import assert from "node:assert/strict";
import path from "node:path";
import test from "node:test";
import {
  actionsOf,
  activeActionHandler,
  activeScreen,
  handlerOf,
  navigationDepth,
  rootComponent,
  startRuntime,
} from "../../../plugin-runtime/test/helpers/runtime-harness.mjs";

const root = process.cwd();
const entry = (name) => path.join(root, "dist", `${name}.js`);

async function start(t, command, context = {}) {
  const host = await startRuntime();
  t.after(() => host.close());
  await host.startView({
    sessionId: command,
    entry: entry(command),
    context: {
      locale: "en-US",
      commandName: command,
      preferences: { plan: "free", defaultTarget: "ZH-HANS" },
      ...context,
    },
  });
  return host;
}

async function submit(host, sessionId, values) {
  const form = rootComponent(activeScreen(host.lastRender(sessionId)));
  assert.equal(form.type, "Form");
  const action = actionsOf(form).find((candidate) => candidate.props.submitForm === true);
  assert.ok(action, "form exposes a submit action");
  const handler = handlerOf(action, "onAction");
  host.dispatch(sessionId, handler, [values]);
  return form;
}

test("typed translation uses DeepL network permission and copies the result", async (t) => {
  const host = await start(t, "translate");
  await submit(host, "translate", {
    text: "hello world",
    source: "EN",
    target: "ZH-HANS",
    apiKey: "synthetic-key",
  });
  const read = await host.waitFor(
    (message) => message.type === "hostCall" && message.api === "Secrets" && message.method === "get",
    "saved key lookup",
  );
  assert.deepEqual(read.args, [{ key: "deeplApiKey" }]);
  host.respond(read.callId, { value: null });

  const request = await host.waitFor(
    (message) => message.type === "hostCall" && message.api === "Network" && message.method === "fetch",
    "DeepL request",
  );
  assert.equal(request.args[0].url, "https://api-free.deepl.com/v2/translate");
  assert.equal(request.args[0].method, "POST");
  assert.equal(request.args[0].headers.Authorization, "DeepL-Auth-Key synthetic-key");
  assert.match(request.args[0].body, /text=hello\+world/);
  assert.match(request.args[0].body, /target_lang=ZH-HANS/);
  host.respond(request.callId, {
    value: {
      ok: true,
      status: 200,
      headers: { "content-type": "application/json" },
      url: request.args[0].url,
      body: JSON.stringify({
        translations: [{ text: "你好，世界", detected_source_language: "EN" }],
      }),
    },
  });

  const saved = await host.waitFor(
    (message) => message.type === "hostCall" && message.api === "Secrets" && message.method === "set",
    "key save",
  );
  assert.deepEqual(saved.args, [{ key: "deeplApiKey", value: "synthetic-key" }]);
  host.respond(saved.callId);
  const toast = await host.waitFor(
    (message) => message.type === "hostCall" && message.method === "showToast",
    "key saved toast",
  );
  host.respond(toast.callId);

  const mark = host.mark();
  const tree = await host.renderWhen(
    "translate",
    (candidate) => navigationDepth(candidate) === 2,
    "translation screen",
    mark,
  );
  assert.match(JSON.stringify(tree), /你好，世界/);
  const copy = activeActionHandler(tree, "Copy translation");
  assert.ok(copy);
  host.dispatch("translate", copy);
  const clipboard = await host.waitFor(
    (message) => message.type === "hostCall" && message.api === "Clipboard" && message.method === "copy",
    "copy translation",
  );
  assert.deepEqual(clipboard.args, [{ text: "你好，世界" }]);
  host.respond(clipboard.callId);
});

test("missing API key reports a stable error and never sends a network request", async (t) => {
  const host = await start(t, "translate");
  const mark = host.mark();
  await submit(host, "translate", {
    text: "hello",
    source: "EN",
    target: "ZH-HANS",
    apiKey: "",
  });
  const read = await host.waitFor(
    (message) => message.type === "hostCall" && message.api === "Secrets" && message.method === "get",
    "key lookup",
    10000,
    mark,
  );
  host.respond(read.callId, { value: null });
  const toast = await host.waitFor(
    (message) =>
      message.type === "hostCall" &&
      message.method === "showToast" &&
      message.args?.[0]?.style === "error",
    "missing key toast",
    10000,
    mark,
  );
  assert.match(toast.args[0].title, /DeepL API key/);
  host.respond(toast.callId);
  await host.waitForQuiet(
    (message) => message.type === "hostCall" && message.api === "Network",
    80,
    "network request without key",
  );
});

test("cancel aborts an in-flight translation and keeps the session alive", async (t) => {
  const host = await start(t, "translate");
  await submit(host, "translate", {
    text: "slow request",
    source: "EN",
    target: "ZH-HANS",
    apiKey: "",
  });
  const read = await host.waitFor(
    (message) => message.type === "hostCall" && message.api === "Secrets" && message.method === "get",
    "key lookup",
  );
  host.respond(read.callId, { value: "saved-key" });
  const request = await host.waitFor(
    (message) => message.type === "hostCall" && message.api === "Network",
    "in-flight request",
  );
  assert.ok(request);
  const mark = host.mark();
  const cancelHandler = activeActionHandler(host.lastRender("translate"), "Cancel");
  assert.ok(cancelHandler, "cancel action is present");
  host.dispatch("translate", cancelHandler);
  const toast = await host.waitFor(
    (message) =>
      message.type === "hostCall" &&
      message.method === "showToast" &&
      message.args?.[0]?.title === "Translation cancelled.",
    "cancelled toast",
    10000,
    mark,
  );
  host.respond(toast.callId);
  await host.waitForQuiet((message) => message.type === "failed", 80, "session failure");
});

test("selection command reads selected text and prefills the form", async (t) => {
  const host = await start(t, "translate-selection", { locale: "zh-CN" });
  const selection = await host.waitFor(
    (message) =>
      message.type === "hostCall" &&
      message.api === "System" &&
      message.method === "getSelectedText",
    "selection request",
  );
  host.respond(selection.callId, { value: "Bonjour" });
  const tree = await host.renderWhen(
    "translate-selection",
    (candidate) => JSON.stringify(candidate).includes("Bonjour"),
    "selection form",
    host.mark(),
  );
  const form = rootComponent(activeScreen(tree));
  assert.equal(form.type, "Form");
  assert.equal(form.props.isLoading, false);
  assert.equal(actionsOf(form)[0].props.title, "翻译");
});
