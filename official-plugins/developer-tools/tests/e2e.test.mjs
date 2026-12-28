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
    context: { locale: "en-US", commandName: command, ...context },
  });
  return host;
}

async function submit(host, sessionId, values) {
  const form = rootComponent(activeScreen(host.lastRender(sessionId)));
  assert.equal(form.type, "Form");
  const action = actionsOf(form)[0];
  assert.equal(action.props.submitForm, true);
  const handler = handlerOf(action, "onAction");
  assert.ok(handler, "form exposes a submit handler");
  return host.afterRender(
    sessionId,
    () => host.dispatch(sessionId, handler, [values]),
    (tree) => navigationDepth(tree) === 2,
    "result screen",
  );
}

async function copyFromActive(host, sessionId, actionTitle) {
  const handler = activeActionHandler(host.lastRender(sessionId), actionTitle);
  assert.ok(handler, `active action: ${actionTitle}`);
  const mark = host.mark();
  host.dispatch(sessionId, handler);
  const call = await host.waitFor(
    (message) => message.type === "hostCall" && message.method === "copy",
    "clipboard copy",
    10000,
    mark,
  );
  assert.equal(call.api, "Clipboard");
  host.respond(call.callId);
  return call.args[0].text;
}

test("JSON command formats, copies and reports invalid input", async (t) => {
  const host = await start(t, "json");
  const tree = await submit(host, "json", {
    input: '{"b":1,"a":[true,null]}',
    mode: "pretty",
  });
  const detail = rootComponent(activeScreen(tree));
  assert.equal(detail.type, "Detail");
  const codeNode = detail.props.markdown.find((node) => node.type === "code");
  assert.match(codeNode.text, /"b": 1/);
  const copied = await copyFromActive(host, "json", "Copy result");
  assert.equal(copied, '{\n  "b": 1,\n  "a": [\n    true,\n    null\n  ]\n}');

  const backMark = host.mark();
  host.popNavigation("json");
  await host.renderWhen(
    "json",
    (candidate) => navigationDepth(candidate) === 1,
    "back to form",
    backMark,
  );
  const form = rootComponent(activeScreen(host.lastRender("json")));
  const handler = handlerOf(actionsOf(form)[0], "onAction");
  const mark = host.mark();
  host.dispatch("json", handler, [{ input: "{broken", mode: "pretty" }]);
  const toast = await host.waitFor(
    (message) =>
      message.type === "hostCall" &&
      message.method === "showToast" &&
      message.args?.[0]?.style === "error",
    "json error toast",
  );
  assert.match(toast.args[0].title, /Invalid JSON/);
  assert.ok(!String(toast.args[0].title).includes("broken"));
  host.respond(toast.callId);
  await host.renderWhen(
    "json",
    (candidate) => JSON.stringify(candidate).includes("Invalid JSON"),
    "form error",
    mark,
  );
  assert.equal(navigationDepth(host.lastRender("json")), 1);
});

test("ZH locale translates command labels", async (t) => {
  const host = await start(t, "json", { locale: "zh-CN" });
  const form = rootComponent(activeScreen(host.lastRender("json")));
  assert.equal(actionsOf(form)[0].props.title, "格式化 JSON");
  assert.equal(form.children[0].props.title, "输入");
  assert.match(form.children[0].props.placeholder, /JSON/);
});

test("Base64 command encodes and decodes UTF-8 text", async (t) => {
  const host = await start(t, "base64");
  const encodedTree = await submit(host, "base64", { input: "你好 Flickdash", mode: "encode" });
  const copied = await copyFromActive(host, "base64", "Copy result");
  assert.equal(copied, Buffer.from("你好 Flickdash", "utf8").toString("base64"));
  assert.match(JSON.stringify(encodedTree), /5L2g5aW9/);

  const backMark = host.mark();
  host.popNavigation("base64");
  await host.renderWhen(
    "base64",
    (candidate) => navigationDepth(candidate) === 1,
    "back to form",
    backMark,
  );
  await submit(host, "base64", { input: copied, mode: "decode" });
  assert.equal(await copyFromActive(host, "base64", "Copy result"), "你好 Flickdash");
});

test("URL command encodes and decodes components", async (t) => {
  const host = await start(t, "url");
  await submit(host, "url", { input: "a b&c=你好", mode: "encode" });
  const copied = await copyFromActive(host, "url", "Copy result");
  assert.equal(copied, encodeURIComponent("a b&c=你好"));

  const backMark = host.mark();
  host.popNavigation("url");
  await host.renderWhen(
    "url",
    (candidate) => navigationDepth(candidate) === 1,
    "back to form",
    backMark,
  );
  await submit(host, "url", { input: "%E4%BD%A0%E5%A5%BD", mode: "decode" });
  assert.equal(await copyFromActive(host, "url", "Copy result"), "你好");
});

test("Timestamp command converts and copies ISO and Unix values", async (t) => {
  const host = await start(t, "timestamp");
  const tree = await submit(host, "timestamp", { timestamp: "1704164645", unit: "auto" });
  const detail = rootComponent(activeScreen(tree));
  assert.equal(detail.type, "Detail");
  assert.match(JSON.stringify(detail.props), /2024-01-02T03:04:05\.000Z/);
  assert.equal(await copyFromActive(host, "timestamp", "Copy Unix seconds"), "1704164645");
  const isoHandler = activeActionHandler(host.lastRender("timestamp"), "Copy ISO 8601");
  host.dispatch("timestamp", isoHandler);
  const isoCall = await host.waitFor(
    (message) =>
      message.type === "hostCall" &&
      message.method === "copy" &&
      message.args?.[0]?.text === "2024-01-02T03:04:05.000Z",
    "iso copy",
  );
  host.respond(isoCall.callId);
});

test("UUID command regenerates and copies the current UUID", async (t) => {
  const host = await start(t, "uuid");
  const firstTree = host.lastRender("uuid");
  const uuidPattern = /[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}/;
  const first = JSON.stringify(firstTree).match(uuidPattern)?.[0];
  assert.ok(first, "initial UUID rendered");
  const regenerate = activeActionHandler(firstTree, "Generate another");
  assert.ok(regenerate);
  const nextTree = await host.afterRender(
    "uuid",
    () => host.dispatch("uuid", regenerate),
    (candidate) => {
      const found = JSON.stringify(candidate).match(uuidPattern)?.[0];
      return Boolean(found && found !== first);
    },
    "regenerated UUID",
  );
  const second = JSON.stringify(nextTree).match(uuidPattern)?.[0];
  assert.ok(second && second !== first);
  assert.equal(await copyFromActive(host, "uuid", "Copy UUID"), second);
});
