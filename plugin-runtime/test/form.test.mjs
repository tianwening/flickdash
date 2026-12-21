import assert from "node:assert/strict";
import test from "node:test";
import { fileURLToPath } from "node:url";
import { activeScreen, rootComponent, startRuntime } from "./helpers/runtime-harness.mjs";

const entry = fileURLToPath(new URL("./helpers/views.fixture", import.meta.url));

async function setup(context, view, preferences) {
  const host = await startRuntime();
  context.after(() => host.close());
  await host.startView({ sessionId: "first", entry, context: { view }, preferences });
  return { host, root: rootComponent(activeScreen(host.lastRender("first"))) };
}

async function submit(host, handle, args = []) {
  host.dispatch("first", handle.$fn, args);
  const call = await host.waitFor((message) => message.type === "hostCall", "submission");
  assert.equal(call.method, "showHud");
  host.respond(call.callId);
  return JSON.parse(call.args[0].title);
}

test("Form serializes fields, accessories and typed defaults", async (context) => {
  const { host, root } = await setup(context);
  assert.equal(root.type, "Form");
  assert.equal(root.children[0].props.accessory.type, "Form.LinkAccessory");
  assert.equal(root.children.length, 10);
  const result = await submit(host, root.props.onSubmit);
  assert.deepEqual(result.preferences, {});
  assert.deepEqual(result.values, {
    name: "demo", secret: "", notes: "", flag: false, day: null, choice: "one", tags: [], files: [],
  });
});

test("SubmitForm collects only fields and revives dates", async (context) => {
  const { host, root } = await setup(context);
  const action = root.props.actions.children[0];
  assert.equal(action.props.submitForm, true);
  const result = await submit(host, action.props.onAction, [{
    day: "2026-01-01", flag: true, files: ["sample.txt"], tags: ["tag"], extra: 42,
  }]);
  assert.equal(result.date, true);
  assert.equal(result.values.flag, true);
  assert.deepEqual(result.values.files, ["sample.txt"]);
  assert.deepEqual(result.values.tags, ["tag"]);
  assert.equal(result.values.extra, undefined);
});

test("preferences are scoped to the loader, launch props and deferred callbacks", async (context) => {
  const preferences = { enabled: false, label: "first" };
  const { host, root } = await setup(context, "form", preferences);
  await host.startView({ sessionId: "second", entry, preferences: { label: "second" } });
  const result = await submit(host, root.props.onSubmit);
  for (const key of ["initial", "preferences", "current"]) assert.deepEqual(result[key], preferences);
});

test("grid slots stay separate from sections and empty view", async (context) => {
  const { root } = await setup(context, "grid");
  assert.deepEqual(root.children.map((child) => child.type), ["Grid.Section", "Grid.EmptyView"]);
  assert.equal(root.children[0].children[0].props.actions.type, "ActionPanel");
  assert.equal(root.props.searchBarAccessory.children[0].children[0].type, "Grid.Dropdown.Item");
});

test("list item detail owns its metadata and tags", async (context) => {
  const { root } = await setup(context, "list");
  const detail = root.children[0].props.detail;
  assert.equal(detail.type, "List.Item.Detail");
  assert.equal(detail.children.length, 0);
  assert.equal(detail.props.metadata.children[3].children[0].type, "Detail.Metadata.TagList.Item");
});
