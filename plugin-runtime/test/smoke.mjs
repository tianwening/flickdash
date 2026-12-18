import { spawn } from "node:child_process";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const runtimePath = path.join(root, "dist/runtime.cjs");
const pluginDir = path.resolve(root, "../plugins/hello-world");

const child = spawn(process.execPath, [runtimePath], {
  stdio: ["pipe", "pipe", "inherit"],
});

const received = [];
const waiters = [];
let buffer = "";

child.stdout.on("data", (chunk) => {
  buffer += chunk.toString();
  let index = buffer.indexOf("\n");
  while (index >= 0) {
    const line = buffer.slice(0, index).trim();
    buffer = buffer.slice(index + 1);
    if (line !== "") {
      received.push(JSON.parse(line));
      for (const waiter of [...waiters]) {
        if (waiter.predicate(received)) {
          waiters.splice(waiters.indexOf(waiter), 1);
          waiter.resolve();
        }
      }
    }
    index = buffer.indexOf("\n");
  }
});

function send(message) {
  child.stdin.write(`${JSON.stringify(message)}\n`);
}

function waitFor(predicate, label, timeoutMs = 8000) {
  return new Promise((resolve, reject) => {
    if (predicate(received)) {
      resolve();
      return;
    }
    const timer = setTimeout(() => {
      reject(new Error(`timed out waiting for ${label}`));
    }, timeoutMs);
    waiters.push({
      predicate,
      resolve: () => {
        clearTimeout(timer);
        resolve();
      },
    });
  });
}

function find(predicate) {
  return received.find(predicate);
}

function walk(node, visitor) {
  visitor(node);
  for (const child of node.children ?? []) walk(child, visitor);
}

function itemsOf(tree) {
  const items = [];
  for (const node of tree.children) {
    walk(node, (candidate) => {
      if (candidate.type === "List.Item") items.push(candidate);
    });
  }
  return items;
}

function actionsOfItem(item) {
  const panel = item.props.actions;
  if (!panel) return [];
  const actions = [];
  walk(panel, (candidate) => {
    if (candidate.type === "Action") actions.push(candidate);
  });
  return actions;
}

function titles(tree) {
  return itemsOf(tree).map((item) => item.props.title);
}

function subtitles(tree) {
  return itemsOf(tree).map((item) => item.props.subtitle);
}

function fail(message) {
  console.error(`FAIL: ${message}`);
  console.error(`messages: ${JSON.stringify(received, null, 2).slice(0, 4000)}`);
  child.kill();
  process.exit(1);
}

function assert(condition, message) {
  if (!condition) fail(message);
}

async function main() {
  send({ type: "boot", config: { platform: "macOS", appVersion: "0.1.0" } });
  await waitFor((messages) => messages.some((m) => m.type === "ready"), "ready");

  send({
    type: "start",
    sessionId: "s1",
    entry: path.join(pluginDir, "greet.js"),
    mode: "view",
    context: { launchType: "userInitiated", arguments: {} },
  });

  await waitFor(
    (messages) => messages.some((m) => m.type === "hostCall" && m.method === "getItem"),
    "initial storage read",
  );
  const storageRead = find((m) => m.type === "hostCall" && m.method === "getItem");
  send({ type: "hostResult", callId: storageRead.callId, ok: true, value: "5" });

  await waitFor(
    (messages) =>
      messages.some(
        (m) => m.type === "render" && subtitles(m.tree).some((value) => value === "counter: 5"),
      ),
    "render with stored counter",
  );

  const render = [...received].reverse().find((m) => m.type === "render");
  assert(titles(render.tree).includes("Hello"), "list should contain Hello");
  assert(titles(render.tree).includes("Goodbye"), "list should contain Goodbye");

  const hello = itemsOf(render.tree).find((item) => item.props.title === "Hello");
  const actions = actionsOfItem(hello);
  const copyAction = actions.find((action) => action.props.title === "Copy Greeting");
  assert(copyAction, "copy action should exist");
  assert(
    typeof copyAction.props.onAction?.$fn === "string",
    "action handler should be a handle",
  );

  send({
    type: "dispatch",
    sessionId: "s1",
    handlerId: copyAction.props.onAction.$fn,
    args: [],
  });

  await waitFor(
    (messages) => messages.some((m) => m.type === "hostCall" && m.method === "copy"),
    "clipboard copy",
  );
  const copy = find((m) => m.type === "hostCall" && m.method === "copy");
  assert(
    copy.args[0].text === "Hello from Flickdash (5)",
    `unexpected clipboard text: ${JSON.stringify(copy.args)}`,
  );
  send({ type: "hostResult", callId: copy.callId, ok: true, value: null });

  await waitFor(
    (messages) => messages.some((m) => m.type === "hostCall" && m.method === "showToast"),
    "toast after copy",
  );
  const toast = find((m) => m.type === "hostCall" && m.method === "showToast");
  send({ type: "hostResult", callId: toast.callId, ok: true, value: null });

  const increment = actions.find((action) => action.props.title === "Increment Counter");
  send({
    type: "dispatch",
    sessionId: "s1",
    handlerId: increment.props.onAction.$fn,
    args: [],
  });

  await waitFor(
    (messages) => messages.some((m) => m.type === "hostCall" && m.method === "setItem"),
    "counter write",
  );
  const write = find((m) => m.type === "hostCall" && m.method === "setItem");
  assert(write.args[0].value === "6", `counter should be 6, got ${write.args[0].value}`);
  send({ type: "hostResult", callId: write.callId, ok: true, value: null });

  send({ type: "stop", sessionId: "s1" });

  send({
    type: "start",
    sessionId: "s2",
    entry: path.join(pluginDir, "count.js"),
    mode: "no-view",
    context: { launchType: "userInitiated", arguments: {} },
  });

  await waitFor(
    (messages) =>
      messages.filter((m) => m.type === "hostCall" && m.method === "getItem").length >= 2,
    "no-view storage read",
  );
  const secondRead = [...received].reverse().find((m) => m.type === "hostCall" && m.method === "getItem");
  send({ type: "hostResult", callId: secondRead.callId, ok: true, value: "6" });

  await waitFor(
    (messages) =>
      messages.some(
        (m) => m.type === "hostCall" && m.sessionId === "s2" && m.method === "setItem",
      ),
    "no-view counter write",
  );
  const secondWrite = [...received]
    .reverse()
    .find((m) => m.type === "hostCall" && m.sessionId === "s2" && m.method === "setItem");
  assert(secondWrite.args[0].value === "7", `no-view counter should be 7`);
  send({ type: "hostResult", callId: secondWrite.callId, ok: true, value: null });

  await waitFor(
    (messages) => messages.some((m) => m.type === "hostCall" && m.method === "showHud"),
    "hud from no-view command",
  );
  const hud = find((m) => m.type === "hostCall" && m.method === "showHud");
  assert(hud.args[0].title === "Counter is now 7", `unexpected hud: ${JSON.stringify(hud.args)}`);
  send({ type: "hostResult", callId: hud.callId, ok: true, value: null });

  await waitFor((messages) => messages.some((m) => m.type === "finished"), "finished");

  send({ type: "shutdown" });
  console.log("plugin runtime smoke test passed");
  process.exit(0);
}

main().catch((error) => {
  fail(error.message);
});
