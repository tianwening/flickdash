import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";

import { loadTsx } from "./tsxHarness.mjs";

const source = readFileSync(
  new URL("../components/ClipboardHistory.tsx", import.meta.url),
  "utf8",
);
const i18nMock = await import("../i18n/i18n.ts");
const { toClip } = loadTsx("./ipc.ts", { "./i18n/i18n": i18nMock });
await i18nMock.loadLocale("zh-CN");
const components = loadTsx("./components/ClipboardHistory.tsx", { "../i18n/i18n": i18nMock });
const {
  ClipboardHistory, PREVIEW_MAX_CHARS, PINNED_BADGE, CONTENT_TYPE_LABELS,
  classifyClipText, contentTypeOf, clipRows, clampSelection, filterClips, previewOf,
  clipboardActionPlan,
} = components;

// Synthetic fixtures only: nothing in this file is real clipboard data.
let nextId = 0;
function clip(text, pinned = false) {
  nextId += 1;
  return { id: `clip:fixture-${nextId}`, text, pinned };
}

function render(props) {
  const base = {
    clips: [],
    query: "",
    selected: 0,
    memoryOnly: true,
    busy: false,
    error: null,
    onSelect: () => {},
    onRun: () => {},
    onTogglePin: () => {},
    onRemove: () => {},
    onClearUnpinned: () => {},
  };
  return renderToStaticMarkup(createElement(ClipboardHistory, { ...base, ...props }));
}

/** Mirrors core's `content_hash` de-duplication for one capture of `text`. */
function capture(entries, text) {
  const position = entries.findIndex((entry) => entry.text === text);
  if (position === -1) {
    entries.push(clip(text));
    return "added";
  }
  // Repeated content moves to the top instead of being stored twice.
  const [existing] = entries.splice(position, 1);
  entries.push(existing);
  return "moved_to_top";
}

test("an empty query keeps every entry in the order core sent", () => {
  const clips = [clip("第一份内容"), clip("Second entry"), clip("third")];
  assert.deepEqual(filterClips(clips, "").map((entry) => entry.text), [
    "第一份内容",
    "Second entry",
    "third",
  ]);
  assert.deepEqual(filterClips(clips, "  "), [], "a space is a real needle, not an empty query");
  assert.deepEqual(filterClips([], ""), []);
  assert.deepEqual(filterClips(null, "x"), []);
  assert.deepEqual(filterClips(undefined, undefined), []);
  const sparse = [null, undefined, clip("有效")];
  assert.deepEqual(filterClips(sparse, "").map((entry) => entry.text), ["有效"]);
});

test("filtering is a case-insensitive substring match on text and preview", () => {
  const clips = [clip("Release Notes 2026"), clip("发布说明"), clip("npm run build")];
  assert.deepEqual(filterClips(clips, "release").map((entry) => entry.text), ["Release Notes 2026"]);
  assert.deepEqual(filterClips(clips, "NOTES").length, 1);
  assert.deepEqual(filterClips(clips, "发布").map((entry) => entry.text), ["发布说明"]);
  assert.deepEqual(filterClips(clips, "run build").length, 1, "inner spaces still match");
  assert.deepEqual(filterClips(clips, "不存在"), []);
  assert.deepEqual(filterClips([clip("大小写 MiXeD")], "mixed").length, 1);

  const long = `${"头部".repeat(60)}尾巴关键词`;
  const rows = clipRows([clip(long)], "尾巴关键词");
  assert.equal(rows.length, 1, "a hit behind the preview cut is still found");
  assert.ok(rows[0].preview.endsWith("…"));
  assert.ok(!rows[0].preview.includes("尾巴关键词"));
});

test("pinned entries come first without re-ordering core's sequence", () => {
  const clips = [clip("newest"), clip("pinned-old", true), clip("middle"), clip("pinned-new", true)];
  assert.deepEqual(filterClips(clips, "").map((entry) => entry.text), [
    "pinned-old",
    "pinned-new",
    "newest",
    "middle",
  ]);
  const rows = clipRows(clips, "");
  assert.deepEqual(rows.map((row) => row.pinned), [true, true, false, false]);
  assert.deepEqual(rows.map((row) => row.badge), [PINNED_BADGE, PINNED_BADGE, null, null]);
  assert.equal(PINNED_BADGE, "置顶");
  assert.deepEqual(
    clipRows(clips, "pinned").map((row) => row.clip.text),
    ["pinned-old", "pinned-new"],
  );
});

test("identical content appears once and a second capture moves to the top", () => {
  const entries = [];
  assert.equal(capture(entries, "重复内容"), "added");
  assert.equal(capture(entries, "另一条"), "added");
  assert.equal(capture(entries, "重复内容"), "moved_to_top");
  assert.equal(entries.length, 2, "the history did not grow");
  // Core returns the most recently used entry first; mirror that here.
  const clips = [...entries].reverse();
  assert.equal(clips[0].text, "重复内容");
  assert.deepEqual(filterClips(clips, "重复").length, 1);

  const duplicated = [clip("同一段文本"), clip("同一段文本"), clip("同一段文本", true)];
  assert.equal(filterClips(duplicated, "").length, 1, "the same text is one row");
  assert.equal(filterClips(duplicated, "")[0].pinned, true, "the pinned copy survives");
  assert.equal(clipRows(duplicated, "").length, 1);

  const images = [
    { id: "clip:a", text: "", pinned: false },
    { id: "clip:b", text: "", pinned: false },
  ];
  assert.equal(filterClips(images, "").length, 2, "text-less entries keep their own identity");
});

test("previews stay on one line and are cut with an ellipsis", () => {
  assert.equal(previewOf("第一行\n第二行\t制表", 80), "第一行 第二行 制表");
  assert.equal(previewOf("abcdef", 3), "ab…");
  assert.equal(previewOf("备忘录内容测试", 4), "备忘录…");
  assert.equal(previewOf("备忘录内容测试", 7), "备忘录内容测试");
  assert.equal(previewOf("  前后空白  ", 80), "前后空白");
  assert.equal(previewOf("", 80), "");
  assert.equal(previewOf("零宽\u200b内容", 80), "零宽 内容", "format characters are flattened");
  assert.equal(previewOf("no cut", 0), "no cut");
  assert.equal(previewOf("no cut", -5), "no cut");
  assert.equal(previewOf("😀😀😀", 2), "😀…", "surrogate pairs are never split");
  assert.equal(previewOf(null, 10), "");
  assert.equal(previewOf(undefined, 10), "");
  assert.equal(previewOf("   ", 10), "");
  assert.equal(PREVIEW_MAX_CHARS, 64);

  const rows = clipRows([clip(`第\n二行 ${"x".repeat(200)}`)], "");
  assert.ok(!/[\n\r\t]/.test(rows[0].preview), "the preview is single line");
  assert.equal(Array.from(rows[0].preview).length, PREVIEW_MAX_CHARS);
  assert.ok(rows[0].preview.endsWith("…"));
  assert.equal(clipRows([{ id: "clip:img", text: "", pinned: false }], "")[0].preview, "");
});

test("the selection is clamped when the list shrinks under it", () => {
  assert.equal(clampSelection(0, 3), 0);
  assert.equal(clampSelection(2, 3), 2);
  assert.equal(clampSelection(3, 3), 2, "one past the end is the last row");
  assert.equal(clampSelection(9, 3), 2);
  assert.equal(clampSelection(-4, 3), 0);
  assert.equal(clampSelection(1.7, 3), 1, "a fractional index is truncated");
  assert.equal(clampSelection(NaN, 3), 0);
  assert.equal(clampSelection(Infinity, 3), 2);
  assert.equal(clampSelection(5, 0), 0);
  assert.equal(clampSelection(5, -1), 0);
  assert.equal(clampSelection(undefined, 2), 0);
});

test("the empty state, the disabled state and errors render without content", () => {
  const empty = render({ clips: [], query: "" });
  assert.ok(empty.includes("剪贴板历史为空"));
  assert.ok(!empty.includes("data-index"));

  const noMatch = render({ clips: [clip("内部内容")], query: "zzz" });
  assert.ok(noMatch.includes("没有匹配的剪贴板内容"));
  assert.ok(!noMatch.includes("内部内容"), "a filtered-out entry is not rendered");
  assert.ok(!noMatch.includes("data-index"));

  const disabled = render({ clips: [clip("机密文本")], memoryOnly: false });
  assert.ok(disabled.includes("剪贴板历史已停用"));
  assert.ok(!disabled.includes("机密文本"), "the disabled notice renders no clipboard content");
  assert.ok(!disabled.includes("data-index"));
  assert.ok(!disabled.includes("清空未置顶"), "no action is offered while disabled");

  const failed = render({ clips: [], error: "内存剪贴板不可用" });
  assert.ok(failed.includes('role="alert"'));
  assert.ok(failed.includes("内存剪贴板不可用"));
});

test("rows carry data-index, the pinned badge and the action buttons", () => {
  const clips = [clip("置顶条目", true), clip("普通条目")];
  const html = render({ clips, query: "", selected: 1 });
  assert.ok(html.includes('data-index="0"'));
  assert.ok(html.includes('data-index="1"'));
  assert.equal(html.split(`<span class="row-kind">${PINNED_BADGE}</span>`).length - 1, 1);
  // The actions of a row live in the action panel of the view, so they are
  // described by the plan and not drawn in the row itself.
  const plan = clipboardActionPlan({
    active: { clip: clips[1], preview: "普通条目", pinned: false, contentType: "text", badge: null },
    unpinned: 1,
    total: 2,
    running: false,
    hasClearAll: true,
  });
  assert.deepEqual(plan.map((action) => action.id), [
    "restore",
    "copy-text",
    "toggle-pin",
    "remove",
    "clear-unpinned",
    "clear-all",
  ]);
  assert.equal(plan.find((action) => action.id === "toggle-pin").title, "置顶", "the unpinned row offers to pin");
  assert.ok(plan.some((action) => action.title === "移除"));
  assert.ok(plan.some((action) => action.title === "恢复"));
  assert.ok(plan.some((action) => action.title === "清空未置顶"));
  const pinnedPlan = clipboardActionPlan({
    active: { clip: clips[0], preview: "置顶条目", pinned: true, contentType: "text", badge: PINNED_BADGE },
    unpinned: 1,
    total: 2,
    running: false,
    hasClearAll: false,
  });
  assert.equal(pinnedPlan.find((action) => action.id === "toggle-pin").title, "取消置顶");
  assert.ok(!pinnedPlan.some((action) => action.id === "clear-all"));
  assert.ok(html.includes('aria-selected="true"'));
  assert.ok(html.includes("置顶条目"));
  assert.ok(html.includes("普通条目"));
  assert.equal(html.split('class="row selected"').length - 1, 1, "one row is highlighted");
  assert.equal(html.split('role="option"').length - 1, 2);
  assert.ok(!html.includes("results stale"), "not stale while idle");
});

test("an out of range selection still highlights the last row", () => {
  const html = render({ clips: [clip("only"), clip("second")], selected: 7 });
  assert.ok(html.includes('data-index="0"'));
  assert.ok(html.includes('data-index="1"'));
  assert.equal(html.split('aria-selected="true"').length - 1, 1);
  assert.match(html, /data-index="1"[^>]*aria-selected="true"/);
});

test("content only ever reaches the rendered text, never an attribute or a log", () => {
  const secret = "fixture-token-do-not-log";
  const html = render({ clips: [clip(`token ${secret} 结尾`)], query: secret });
  const occurrences = html.split(secret).length - 1;
  // The entry is drawn twice: in its row and in the preview of the row that
  // is selected. Both are text, and neither is an attribute.
  assert.ok(occurrences >= 1, "the entry text is rendered as text");
  assert.ok(html.includes(`>token ${secret} 结尾<`), "it sits inside the row title");
  for (const attribute of ["title", "value", "href", "alt", "placeholder", "data-clip", "src"]) {
    assert.ok(!html.includes(`${attribute}="${secret}`), `${attribute} must not carry content`);
  }
  assert.ok(!/<(script|iframe|object|embed)/i.test(html));
  assert.ok(!/<input/i.test(html), "the query belongs to the launcher input, not this view");
  assert.ok(!/console\s*\./.test(source), "the component source never logs");
  assert.ok(!/localStorage|sessionStorage|navigator\.clipboard/.test(source));
});

test("an image placeholder row reports its size instead of empty text", () => {
  const image = {
    id: "clip:image-1", text: "", pinned: false,
    kind: "image", byteSize: 2048, createdAt: 1, lastUsed: 1,
  };
  const html = render({ clips: [image], query: "" });
  assert.ok(html.includes("图片占位 · 2048 B"));
  assert.ok(!html.includes("undefined"));
  const bare = render({ clips: [{ id: "clip:plain", text: "", pinned: false }], query: "" });
  assert.ok(bare.includes("（无文本内容）"));
  assert.equal(filterClips([image], "").length, 1);
  assert.deepEqual(filterClips([image], "图片", "image"), [image]);
  assert.deepEqual(filterClips([image], "图片", "text"), []);
});

test("image dimensions appear in the first render before the preview is available", () => {
  const image = toClip({
    id: "clip:image", kind: "image", text: null, byte_size: 2048,
    pinned: false, created_at: 1, last_used: 1,
    image_dimensions: { width: 1632, height: 1802 },
  });
  const html = render({ clips: [image] });
  assert.match(html, /class="row-title">图片 \(1632×1802\)<\/span>/);
  assert.match(html, />1632 × 1802</);
  assert.doesNotMatch(html, /图片占位|重新复制原图/);
  assert.deepEqual(filterClips([clip("ordinary text"), image], "1632 x 1802", "image"), [image]);
  assert.deepEqual(filterClips([image], "1632×1000"), []);
});

test("a busy list is marked stale and its buttons are disabled", () => {
  const html = render({ clips: [clip("忙碌中")], busy: true });
  assert.ok(html.includes("results stale"), "the list is marked stale");
  assert.ok(html.includes('aria-busy="true"'));
  const plan = clipboardActionPlan({
    active: { clip: clip("忙碌中"), preview: "忙碌中", pinned: false, contentType: "text", badge: null },
    unpinned: 1,
    total: 1,
    running: true,
    hasClearAll: false,
  });
  assert.ok(plan.every((action) => action.disabled), "every action is refused while busy");
});

test("clearing unpinned entries is refused when nothing can be cleared", () => {
  const allPinned = clipboardActionPlan({
    active: null,
    unpinned: 0,
    total: 1,
    running: false,
    hasClearAll: false,
  });
  const clearUnpinned = allPinned.find((action) => action.id === "clear-unpinned");
  assert.ok(clearUnpinned, "the action stays visible");
  assert.equal(clearUnpinned.disabled, true, "but it cannot run");
  const clearable = clipboardActionPlan({
    active: null,
    unpinned: 1,
    total: 1,
    running: false,
    hasClearAll: false,
  });
  assert.equal(
    clearable.find((action) => action.id === "clear-unpinned").disabled,
    false,
    "an unpinned entry can be cleared",
  );
});

test("content types classify links, colors, code, text and images", () => {
  assert.equal(classifyClipText("https://example.com/path"), "link");
  assert.equal(classifyClipText("http://localhost:3000"), "link");
  assert.equal(classifyClipText("#ff00aa"), "color");
  assert.equal(classifyClipText("rgb(10, 20, 30)"), "color");
  assert.equal(classifyClipText("const add = (a, b) => a + b;"), "code");
  assert.equal(classifyClipText("普通文本"), "text");
  assert.equal(contentTypeOf({ id: "clip:img", text: "", kind: "image", pinned: false }), "image");
  assert.equal(CONTENT_TYPE_LABELS.link, "链接");
});

test("type filtering narrows rows and renders tabs when callback is provided", () => {
  const clips = [
    clip("https://example.com"),
    clip("#336699"),
    clip("export function run() { return 1; }"),
    clip("购物清单"),
    { id: "clip:img-1", text: "", kind: "image", byteSize: 512, pinned: false },
  ];
  assert.equal(filterClips(clips, "", "link").length, 1);
  assert.equal(filterClips(clips, "", "color").length, 1);
  assert.equal(filterClips(clips, "", "code").length, 1);
  assert.equal(filterClips(clips, "", "text").length, 1);
  assert.equal(filterClips(clips, "", "image").length, 1);
  assert.equal(clipRows(clips, "", "color")[0].contentType, "color");

  const html = render({
    clips,
    typeFilter: "link",
    onTypeFilterChange: () => {},
    onClearAll: () => {},
  });
  assert.ok(html.includes("https://example.com"));
  assert.ok(!html.includes("购物清单"));
  const plan = clipboardActionPlan({
    active: clipRows(clips, "", "link")[0],
    unpinned: clips.length,
    total: clips.length,
    running: false,
    hasClearAll: true,
  });
  assert.ok(plan.some((action) => action.id === "clear-all" && action.title === "清空全部"));
});

test("ClipboardHistory keeps all hooks unconditional across memoryOnly transitions", async () => {
  const { readFileSync } = await import("node:fs");
  const source = readFileSync(
    new URL("../components/ClipboardHistory.tsx", import.meta.url),
    "utf8",
  ).replace(/\r\n/g, "\n");
  const start = source.indexOf("export function ClipboardHistory(");
  const end = source.indexOf("\nfunction typeIcon(", start);
  assert.ok(start !== -1 && end > start);
  const body = source.slice(start, end);
  const firstReturn = body.indexOf("\n  if (!enabled) {\n    return (");
  const lastHook = Math.max(
    body.lastIndexOf("useState("),
    body.lastIndexOf("useEffect("),
    body.lastIndexOf("useMemo("),
    body.lastIndexOf("useCallback("),
    body.lastIndexOf("useRef("),
  );
  assert.ok(firstReturn > lastHook, "every hook in ClipboardHistory must run before any early return");
});

test("clipboard preview keeps a fixed info height so adjacent panes do not jump", () => {
  assert.ok(source.includes("flex h-[46%] min-h-0 shrink-0 flex-col pt-1.5"));
  assert.ok(!source.includes("max-h-[46%]"));
});
