import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
import test from "node:test";
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import ts from "typescript";
import { loadTsx } from "./tsxHarness.mjs";

const source = readFileSync(
  new URL("../components/FileSearch.tsx", import.meta.url),
  "utf8",
);
const { outputText } = ts.transpileModule(source, {
  fileName: "FileSearch.tsx",
  compilerOptions: {
    jsx: ts.JsxEmit.ReactJSX,
    module: ts.ModuleKind.CommonJS,
    target: ts.ScriptTarget.ES2022,
  },
});
const components = {};
const i18nMock = await import("../i18n/i18n.ts");
const dateGroupMock = await import("../lib/dateGroup.ts");
await i18nMock.loadLocale("zh-CN");
const fileSearchLogicMock = loadTsx("./lib/fileSearchLogic.ts", { "../i18n/i18n": i18nMock });
const { formatDisplayPath } = fileSearchLogicMock;
const filePagingMock = loadTsx("./lib/filePaging.ts", {
  "./fileSearchLogic": fileSearchLogicMock,
});
const useVirtualRowsMod = loadTsx("./hooks/useVirtualRows.ts");
const fileKindIconMod = loadTsx("./components/icons/FileKindIcon.tsx");
const videoPreviewMock = loadTsx("./lib/videoPreview.ts");
const baseRequire = createRequire(import.meta.url);
new Function("require", "exports", outputText)(
  (id) => {
    if (id === "../i18n/i18n") return i18nMock;
    if (id === "../hooks/useVirtualRows") return useVirtualRowsMod;
    if (id === "../lib/dateGroup") return dateGroupMock;
    if (id === "../lib/fileSearchLogic") return fileSearchLogicMock;
    if (id === "../lib/filePaging") return filePagingMock;
    if (id === "../lib/videoPreview") return videoPreviewMock;
    if (id === "./icons/FileKindIcon") return fileKindIconMod;
    if (id === "../ipc") {
      return {
        filePreviewImage: async () => null,
        filePreviewText: async () => null,
        filePreviewDocument: async () => null,
        fileVideoPoster: async () => null,
        fileMediaUrl: (filePath) => `flickdash-media://local${filePath}`,
      };
    }
    if (id === "./ui/EmptyState") {
      return {
        EmptyState: ({ title, hint, hintRole }) =>
          createElement(
            "div",
            { className: "empty" },
            createElement("div", { className: "empty-title" }, title),
            hint ? createElement("div", { className: "empty-hint", role: hintRole }, hint) : null,
          ),
      };
    }
    if (id === "./ui/LoadingState") {
      return {
        LoadingState: ({ label }) => createElement("div", { role: "status" }, label),
      };
    }
    return baseRequire(id);
  },
  components,
);

const {
  acceptRows,
  activation,
  clampSelection,
  extensionOf,
  fileRows,
  isDisplayable,
  isSafePath,
  kindLabel,
  needsDisambiguation,
  parentPath,
  partitionRows,
  previewPath,
  rowSubtitle,
  FileSearch,
  FilePreviewBody,
  filterKindOf,
  kindIdOf,
  previewKindOf,
  PATH_WIDTH,
  PREVIEW_WIDTH,
} = components;
const { kindKeyOf, onScreenVideoPaths, recentFileFilter } = fileSearchLogicMock;

/** Synthetic rows only. No path below is read, listed or opened. */
function row(name, path, isDir = false, subtitle = "", extra = {}) {
  return { name, path, isDir, subtitle, size: 12, modified: 1_700_000_000, ...extra };
}

const LONG_PATH = "/Users/tester/Project/flickdash/src-tauri/crates/core/src/files.rs";
const WIN_PATH = "C:\\Users\\tester\\Documents\\Reports\\quarterly-summary.md";

function render(overrides = {}) {
  const calls = { select: [], run: [] };
  const props = {
    rows: [row("files.rs", "/demo/files.rs", false, "/demo")],
    query: "",
    selected: 0,
    indexed: 12,
    loading: false,
    requestId: 1,
    error: null,
    onSelect: (index) => calls.select.push(index),
    onRun: (rowValue, index) => calls.run.push([rowValue.path, index]),
    ...overrides,
  };
  return { html: renderToStaticMarkup(createElement(FileSearch, props)), calls };
}

function text(html) {
  return html.replace(/<[^>]+>/g, "");
}

test("no index shows the appropriate empty state instead of rows", () => {
  const { html } = render({ indexed: 0, rows: [row("a.txt", "/demo/a.txt")] });
  assert.ok(html.includes("暂无文件索引"), html);
  assert.ok(!html.includes("a.txt"), "no row may be drawn without a listing");
  assert.ok(!html.includes("data-index"));
  assert.ok(!html.includes("undefined") && !html.includes("NaN"));

  const noRoots = render({ indexed: 0, authorizedRoots: 0, rows: [] }).html;
  assert.ok(noRoots.includes("尚未授权搜索目录"), noRoots);

  const emptyRoots = render({ indexed: 0, authorizedRoots: 1, rows: [] }).html;
  assert.ok(emptyRoots.includes("未索引到文件"), emptyRoots);
});

test("file search list stays clean without an inline truncation disclaimer", () => {
  const { html } = render({
    indexed: 1,
    rows: [row("a.txt", "/demo/a.txt")],
  });
  assert.ok(!html.includes("索引已达到数量或深度上限，仅展示部分结果"), html);
});

test("an empty result keeps the notice about the query away from any row", () => {
  const { html } = render({ rows: [] });
  assert.ok(html.includes("没有匹配的文件"), html);
  assert.ok(!html.includes("<li"), "no row element");
  const searching = render({ rows: [], loading: true }).html;
  assert.ok(searching.includes("正在搜索文件…"), searching);
});

test("two files with the same name both show a path that tells them apart", () => {
  const rows = [
    row("report.md", "/demo/alpha/report.md", false, "…/alpha"),
    row("report.md", "/demo/beta/report.md", false, "…/beta"),
    row("only.md", "/demo/only.md", false, "/demo"),
  ];
  assert.deepEqual(
    [...needsDisambiguation(rows)].sort(),
    ["/demo/alpha/report.md", "/demo/beta/report.md"],
  );
  const { html } = render({ rows });
  const subtitles = [...html.matchAll(/<span class="row-subtitle">([^<]*)<\/span>/g)].map(
    (match) => match[1],
  );
  assert.deepEqual(subtitles, ["/demo/alpha", "/demo/beta", "/demo"]);
  assert.ok(subtitles[0] !== subtitles[1]);
  // The page shortens the parent itself for an ambiguous name, so a collapsed
  // subtitle from the backend cannot hide the difference.
  const collapsed = [
    row("notes.txt", "/very/deep/one/place/notes.txt", false, "…/place"),
    row("notes.txt", "/other/deep/two/place/notes.txt", false, "…/place"),
  ];
  const drawn = render({ rows: collapsed }).html;
  const again = [...drawn.matchAll(/<span class="row-subtitle">([^<]*)<\/span>/g)].map(
    (match) => match[1],
  );
  assert.notEqual(again[0], again[1]);
  assert.equal(again[0], previewPath("/very/deep/one/place", PATH_WIDTH));
});

test("a long path is shortened in the middle and keeps its head and tail", () => {
  assert.equal(previewPath(LONG_PATH, 240), LONG_PATH);
  assert.equal(previewPath(LONG_PATH, LONG_PATH.length), LONG_PATH);
  const shortened = previewPath(LONG_PATH, 40);
  assert.equal([...shortened].length, 40);
  // Head and tail survive, the middle is dropped around one ellipsis.
  assert.equal(shortened, "/Users/tester/Proje…es/core/src/files.rs");
  assert.equal(shortened.indexOf("…"), 19);
  assert.equal(previewPath(LONG_PATH, 41), "/Users/tester/Projec…es/core/src/files.rs");
  assert.equal(previewPath("abcdefgh", 5), "ab…gh");
  assert.equal(previewPath("abcdefgh", 2), "…h");
  for (const width of [0, 1, 2, 3, 5, 17, 40, 120]) {
    assert.ok(
      [...previewPath(LONG_PATH, width)].length <= Math.max(width, 0),
      `width ${width} overflowed`,
    );
  }
  assert.equal(previewPath(LONG_PATH, 1), "…");
  assert.equal(previewPath(LONG_PATH, 0), "");
  assert.equal(previewPath(LONG_PATH, -4), "");
  assert.equal(previewPath("备忘录内容测试", 5), "备忘…测试");
  // The preview of the selected row uses the full path, head and tail intact.
  const { html } = render({ rows: [row("files.rs", LONG_PATH, false, "")], selected: 0 });
  assert.ok(html.includes(previewPath(LONG_PATH, PREVIEW_WIDTH)), html);
});

test("Windows and UNC paths keep their own separator", () => {
  assert.equal(previewPath(WIN_PATH, 30), "C:\\Users\\teste…erly-summary.md");
  assert.equal(parentPath(WIN_PATH), "C:\\Users\\tester\\Documents\\Reports");
  const unc = "\\\\server\\share\\team\\file.txt";
  assert.equal(previewPath(unc, 20), "\\\\server\\…m\\file.txt");
  assert.equal(previewPath(unc, 60), unc);
  assert.equal(formatDisplayPath("\\\\?\\D:\\Docs\\report.pdf"), "D:\\Docs\\report.pdf");
  assert.equal(
    formatDisplayPath("\\\\?\\UNC\\server\\share\\team\\file.txt"),
    "\\\\server\\share\\team\\file.txt",
  );
  assert.equal(
    formatDisplayPath("\\\\?\\unc\\server\\share\\team\\file.txt"),
    "\\\\server\\share\\team\\file.txt",
  );
  assert.equal(formatDisplayPath("/Users/jerry/report.pdf"), "/Users/jerry/report.pdf");
  assert.equal(previewPath("\\\\?\\D:\\Docs\\report.pdf", 60), "D:\\Docs\\report.pdf");
  assert.equal(
    rowSubtitle(
      { name: "report.pdf", path: "\\\\?\\D:\\Docs\\report.pdf", subtitle: "\\\\?\\D:\\Docs" },
      false,
    ),
    "D:\\Docs",
  );
  assert.equal(
    rowSubtitle(
      { name: "report.pdf", path: "\\\\?\\D:\\Docs\\report.pdf", subtitle: "" },
      true,
      40,
    ),
    "D:\\Docs",
  );
  const rows = [
    row("quarterly-summary.md", WIN_PATH, false, ""),
    row("file.txt", unc, false, ""),
  ];
  const { html } = render({ rows, query: "quarterly" });
  const subtitles = [...html.matchAll(/<span class="row-subtitle">([^<]*)<\/span>/g)].map(
    (match) => match[1],
  );
  assert.deepEqual(subtitles, ["C:\\Users\\tester\\Documents\\Reports"]);
  assert.ok(!subtitles[0].includes("/"), "no forward slash is mixed into a Windows path");
});

test("an illegal child never reaches the list and is reported as ignored", () => {
  const rows = [
    row("report", "/demo/report", false, "/demo"),
    row("../escape", "/demo/../escape", false, ""),
    row("a/b", "/demo/a/b", false, ""),
    row("   ", "/demo/   ", false, ""),
    row("nul", "/demo/nul\u0000.txt", false, ""),
    row("ok.txt", "/demo/ok.txt", false, ""),
  ];
  const kept = fileRows(rows, "");
  assert.deepEqual(kept.map((value) => value.path), ["/demo/report", "/demo/ok.txt"]);
  assert.equal(partitionRows(rows).refused, 4);
  const { html } = render({ rows, indexed: 6 });
  assert.ok(!html.includes("../escape"), html);
  assert.ok(!html.includes("a/b"));
  assert.ok(html.includes("已忽略 4 个非法条目"), html);
  assert.ok(html.includes("report") && html.includes("ok.txt"));
  assert.equal(html.match(/data-index=/g).length, 2);
});

test("a UNC path stays legal while traversal and a bare root do not", () => {
  assert.equal(isSafePath("\\\\server\\share\\team\\file.txt"), true);
  assert.equal(isSafePath("C:\\Users\\tester\\Documents"), true);
  assert.equal(isSafePath("/Users/tester/文稿/备忘录.md"), true);
  assert.equal(isSafePath("/demo/../escape"), false);
  assert.equal(isSafePath("/demo/..hidden"), true);
  assert.equal(isSafePath("/demo/a//b"), false);
  assert.equal(isSafePath("/"), false);
  assert.equal(isSafePath(".."), false);
});

test("a hostile row is not displayable and cannot be activated", () => {
  assert.equal(isDisplayable(row("../escape", "/demo/../escape")), false);
  assert.equal(isDisplayable(row("fine.txt", "/demo/fine.txt")), true);
  assert.equal(isDisplayable(row("top", "..", true)), false);
  assert.equal(isDisplayable(row("", "")), false);
  assert.equal(isDisplayable(null), false);
  const visible = fileRows([row("a.txt", "/demo/a.txt"), row("../x", "/demo/../x")], "");
  assert.equal(activation(visible, 1), null, "the refused row is not selectable");
  assert.deepEqual(activation(visible, 0), { row: visible[0], index: 0 });
  assert.equal(activation(visible, 99), null);
});

test("a late answer is dropped, the current and a newer one land", () => {
  assert.equal(acceptRows(7, 7), true);
  assert.equal(acceptRows(7, 8), true);
  assert.equal(acceptRows(7, 6), false);
  assert.equal(acceptRows(7, 0), false);
  assert.equal(acceptRows(0, 0), true);
  assert.equal(acceptRows(NaN, 3), false);
  assert.equal(acceptRows(3, NaN), false);
  // The request the list on screen was drawn for is published, so the
  // controller can compare an answer against it.
  const { html } = render({ requestId: 42 });
  assert.ok(html.includes('data-request-id="42"'), html);
});

test("kind labels cover the categories and stay conservative", () => {
  assert.equal(kindLabel(row("src", "/demo/src", true)), "目录");
  assert.equal(kindLabel(row("notes.app", "/demo/notes.app", true)), "目录");
  assert.equal(kindLabel(row("a.txt", "/demo/a.txt")), "文本");
  assert.equal(kindLabel(row("a.png", "/demo/a.png")), "图片");
  assert.equal(kindLabel(row("a.mp3", "/demo/a.mp3")), "音频");
  assert.equal(kindLabel(row("a.mp4", "/demo/a.mp4")), "视频");
  assert.equal(kindLabel(row("a.tar.gz", "/demo/a.tar.gz")), "压缩包");
  assert.equal(kindLabel(row("main.rs", "/demo/main.rs")), "代码");
  assert.equal(kindLabel(row("LICENSE", "/demo/LICENSE")), "文件");
  assert.equal(kindLabel(row("archive.xyz", "/demo/archive.xyz")), "文件");
  assert.equal(kindLabel(row("data", "/demo/data", false)), "文件");
  assert.equal(kindLabel(row("trailing.", "/demo/trailing.")), "文件");
  assert.equal(kindLabel(null), "文件");
});

test("the extension of a dotfile is not taken from its leading dot", () => {
  assert.equal(extensionOf(".zshrc"), "");
  assert.equal(extensionOf(".gitignore"), "");
  assert.equal(extensionOf(".env.local"), "local");
  assert.equal(extensionOf("Makefile"), "");
  assert.equal(extensionOf("Report.PDF"), "pdf");
  assert.equal(extensionOf("archive.TAR.GZ"), "gz");
  assert.equal(extensionOf(""), "");
  assert.equal(kindLabel(row(".zshrc", "/demo/.zshrc")), "文件");
  assert.equal(kindLabel(row(".env.local", "/demo/.env.local")), "文件");
  assert.equal(kindLabel(row("Report.PDF", "/demo/Report.PDF")), "文档");
});

test("the query filters on name and path, and the order of the backend is kept", () => {
  const rows = [
    row("main.rs", "/demo/src/main.rs"),
    row("lib.rs", "/demo/src/lib.rs"),
    row("README.md", "/demo/README.md"),
    row("memo.md", "/demo/文稿/memo.md"),
  ];
  assert.deepEqual(fileRows(rows, "").map((value) => value.name), [
    "main.rs",
    "lib.rs",
    "README.md",
    "memo.md",
  ]);
  assert.deepEqual(fileRows(rows, "rs").map((value) => value.name), ["main.rs", "lib.rs"]);
  assert.deepEqual(fileRows(rows, "MAIN").map((value) => value.name), ["main.rs"]);
  assert.deepEqual(fileRows(rows, "src").map((value) => value.name), ["main.rs", "lib.rs"]);
  assert.deepEqual(fileRows(rows, "文稿").map((value) => value.name), ["memo.md"]);
  assert.deepEqual(fileRows(rows, "zzz"), []);
  assert.deepEqual(fileRows(rows, "   "), fileRows(rows, ""), "a blank query keeps everything");
});

test("selection is clamped to the list", () => {
  assert.equal(clampSelection(0, 3), 0);
  assert.equal(clampSelection(2, 3), 2);
  assert.equal(clampSelection(9, 3), 2);
  assert.equal(clampSelection(-4, 3), 0);
  assert.equal(clampSelection(0, 0), 0);
  assert.equal(clampSelection(5, 0), 0);
  assert.equal(clampSelection(1.9, 3), 1);
  assert.equal(clampSelection(NaN, 3), 0);
  assert.equal(clampSelection(2, NaN), 0);
  // A selection past the end of a shrunk list lands on the last row.
  const { html } = render({
    rows: [row("a.txt", "/demo/a.txt"), row("b.txt", "/demo/b.txt")],
    selected: 7,
  });
  const selected = [...html.matchAll(/<li[^>]*class="([^"]*)" data-index="(\d)"/g)].map(
    (match) => `${match[2]}:${match[1]}`,
  );
  assert.deepEqual(selected, ["0:row", "1:row selected"]);
});

test("rows carry data-index and the selected one previews its path", () => {
  const rows = [
    row("main.rs", "/demo/src/main.rs"),
    row("lib.rs", LONG_PATH, false, ""),
  ];
  const { html } = render({ rows, selected: 1 });
  const indexes = [...html.matchAll(/data-index="(\d)"/g)].map((match) => match[1]);
  assert.deepEqual(indexes, ["0", "1"]);
  assert.ok(html.includes('class="row selected" data-index="1"'), html);
  assert.ok(html.includes(`title="${LONG_PATH}"`), "the preview preserves full path title");
  assert.ok(html.includes("lib.rs"), "the preview names the row");
  assert.ok(html.includes("RS"), "the preview shows the file type");
  assert.ok(!html.includes(previewPath("/demo/src/main.rs", PREVIEW_WIDTH)));
  const none = render({ rows: [], selected: 0 }).html;
  assert.ok(!none.includes('class="detail"'), none);
});

test("an error replaces the list and the loading state dims it", () => {
  const { html } = render({ error: "搜索失败", rows: [row("a.txt", "/demo/a.txt")] });
  assert.ok(html.includes("文件搜索失败"), html);
  assert.ok(html.includes("搜索失败"));
  assert.ok(!html.includes("a.txt"));
  const loading = render({ loading: true, rows: [row("a.txt", "/demo/a.txt")] }).html;
  assert.match(loading, /class="results stale(?:\s|")/, loading);
  assert.ok(loading.includes("a.txt"));
  const idle = render({ rows: [row("a.txt", "/demo/a.txt")] }).html;
  assert.match(idle, /class="results(?:\s|")/, idle);
});

test("a paged list keeps the backend order and only checks display safety", () => {
  const rows = [
    row("report.pdf", "/demo/report.pdf"),
    row("report.pdf", "/demo/report.pdf"),
    row("../escape", "/demo/../escape"),
    row("notes.md", "/demo/notes.md"),
  ];
  const { html } = render({ rows, query: "zzz-no-match", paged: true, total: 57 });
  assert.ok(html.includes("report.pdf"));
  assert.ok(html.includes("notes.md"));
  assert.ok(!html.includes("../escape"));
  assert.equal(html.match(/data-index=/g).length, 2);
  assert.match(html, /aria-setsize="57"/);
  assert.ok(!html.includes("没有匹配的文件"));
});

test("a paged list shows loading and retry states without dropping loaded rows", () => {
  const rows = [row("a.txt", "/demo/a.txt")];
  const loading = render({
    rows,
    paged: true,
    hasMore: true,
    loadingMore: true,
    total: 250,
  }).html;
  assert.ok(loading.includes("正在加载更多…"), loading);
  assert.ok(loading.includes("a.txt"));
  assert.equal(loading.match(/role="option"/g).length, 1);
  const failed = render({
    rows,
    paged: true,
    hasMore: true,
    loadMoreError: "文件索引不可用",
    total: 250,
  }).html;
  assert.ok(failed.includes("文件索引不可用"), failed);
  assert.ok(failed.includes("重试"));
  assert.match(failed, /<button[^>]*type="button"/);
  assert.ok(failed.includes("a.txt"));
});

test("a subtitle from the backend is used when the name is unique", () => {
  assert.equal(rowSubtitle(row("a.txt", "/demo/a.txt", false, "…/demo"), false), "…/demo");
  assert.equal(rowSubtitle(row("a.txt", "/demo/a.txt", false, ""), false), "/demo");
  assert.equal(rowSubtitle(row("a.txt", "a.txt", false, ""), false), "");
  const longParent = "/very/long/tree/that/does/not/fit/in/one/row/at/all";
  assert.equal(
    rowSubtitle(row("a.txt", `${longParent}/a.txt`, false, ""), true, 20),
    previewPath(longParent, 20),
  );
});

test("recent file filters use the same extension classes as the visible rows", () => {
  assert.equal(recentFileFilter("all"), undefined);
  assert.deepEqual(recentFileFilter("dir"), { kind: "directories" });

  const images = recentFileFilter("image");
  assert.equal(images.kind, "extensions");
  for (const name of ["photo.PNG", "capture.jpeg", "animated.gif", "canvas.webp", "scan.TIFF"]) {
    assert.equal(kindKeyOf(row(name, `/demo/${name}`)), "image");
    const extension = name.slice(name.lastIndexOf(".") + 1).toLowerCase();
    assert.ok(images.extensions.includes(extension), `${extension} must reach the backend`);
  }
  assert.ok(!images.extensions.includes("txt"));
  assert.ok(!images.extensions.includes("pdf"));
  assert.equal(kindKeyOf(row("folder.png", "/demo/folder.png", true)), "dir");
  assert.equal(kindKeyOf(row(".png", "/demo/.png")), "file");

  for (const kind of ["code", "text", "document", "image", "video", "audio", "archive"]) {
    assert.equal(recentFileFilter(kind).kind, "extensions");
    assert.ok(recentFileFilter(kind).extensions.length > 0);
  }
  const other = recentFileFilter("file");
  assert.equal(other.kind, "other");
  assert.ok(other.excluded.includes("png"));
  assert.ok(other.excluded.includes("rs"));
  assert.ok(!other.excluded.includes("ttf"));
  assert.equal(kindKeyOf(row("font.ttf", "/demo/font.ttf")), "file");
});

test("a repeated path is dropped once and the name may fall back to the path", () => {
  const rows = [
    row("a.txt", "/demo/a.txt"),
    row("a.txt", "/demo/a.txt"),
    row("a.txt", "/demo/sub/a.txt"),
  ];
  assert.deepEqual(fileRows(rows, "").map((value) => value.path), [
    "/demo/a.txt",
    "/demo/sub/a.txt",
  ]);
  assert.equal(partitionRows(rows).refused, 0);
  const nameless = { name: "", path: "/demo/fallback.txt", isDir: false, subtitle: "" };
  assert.equal(isDisplayable(nameless), true);
  assert.deepEqual(fileRows([nameless], "fallback").map((value) => value.path), [
    "/demo/fallback.txt",
  ]);
});

test("10k synthetic rows stay inside the 20 ms front-end budget", () => {
  const rows = [];
  for (let index = 0; index < 10_000; index += 1) {
    const folder = index % 50;
    const isDir = index % 20 === 0;
    const name = isDir ? `folder-${folder}` : `document-${index}.md`;
    rows.push(
      row(name, `/Users/tester/Project/folder-${folder}/${name}`, isDir, `…/folder-${folder}`),
    );
  }
  // Warm up the shapes the run touches.
  for (const query of ["document-1", "folder-2"]) fileRows(rows, query);

  const durations = [];
  for (let round = 0; round < 40; round += 1) {
    const query = `document-${((round * 137) % 900) + 1}`;
    const started = performance.now();
    const visible = fileRows(rows, query);
    const ambiguous = needsDisambiguation(visible);
    let kinds = 0;
    let subtitles = 0;
    for (const entry of visible) {
      if (kindLabel(entry).length > 0) kinds += 1;
      if (rowSubtitle(entry, ambiguous.has(entry.path)).length > 0) subtitles += 1;
    }
    assert.ok(visible.length > 0 && kinds === visible.length && subtitles >= 0);
    durations.push(performance.now() - started);
  }
  durations.sort((left, right) => left - right);
  const median = durations[Math.floor(durations.length / 2)];
  const p95 = durations[Math.floor(durations.length * 0.95)];
  process.stdout.write(
    `\nfile search front end, 10k rows: median ${median.toFixed(2)} ms, p95 ${p95.toFixed(2)} ms\n`,
  );
  assert.ok(p95 <= 20, `p95 too slow: ${p95.toFixed(2)} ms (budget 20 ms)`);
});

test("every file kind filter keeps a distinct icon", () => {
  const { FileKindIcon } = loadTsx("./components/icons/FileKindIcon.tsx");
  const kinds = ["all", "dir", "code", "text", "document", "image", "video", "audio", "archive", "file"];
  const glyphs = new Set();
  for (const kind of kinds) {
    const svg = renderToStaticMarkup(createElement(FileKindIcon, { kind }));
    assert.ok(svg.includes("<svg"), kind);
    assert.ok(!glyphs.has(svg), kind);
    glyphs.add(svg);
  }
  const app = readFileSync(new URL("../App.tsx", import.meta.url), "utf8");
  const block = app.slice(
    app.indexOf("const fileFilterOptions"),
    app.indexOf("const {", app.indexOf("const fileFilterOptions")),
  );
  for (const kind of kinds) assert.ok(block.includes(`["${kind}"`), kind);
  assert.ok(block.includes("iconNode: <FileKindIcon kind={value} />"));
});

test("row icons reuse the same kind glyph as the filter menu", () => {
  const { FileKindIcon } = fileKindIconMod;
  const cases = [
    ["notes.md", "text"],
    ["main.rs", "code"],
    ["shot.png", "image"],
    ["clip.mp4", "video"],
    ["report.pdf", "document"],
    ["src", "dir"],
    ["brand.ttf", "font"],
    ["installer.exe", "executable"],
    ["disc.dmg", "diskImage"],
    ["LICENSE", "file"],
  ];
  for (const [name, kind] of cases) {
    assert.equal(kindIdOf(row(name, `/demo/${name}`, name === "src")), kind);
  }
  const rows = cases.map(([name]) => row(name, `/demo/${name}`, name === "src"));
  const { html } = render({ rows, selected: 0 });
  for (const [, kind] of cases) {
    const svg = renderToStaticMarkup(createElement(FileKindIcon, { kind }));
    assert.ok(html.includes(svg), `the ${kind} row must draw the shared glyph`);
  }
  assert.equal(filterKindOf("font"), "file");
  assert.equal(filterKindOf("diskImage"), "file");
  assert.equal(filterKindOf("executable"), "file");
  assert.equal(filterKindOf("text"), "text");
});

test("preview kind follows the row type and the supported extensions", () => {
  assert.equal(previewKindOf(null), "none");
  assert.equal(previewKindOf(row("src", "/demo/src", true)), "directory");
  for (const name of ["notes.md", "main.rs", "data.json", "README.txt"]) {
    assert.equal(previewKindOf(row(name, `/demo/${name}`)), "text", name);
  }
  for (const name of ["shot.png", "photo.JPG", "icon.svg", "clip.webp"]) {
    assert.equal(previewKindOf(row(name, `/demo/${name}`)), "image", name);
  }
  assert.equal(previewKindOf(row("photo.tiff", "/demo/photo.tiff")), "unsupported");
  for (const name of ["clip.mp4", "movie.MOV", "stream.webm"]) {
    assert.equal(previewKindOf(row(name, `/demo/${name}`)), "video", name);
  }
  assert.equal(previewKindOf(row("song.mp3", "/demo/song.mp3")), "audio");
  assert.equal(previewKindOf(row("report.pdf", "/demo/report.pdf")), "pdf");
  for (const name of ["report.docx", "sheet.xlsx", "deck.pptx", "book.epub"]) {
    assert.equal(previewKindOf(row(name, `/demo/${name}`)), "document", name);
  }
  assert.equal(previewKindOf(row("legacy.doc", "/demo/legacy.doc")), "unsupported");
  assert.equal(previewKindOf(row("bundle.zip", "/demo/bundle.zip")), "unsupported");
});

test("text and document previews show their content and truncation notice", () => {
  const textHtml = renderToStaticMarkup(
    createElement(FilePreviewBody, {
      row: row("main.rs", "/demo/main.rs"),
      previewKind: "text",
      data: { kind: "text", content: "fn main() {}\nlet a = 1;", truncated: false },
    }),
  );
  assert.ok(textHtml.includes("fn main() {}"));
  assert.ok(textHtml.includes("font-mono"));
  assert.ok(!textHtml.includes("暂不支持预览此文件"));

  const emptyHtml = renderToStaticMarkup(
    createElement(FilePreviewBody, {
      row: row("empty.txt", "/demo/empty.txt"),
      previewKind: "text",
      data: { kind: "text", content: "   \n", truncated: false },
    }),
  );
  assert.ok(emptyHtml.includes("文件内容为空"));

  const truncatedText = renderToStaticMarkup(
    createElement(FilePreviewBody, {
      row: row("big.log", "/demo/big.log"),
      previewKind: "text",
      data: { kind: "text", content: "x", truncated: true },
    }),
  );
  assert.ok(truncatedText.includes("仅显示前 128 KB 内容"));

  const docHtml = renderToStaticMarkup(
    createElement(FilePreviewBody, {
      row: row("report.docx", "/demo/report.docx"),
      previewKind: "document",
      data: { kind: "document", content: "Quarterly report", truncated: true },
    }),
  );
  assert.ok(docHtml.includes("Quarterly report"));
  assert.ok(docHtml.includes("仅显示文档的前部分文字"));
  assert.ok(!docHtml.includes("font-mono"));
});

test("image, video and PDF previews render their native elements", () => {
  const imageHtml = renderToStaticMarkup(
    createElement(FilePreviewBody, {
      row: row("shot.png", "/demo/shot.png"),
      previewKind: "image",
      data: { kind: "image", url: "data:image/png;base64,AAAA" },
    }),
  );
  assert.ok(imageHtml.includes("<img"));
  assert.ok(imageHtml.includes('src="data:image/png;base64,AAAA"'));

  const videoUrl = "flickdash-media://localhost/%2Fdemo%2Fclip.mp4";
  const posterUrl = "data:image/jpeg;base64,POSTER";
  const videoHtml = renderToStaticMarkup(
    createElement(FilePreviewBody, {
      row: row("clip.mp4", "/demo/clip.mp4"),
      previewKind: "video",
      data: null,
      mediaUrl: videoUrl,
      videoPosterUrl: posterUrl,
    }),
  );
  assert.ok(videoHtml.includes("<video"));
  assert.ok(videoHtml.includes("controls"));
  assert.ok(videoHtml.includes('preload="auto"'));
  assert.ok(videoHtml.includes(`src="${videoUrl}"`));
  assert.ok(videoHtml.includes(`poster="${posterUrl}"`));

  const noPosterVideoHtml = renderToStaticMarkup(
    createElement(FilePreviewBody, {
      row: row("clip.mp4", "/demo/clip.mp4"),
      previewKind: "video",
      data: null,
      mediaUrl: videoUrl,
      videoPosterUrl: null,
    }),
  );
  assert.ok(!noPosterVideoHtml.includes("poster="));

  const audioHtml = renderToStaticMarkup(
    createElement(FilePreviewBody, {
      row: row("song.mp3", "/demo/song.mp3"),
      previewKind: "audio",
      data: null,
      mediaUrl: videoUrl,
    }),
  );
  assert.ok(audioHtml.includes("<audio"));

  const pdfUrl = "flickdash-media://localhost/%2Fdemo%2Freport.pdf";
  const pdfHtml = renderToStaticMarkup(
    createElement(FilePreviewBody, {
      row: row("report.pdf", "/demo/report.pdf"),
      previewKind: "pdf",
      data: null,
      mediaUrl: pdfUrl,
    }),
  );
  assert.ok(pdfHtml.includes("<iframe"));
  assert.ok(pdfHtml.includes(`src="${pdfUrl}"`));
});

test("unsupported or failed previews explain the fallback instead of staying blank", () => {
  const unsupported = renderToStaticMarkup(
    createElement(FilePreviewBody, {
      row: row("bundle.zip", "/demo/bundle.zip"),
      previewKind: "unsupported",
      data: null,
    }),
  );
  assert.ok(unsupported.includes("暂不支持预览此文件"));

  const failed = renderToStaticMarkup(
    createElement(FilePreviewBody, {
      row: row("clip.mp4", "/demo/clip.mp4"),
      previewKind: "video",
      data: null,
      mediaUrl: "flickdash-media://localhost/x",
      mediaFailed: true,
    }),
  );
  assert.ok(failed.includes("暂不支持预览此文件"));
  assert.ok(!failed.includes("<video"));
});

test("video previews prime the cover frame in WebKit without seeking a played video", () => {
  assert.equal(videoPreviewMock.VIDEO_PRELOAD, "auto");
  const metadataOnly = { currentTime: 0, readyState: 1 };
  videoPreviewMock.primeVideoCover({ currentTarget: metadataOnly });
  assert.equal(metadataOnly.currentTime, 0.01);

  const decoded = { currentTime: 0, readyState: 2 };
  videoPreviewMock.primeVideoCover({ currentTarget: decoded });
  assert.equal(decoded.currentTime, 0);

  const alreadyPlayed = { currentTime: 3.5, readyState: 1 };
  videoPreviewMock.primeVideoCover({ currentTarget: alreadyPlayed });
  assert.equal(alreadyPlayed.currentTime, 3.5);

  const previewWindowSource = readFileSync(
    new URL("../PreviewWindowApp.tsx", import.meta.url),
    "utf8",
  );
  assert.ok(previewWindowSource.includes("preload={VIDEO_PRELOAD}"));
  assert.ok(previewWindowSource.includes("onLoadedMetadata={primeVideoCover}"));
  assert.ok(previewWindowSource.includes("fileVideoPoster"));
  assert.ok(previewWindowSource.includes("poster={posterUrl ?? undefined}"));
  const videoTag = previewWindowSource.match(/<video[\s\S]*?\/>/)?.[0] ?? "";
  assert.ok(videoTag.includes('className="h-full w-full object-contain"'));
  assert.ok(!videoTag.includes("max-h-full max-w-full"));
});

test("every preview state keeps the same fixed stage height so the sidebar never jumps", () => {
  const videoUrl = "flickdash-media://localhost/%2Fdemo%2Fclip.mp4";
  const cases = [
    { row: row("src", "/demo/src", true), previewKind: "directory", data: null },
    { row: row("bundle.zip", "/demo/bundle.zip"), previewKind: "unsupported", data: null },
    { row: row("shot.png", "/demo/shot.png"), previewKind: "image", data: null },
    {
      row: row("shot.png", "/demo/shot.png"),
      previewKind: "image",
      data: { kind: "image", url: "data:image/png;base64,AAAA" },
    },
    {
      row: row("shot.png", "/demo/shot.png"),
      previewKind: "image",
      data: { kind: "unavailable" },
    },
    { row: row("main.rs", "/demo/main.rs"), previewKind: "text", data: null },
    {
      row: row("main.rs", "/demo/main.rs"),
      previewKind: "text",
      data: { kind: "text", content: "fn main() {}", truncated: true },
    },
    {
      row: row("report.docx", "/demo/report.docx"),
      previewKind: "document",
      data: { kind: "document", content: "Quarterly report", truncated: false },
    },
    { row: row("clip.mp4", "/demo/clip.mp4"), previewKind: "video", data: null, mediaUrl: videoUrl },
    { row: row("song.mp3", "/demo/song.mp3"), previewKind: "audio", data: null, mediaUrl: videoUrl },
    { row: row("report.pdf", "/demo/report.pdf"), previewKind: "pdf", data: null, mediaUrl: videoUrl },
  ];
  for (const props of cases) {
    const html = renderToStaticMarkup(createElement(FilePreviewBody, props));
    assert.ok(html.includes("h-[148px]"), `${props.previewKind} keeps the fixed stage`);
    assert.ok(!html.includes("h-[108px]"), `${props.previewKind} has no shorter placeholder`);
    assert.ok(!html.includes("max-h-[148px]"), `${props.previewKind} stage cannot grow`);
  }

  const videoHtml = renderToStaticMarkup(
    createElement(FilePreviewBody, cases.find((props) => props.previewKind === "video")),
  );
  const videoTag = videoHtml.match(/<video[^>]*>/)?.[0] ?? "";
  assert.ok(videoTag.includes("h-full w-full object-contain"));
  assert.ok(!videoTag.includes("max-h-"));

  const imageHtml = renderToStaticMarkup(
    createElement(FilePreviewBody, cases[3]),
  );
  const imageTag = imageHtml.match(/<img[^>]*>/)?.[0] ?? "";
  assert.ok(imageTag.includes("h-full w-full object-contain"));
});

test("only on-screen videos become cover warm-up candidates", () => {
  const layoutRows = [
    { kind: "header" },
    { kind: "file", row: row("first.mp4", "/demo/first.mp4") },
    { kind: "file", row: row("notes.txt", "/demo/notes.txt") },
    { kind: "file", row: row("second.mkv", "/demo/second.mkv") },
    { kind: "file", row: row("third.mov", "/demo/third.mov") },
    { kind: "file", row: row("fourth.webm", "/demo/fourth.webm") },
  ];
  const items = [
    { index: 0, start: 0, end: 22 },
    { index: 1, start: 22, end: 70 },
    { index: 2, start: 70, end: 108 },
    { index: 3, start: 108, end: 156 },
    { index: 4, start: 156, end: 204 },
    { index: 5, start: 204, end: 252 },
  ];
  // Viewport shows rows 1..4: header, text and the row past the bottom are skipped.
  assert.deepEqual(onScreenVideoPaths(layoutRows, items, 0, 204, 4), [
    "/demo/first.mp4",
    "/demo/second.mkv",
    "/demo/third.mov",
  ]);
  // The limit caps how many covers one settle may generate.
  assert.deepEqual(onScreenVideoPaths(layoutRows, items, 0, 204, 1), ["/demo/first.mp4"]);
  // Scrolled down: only the rows now on screen qualify.
  assert.deepEqual(onScreenVideoPaths(layoutRows, items, 108, 96, 4), [
    "/demo/second.mkv",
    "/demo/third.mov",
  ]);
  // Overscan rows above the viewport are never warmed.
  assert.deepEqual(onScreenVideoPaths(layoutRows, items, 156, 48, 4), ["/demo/third.mov"]);
  // No measured viewport yet, or a zero limit, warms nothing.
  assert.deepEqual(onScreenVideoPaths(layoutRows, items, 0, 0, 4), []);
  assert.deepEqual(onScreenVideoPaths(layoutRows, items, 0, 204, 0), []);
});

test("the file list pre-warms covers for the videos on screen", () => {
  assert.equal(videoPreviewMock.VIDEO_POSTER_WARM_DELAY_MS, 250);
  assert.equal(videoPreviewMock.VIDEO_POSTER_WARM_LIMIT, 4);
  assert.ok(source.includes("onScreenVideoPaths("));
  assert.ok(source.includes("VIDEO_POSTER_WARM_DELAY_MS"));
  assert.ok(source.includes("VIDEO_POSTER_WARM_LIMIT"));
  // Warm-up yields to the cover the user is actually waiting for.
  assert.ok(source.includes("posterPendingRef"));
  assert.ok(source.includes("warmRequestedRef"));
});
