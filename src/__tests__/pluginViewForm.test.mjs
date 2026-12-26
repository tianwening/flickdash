import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
import test from "node:test";
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import ts from "typescript";

function loadTsx(relativePath, localMocks = {}) {
  const url = new URL("../" + relativePath.replace(/^\.\//, ""), import.meta.url);
  const source = readFileSync(url, "utf8");
  const { outputText } = ts.transpileModule(source, {
    fileName: relativePath,
    compilerOptions: {
      jsx: ts.JsxEmit.ReactJSX,
      module: ts.ModuleKind.CommonJS,
      target: ts.ScriptTarget.ES2022,
      esModuleInterop: true,
    },
  });
  const baseRequire = createRequire(url);
  const req = (id) => {
    if (Object.prototype.hasOwnProperty.call(localMocks, id)) return localMocks[id];
    return baseRequire(id);
  };
  const exports = {};
  new Function("require", "exports", outputText)(req, exports);
  return exports;
}

function node(type, id, props = {}, children = []) {
  return { type, id, props, children };
}

const pluginTree = loadTsx("./plugin/pluginTree.ts");
const pluginActions = loadTsx("./plugin/pluginActions.ts");
const keyboard = loadTsx("./launcher/keyboard.ts");
const contract = await import("../interaction/contract.ts");

const i18nMock = await import("../i18n/i18n.ts");
await i18nMock.loadLocale("zh-CN");
const { PluginView, formSubmission } = loadTsx("./components/PluginView.tsx", {
  "../i18n/i18n": i18nMock,
  "../ipc": { pluginDispatch: async () => undefined },
  "../launcher/keyboard": keyboard,
  "../interaction/contract": contract,
  "../plugin/pluginActions": pluginActions,
  "../plugin/pluginTree": pluginTree,
  "./ui/EmptyState": {
    EmptyState: ({ title, hint, hintRole }) =>
      createElement(
        "div",
        { className: "empty" },
        createElement("div", { className: "empty-title" }, title),
        hint ? createElement("div", { className: "empty-hint", role: hintRole }, hint) : null,
      ),
  },
});

function formTree() {
  const submit = node("Action", 12, {
    title: "Save",
    submitForm: true,
    onAction: { $fn: "12:onAction" },
  });
  return node(
    "Form",
    10,
    { actions: node("ActionPanel", 11, {}, [submit]) },
    [
      node("Form.TextField", 13, { id: "name", title: "Name", required: true }),
      node("Form.TextArea", 15, { id: "note", title: "Note" }),
      node("Form.Checkbox", 16, { id: "agree", title: "Agree" }),
    ],
  );
}

function render(root, items = [], selected = 0, sessionId = "sess-form") {
  return renderToStaticMarkup(
    createElement(PluginView, {
      root,
      items,
      selected,
      emptyText: "",
      sessionId,
    }),
  );
}

test("a form reports the handler of the panel and the values it receives", () => {
  const root = formTree();
  const { handler, plan } = formSubmission(root, { 13: "Flickdash", 16: true });
  assert.equal(handler, "12:onAction");
  assert.equal(plan.refusal, null);
  assert.deepEqual(plan.args, [{ name: "Flickdash", note: "", agree: true }]);
});

test("a form without a value refuses the submission and names the field", () => {
  const root = formTree();
  const { plan } = formSubmission(root, {});
  assert.equal(plan.refusal, "invalid");
  assert.equal(plan.problems.length, 1);
  assert.equal(plan.problems[0].name, "name");
  assert.ok(plan.problems[0].message.length > 0);
});

test("a submission that is on its way is not sent a second time", () => {
  const root = formTree();
  const { plan } = formSubmission(root, { 13: "Flickdash" }, true);
  assert.equal(plan.refusal, "in-flight");
  assert.equal(plan.args, null);
});

test("a form without a submit action has no handler", () => {
  const root = node("Form", 1, {}, [node("Form.TextField", 2, { id: "name", title: "Name" })]);
  const { handler, plan } = formSubmission(root, { 2: "x" });
  assert.equal(handler, null);
  assert.equal(plan.refusal, "no-handler");
});

test("the form of a plugin is drawn with its fields and its submit button", () => {
  const html = render(formTree());
  assert.match(html, /Name/);
  assert.match(html, /Note/);
  assert.match(html, /Agree/);
  assert.match(html, /Save/);
  assert.match(html, /form-required/);
});

test("a field the panel does not know says so instead of pretending", () => {
  const root = node("Form", 1, {}, [node("Form.ColorPicker", 2, { id: "color", title: "Color" })]);
  const html = render(root);
  assert.match(html, /form-unsupported/);
  assert.match(html, /Form\.ColorPicker/);
});

test("a view of a shape the panel does not draw is not drawn as a list", () => {
  const root = node("MenuBarExtra", 1, { title: "Menu" }, [
    node("MenuBarExtra.Item", 2, { title: "Item" }),
  ]);
  const html = render(root, [root.children[0]], 0, "sess-menu");
  assert.match(html, /empty-title/);
  assert.match(html, /MenuBarExtra/);
});

test("a password of a form is never drawn", () => {
  const root = node("Form", 1, {}, [
    node("Form.PasswordField", 2, { id: "token", title: "Token", value: "s3cret" }),
  ]);
  const html = render(root);
  assert.ok(!html.includes("s3cret"), "the secret must not appear in the markup");
});

test("the tags of a metadata list are drawn one by one", () => {
  const detail = node("Detail", 1, {
    title: "Doc",
    metadata: node("Detail.Metadata", 2, {}, [
      node("Detail.Metadata.TagList", 3, { title: "Tags" }, [
        node("Detail.Metadata.TagList.Item", 4, { text: "one" }),
        node("Detail.Metadata.TagList.Item", 5, { text: "two" }),
      ]),
    ]),
  });
  const html = render(detail);
  assert.match(html, /class="detail-tag">one</);
  assert.match(html, /class="detail-tag">two</);
});
