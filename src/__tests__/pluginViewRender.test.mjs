import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
import test from "node:test";
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import ts from "typescript";

import { formKeyDecision, formScope, submitPlan } from "../plugin/pluginTree.ts";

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

const pluginTree = loadTsx("./plugin/pluginTree.ts");
const pluginActions = loadTsx("./plugin/pluginActions.ts");
const keyboard = loadTsx("./launcher/keyboard.ts");
const contract = await import("../interaction/contract.ts");

const i18nMock = await import("../i18n/i18n.ts");
await i18nMock.loadLocale("zh-CN");
const { PluginView } = loadTsx("./components/PluginView.tsx", {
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

function node(type, id, props = {}, children = []) {
  return { type, id, props, children };
}

test("PluginView renders List with Detail and primary ActionPanel label", () => {
  const action = node("Action", 3, { title: "Open", onAction: { $fn: "3:onAction" } });
  const detail = node("List.Item.Detail", 4, {
    title: "Item Detail",
    markdown: [{ type: "paragraph", children: [{ type: "text", text: "Hello detail" }] }],
  });
  const item = node("List.Item", 2, {
    title: "First item",
    subtitle: "Sub",
    actions: node("ActionPanel", 5, {}, [action]),
    detail,
  });
  const root = node("List", 1, {}, [item]);

  const html = renderToStaticMarkup(
    createElement(PluginView, {
      root,
      items: [item],
      selected: 0,
      emptyText: "Empty",
      sessionId: "sess-list",
    }),
  );

  assert.match(html, /First item/);
  assert.match(html, /Sub/);
  assert.match(html, /Item Detail/);
  assert.match(html, /Hello detail/);
  assert.match(html, /Open/);
});

test("PluginView renders Grid and Form validation/submit state", () => {
  const gridItem = node("Grid.Item", 2, {
    title: "Tile A",
    content: "A",
    actions: node("ActionPanel", 3, {}, [
      node("Action", 4, { title: "Pick", onAction: { $fn: "4:onAction" } }),
    ]),
  });
  const gridRoot = node("Grid", 1, { columns: 2 }, [gridItem]);
  const gridHtml = renderToStaticMarkup(
    createElement(PluginView, {
      root: gridRoot,
      items: [gridItem],
      selected: 0,
      emptyText: "No tiles",
      sessionId: "sess-grid",
    }),
  );
  assert.match(gridHtml, /Tile A/);
  assert.match(gridHtml, /Pick/);

  const submit = node("Action", 12, {
    title: "Save",
    submitForm: true,
    onAction: { $fn: "12:onAction" },
  });
  const formRoot = node(
    "Form",
    10,
    { actions: node("ActionPanel", 11, {}, [submit]) },
    [
      node("Form.TextField", 13, { id: "name", title: "Name", required: true }),
      node("Form.PasswordField", 14, { id: "token", title: "Token" }),
    ],
  );
  const formHtml = renderToStaticMarkup(
    createElement(PluginView, {
      root: formRoot,
      items: [],
      selected: 0,
      emptyText: "",
      sessionId: "sess-form",
    }),
  );
  assert.match(formHtml, /Name/);
  assert.match(formHtml, /data-invalid="true"/);
  assert.match(formHtml, /role="alert"/);
  assert.match(formHtml, /disabled=""/);

  const refused = submitPlan(formRoot, "12:onAction", {}, false);
  assert.equal(refused.refusal, "invalid");
  const accepted = submitPlan(formRoot, "12:onAction", { 13: "Flickdash" }, false);
  assert.equal(accepted.refusal, null);
  assert.deepEqual(accepted.args, [{ name: "Flickdash", token: "" }]);
});

test("PluginView renders Markdown safely: raw HTML is escaped and blocked links lose href", () => {
  const detail = node("Detail", 1, {
    title: "Security",
    markdown: [
      {
        type: "paragraph",
        children: [
          { type: "text", text: "<script>alert(1)</script>" },
          {
            type: "link",
            children: [{ type: "text", text: "Blocked" }],
          },
          {
            type: "link",
            href: "https://example.com",
            children: [{ type: "text", text: "Allowed" }],
          },
          {
            type: "image",
            alt: "Remote pic",
            blocked: "remote-source",
          },
        ],
      },
    ],
  });

  const html = renderToStaticMarkup(
    createElement(PluginView, {
      root: detail,
      items: [],
      selected: 0,
      emptyText: "",
      sessionId: "sess-md",
    }),
  );

  assert.ok(!html.includes("<script>"), "raw script tag must not appear");
  assert.match(html, /&lt;script&gt;alert\(1\)&lt;\/script&gt;/);
  assert.match(html, /class="md-blocked"/);
  assert.match(html, /Blocked/);
  assert.match(html, /class="md-link"/);
  assert.match(html, /title="https:\/\/example\.com"/);
  assert.ok(!html.includes("<img"), "remote image must not render <img>");
  assert.match(html, /Remote pic/);
});

test("session switching isolates form scopes and IME composition blocks Enter submit", () => {
  const formA = node("Form", 1, {}, []);
  const formB = node("Form", 2, {}, []);
  assert.notEqual(formScope("session-a", formA), formScope("session-b", formA));
  assert.notEqual(formScope("session-a", formA), formScope("session-a", formB));

  const enter = { key: "Enter", keyCode: 13, metaKey: false, ctrlKey: false, repeat: false, nativeEvent: { isComposing: false } };
  const composingEnter = { key: "Enter", keyCode: 229, metaKey: false, ctrlKey: false, repeat: false, nativeEvent: { isComposing: true } };
  assert.equal(formKeyDecision(composingEnter, false, { inFlight: false }), "ignore");
  assert.equal(formKeyDecision(enter, true, { inFlight: false }), "ignore");
  assert.equal(formKeyDecision(enter, false, { inFlight: true }), "ignore");
  assert.equal(formKeyDecision(enter, false, { inFlight: false }), "submit");
});
