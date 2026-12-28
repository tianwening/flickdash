import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";

import { loadTsx } from "./tsxHarness.mjs";

const source = readFileSync(
  new URL("../components/SnippetsView.tsx", import.meta.url),
  "utf8",
);
const i18nMock = await import("../i18n/i18n.ts");
await i18nMock.loadLocale("zh-CN");
const loaded = loadTsx("./components/SnippetsView.tsx", { "../i18n/i18n": i18nMock });

const {
  SnippetsView,
  PREVIEW_MAX_CHARS,
  CLIPBOARD_DISABLED_FALLBACK,
  clampSelection,
  previewOf,
  filterSnippets,
  snippetRows,
  expandSnippetPreview,
  resolveSnippetKeyAction,
} = loaded;

let nextId = 0;
function snippet(name, keyword, body) {
  nextId += 1;
  return { id: `snip:fixture-${nextId}`, name, keyword, body };
}

function render(props) {
  const defaults = {
    snippets: [],
    query: "",
    selected: 0,
    clipboardEnabled: true,
    disabled: false,
    clipboardText: null,
    busy: false,
    error: null,
    now: new Date("2026-12-22T09:05:00"),
    onSelect: () => {},
    onExpand: () => {},
    onCopy: () => {},
    onBack: () => {},
  };
  return renderToStaticMarkup(createElement(SnippetsView, { ...defaults, ...props }));
}

function findElements(node, predicate, collected = []) {
  if (!node || typeof node !== "object") return collected;
  if (Array.isArray(node)) {
    for (const child of node) findElements(child, predicate, collected);
    return collected;
  }
  if (predicate(node)) collected.push(node);
  const children = node.props?.children;
  if (children !== undefined) findElements(children, predicate, collected);
  return collected;
}

test("keyword search supports empty query, Chinese, case-insensitive, and all fields", () => {
  const entries = [
    snippet("日报模板", ";daily", "今天完成了 {cursor}"),
    snippet("Release Note", ";rel", "Published on {date}"),
    snippet("Signature", ";sig", "谢谢支持 Flickdash"),
  ];
  assert.equal(filterSnippets(entries, "").length, 3);
  assert.equal(filterSnippets(entries, "   ").length, 3);
  assert.equal(filterSnippets(null, "test").length, 0);
  assert.equal(filterSnippets(undefined, undefined).length, 0);
  assert.equal(filterSnippets([null, undefined, entries[0]], "").length, 1);

  assert.deepEqual(
    filterSnippets(entries, "日报").map((entry) => entry.name),
    ["日报模板"],
  );
  assert.deepEqual(
    filterSnippets(entries, "RELEASE").map((entry) => entry.name),
    ["Release Note"],
  );
  assert.deepEqual(
    filterSnippets(entries, ";REL").map((entry) => entry.name),
    ["Release Note"],
  );
  assert.deepEqual(
    filterSnippets(entries, "flickdash").map((entry) => entry.name),
    ["Signature"],
  );
  assert.deepEqual(
    filterSnippets(entries, "谢谢").map((entry) => entry.name),
    ["Signature"],
  );
  assert.deepEqual(filterSnippets(entries, "不存在的关键词"), []);

  const rows = snippetRows(entries, "日报");
  assert.equal(rows.length, 1);
  assert.equal(rows[0].keywordBadge, ";daily");
  assert.equal(rows[0].preview, "今天完成了 {cursor}");
});

test("placeholder preview calculates Unicode cursor position for Chinese and emoji", () => {
  const chinese = expandSnippetPreview("你好世界{cursor}结束");
  assert.equal(chinese.text, "你好世界结束");
  assert.equal(chinese.beforeCursor, "你好世界");
  assert.equal(chinese.afterCursor, "结束");
  assert.equal(chinese.cursor, 4);
  assert.equal(chinese.codePointLength, 6);
  assert.deepEqual(chinese.placeholders, ["cursor"]);

  const emoji = expandSnippetPreview("你好🚀{cursor}世界😀");
  assert.equal(emoji.text, "你好🚀世界😀");
  assert.equal(emoji.beforeCursor, "你好🚀");
  assert.equal(emoji.afterCursor, "世界😀");
  assert.equal(emoji.cursor, 3);
  assert.equal(emoji.codePointLength, 6);

  const noCursor = expandSnippetPreview("纯文本 {date} 内容", {
    dateText: "2026-12-22",
  });
  assert.equal(noCursor.text, "纯文本 2026-12-22 内容");
  assert.equal(noCursor.cursor, null);
  assert.equal(noCursor.beforeCursor, noCursor.text);
  assert.equal(noCursor.afterCursor, "");
  assert.equal(noCursor.codePointLength, Array.from("纯文本 2026-12-22 内容").length);

  const multiCursor = expandSnippetPreview("甲{cursor}乙{cursor}丙");
  assert.equal(multiCursor.text, "甲乙丙");
  assert.equal(multiCursor.cursor, 1);
});

test("placeholder preview expands date, time, clipboard, and preserves unknown tokens", () => {
  const now = new Date("2026-12-22T09:05:00");
  const enabled = expandSnippetPreview(
    "日期 {date} 时间 {time} 剪贴板 {clipboard} 未知 {author}{cursor}",
    { now, clipboardEnabled: true, clipboardText: "合成文本" },
  );
  assert.equal(enabled.text, "日期 2026-12-22 时间 09:05 剪贴板 合成文本 未知 {author}");
  assert.equal(enabled.cursor, Array.from(enabled.text).length);
  assert.deepEqual(enabled.placeholders, ["date", "time", "clipboard", "cursor"]);
  assert.deepEqual(enabled.disabledPlaceholders, []);
  assert.deepEqual(enabled.unknownPlaceholders, ["author"]);

  const disabled = expandSnippetPreview("内容：{clipboard}{cursor}", {
    clipboardEnabled: false,
    clipboardText: "绝不应该出现",
  });
  assert.equal(disabled.text, `内容：${CLIPBOARD_DISABLED_FALLBACK}`);
  assert.ok(!disabled.text.includes("绝不应该出现"));
  assert.deepEqual(disabled.disabledPlaceholders, ["clipboard"]);
});

test("previewOf stays single line and cuts by code points", () => {
  assert.equal(PREVIEW_MAX_CHARS, 64);
  assert.equal(previewOf("第一行\n第二行\t内容", 80), "第一行 第二行 内容");
  assert.equal(previewOf("😀😀😀", 2), "😀…");
  assert.equal(previewOf("无截断", 0), "无截断");
  assert.equal(previewOf(undefined, 10), "");
});

test("keyboard navigation handles ArrowUp, ArrowDown, Enter, Escape boundaries", () => {
  assert.deepEqual(resolveSnippetKeyAction("ArrowUp", 0, 3), { type: "select", index: 0 });
  assert.deepEqual(resolveSnippetKeyAction("ArrowUp", 2, 3), { type: "select", index: 1 });
  assert.deepEqual(resolveSnippetKeyAction("ArrowDown", 0, 3), { type: "select", index: 1 });
  assert.deepEqual(resolveSnippetKeyAction("ArrowDown", 2, 3), { type: "select", index: 2 });
  assert.deepEqual(resolveSnippetKeyAction("Enter", 1, 3), { type: "expand", index: 1 });
  assert.deepEqual(resolveSnippetKeyAction("Enter", 9, 3), { type: "expand", index: 2 });
  assert.deepEqual(resolveSnippetKeyAction("Enter", 0, 0), { type: "none" });
  assert.deepEqual(resolveSnippetKeyAction("Enter", 1, 3, true), { type: "none" });
  assert.deepEqual(resolveSnippetKeyAction("Escape", 1, 3), { type: "back" });
  assert.deepEqual(resolveSnippetKeyAction("Escape", 0, 0, true), { type: "back" });
  assert.deepEqual(resolveSnippetKeyAction("ArrowLeft", 1, 3), { type: "none" });

  assert.equal(clampSelection(-2, 4), 0);
  assert.equal(clampSelection(10, 4), 3);
  assert.equal(clampSelection(NaN, 4), 0);
  assert.equal(clampSelection(0, 0), 0);
});

test("disabled clipboard does not invoke copy callback and renders clear notice", () => {
  const entry = snippet("回执", ";ack", "已收到：{clipboard}{cursor}");
  let copyCalls = 0;
  let expandCalls = 0;
  let backCalls = 0;

  const html = render({
    snippets: [entry],
    clipboardEnabled: false,
    clipboardText: "敏感剪贴板样本",
  });
  assert.ok(html.includes("剪贴板已禁用"));
  assert.ok(!html.includes("敏感剪贴板样本"));
  assert.ok(html.includes("含已停用的剪贴板占位符"));
  assert.match(html, /disabled=""[^>]*>复制</);

  const tree = SnippetsView({
    snippets: [entry],
    query: "",
    selected: 0,
    clipboardEnabled: false,
    disabled: false,
    clipboardText: "敏感剪贴板样本",
    onSelect: () => {},
    onExpand: () => {
      expandCalls += 1;
    },
    onCopy: () => {
      copyCalls += 1;
    },
    onBack: () => {
      backCalls += 1;
    },
  });

  const copyButtons = findElements(
    tree,
    // The copy control is a shared button component, so the element is
    // found by what it says and not by the name of its type.
    (node) => node.props?.children === "复制" && typeof node.props?.onClick === "function",
  );
  assert.equal(copyButtons.length, 1);
  assert.equal(copyButtons[0].props.disabled, true);
  copyButtons[0].props.onClick({ stopPropagation: () => {} });
  assert.equal(copyCalls, 0);

  const section = tree;
  section.props.onKeyDown({ key: "Enter", preventDefault: () => {} });
  assert.equal(expandCalls, 1);
  assert.equal(copyCalls, 0);

  section.props.onKeyDown({ key: "Escape", preventDefault: () => {} });
  assert.equal(backCalls, 1);
});

test("disabled mode blocks expand and copy callbacks while allowing Escape", () => {
  const entry = snippet("模板", ";tpl", "正文 {cursor}");
  let expandCalls = 0;
  let copyCalls = 0;
  let backCalls = 0;

  const html = render({
    snippets: [entry],
    clipboardEnabled: true,
    disabled: true,
  });
  assert.ok(html.includes("文本片段操作已禁用"));
  assert.match(html, /disabled=""[^>]*>展开</);
  assert.match(html, /disabled=""[^>]*>复制</);

  const tree = SnippetsView({
    snippets: [entry],
    query: "",
    selected: 0,
    clipboardEnabled: true,
    disabled: true,
    onSelect: () => {},
    onExpand: () => {
      expandCalls += 1;
    },
    onCopy: () => {
      copyCalls += 1;
    },
    onBack: () => {
      backCalls += 1;
    },
  });

  tree.props.onKeyDown({ key: "Enter", preventDefault: () => {} });
  assert.equal(expandCalls, 0);
  assert.equal(copyCalls, 0);

  tree.props.onKeyDown({ key: "Escape", preventDefault: () => {} });
  assert.equal(backCalls, 1);
});

test("empty state, errors, selected row, and cursor preview render correctly", () => {
  const emptyHtml = render({ snippets: [], query: "" });
  assert.ok(emptyHtml.includes("暂无文本片段"));
  assert.ok(!emptyHtml.includes("data-index"));

  const noMatchHtml = render({
    snippets: [snippet("内部片段", ";secret", "隐藏正文")],
    query: "zzz",
  });
  assert.ok(noMatchHtml.includes("没有匹配的文本片段"));
  assert.ok(!noMatchHtml.includes("隐藏正文"));

  const errorHtml = render({ snippets: [], error: "片段读取失败" });
  assert.ok(errorHtml.includes('role="alert"'));
  assert.ok(errorHtml.includes("片段读取失败"));

  const listHtml = render({
    snippets: [
      snippet("第一条", ";one", "开始{cursor}结束"),
      snippet("第二条", ";two", "没有光标"),
    ],
    selected: 0,
  });
  assert.ok(listHtml.includes('data-index="0"'));
  assert.ok(listHtml.includes('data-index="1"'));
  assert.match(listHtml, /data-index="0"[^>]*aria-selected="true"/);
  assert.ok(listHtml.includes('class="snippet-cursor"'));
  assert.ok(listHtml.includes("光标位置：2 / 4 字符"));
});

test("query and content never reach logs, storage, system clipboard, or attributes", () => {
  const secret = "snippet-fixture-do-not-log";
  const html = render({
    snippets: [snippet("合成片段", ";syn", `内容 ${secret} 结尾`)],
    query: secret,
  });
  for (const attribute of ["title", "value", "href", "alt", "placeholder", "data-snippet", "src"]) {
    assert.ok(!html.includes(`${attribute}="${secret}`), `${attribute} must not carry content`);
  }
  assert.ok(!/<input/i.test(html));
  assert.ok(!/<(script|iframe|object|embed)/i.test(html));
  assert.ok(!/console\s*\./.test(source), "component must never log");
  assert.ok(!/localStorage|sessionStorage|navigator\.clipboard/.test(source));
});

test("snippet preview box keeps a fixed height across snippets of different lengths", () => {
  assert.ok(source.includes("m-0 h-[180px] overflow-y-auto"));
  assert.ok(!source.includes("max-h-[180px]"));
});
