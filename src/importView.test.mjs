import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
import test from "node:test";
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import ts from "typescript";

const source = readFileSync(
  new URL("./components/ImportView.tsx", import.meta.url),
  "utf8",
);
const { outputText } = ts.transpileModule(source, {
  fileName: "ImportView.tsx",
  compilerOptions: {
    jsx: ts.JsxEmit.ReactJSX,
    module: ts.ModuleKind.CommonJS,
    target: ts.ScriptTarget.ES2022,
  },
});
const components = {};
const i18nMock = await import("./i18n.ts");
i18nMock.setLocale("zh-CN");
const baseRequire = createRequire(import.meta.url);
new Function("require", "exports", outputText)(
  (id) => (id === "../i18n" ? i18nMock : baseRequire(id)),
  components,
);

const {
  CATEGORIES,
  POLICIES,
  PRIVACY_NOTE,
  ImportView,
  canCommit,
  categoriesOf,
  clampSelection,
  conflictPolicyOf,
  reportRows,
  reportTotals,
  sourceLabel,
  summarizePreview,
  visibleItems,
} = components;

/* ------------------------------------------------------------- fixtures */

// Synthetic export data only: nothing here came from a real Raycast install,
// a real clipboard or a real user file.

function summary(category, overrides = {}) {
  return {
    category,
    total: 0,
    importable: 0,
    duplicates: 0,
    conflicts: 0,
    partial: 0,
    unsupported: 0,
    pending: 0,
    ...overrides,
  };
}

function item(category, key, status, overrides = {}) {
  return { category, key, status, reason: null, notes: [], ...overrides };
}

function preview(overrides = {}) {
  return {
    id: "import:fixture",
    sourceFile: "raycast-snippets.json",
    format: "raycastSnippets",
    encrypted: false,
    categories: [summary("snippets", { total: 3, importable: 2, unsupported: 1 })],
    items: [
      item("snippets", ";sig", "new"),
      item("snippets", ";date", "partial", { notes: ["占位符 {uuid} 原样保留"] }),
      item("snippets", "无触发词", "unsupported", { reason: "片段需要一个触发关键词" }),
    ],
    truncated: false,
    pendingAliases: [],
    parsedAt: 1_766_000_000,
    ...overrides,
  };
}

function report(overrides = {}) {
  return {
    id: "import:report",
    previewId: "import:fixture",
    sourceFile: "raycast-snippets.json",
    policy: "skip",
    selectedCategories: ["snippets"],
    created: 2,
    updated: 0,
    skipped: 1,
    failed: 0,
    committed: true,
    rolledBack: false,
    rollbackError: null,
    entries: [
      { category: "snippets", key: ";sig", outcome: "created", reason: null },
      { category: "snippets", key: ";date", outcome: "created", reason: null },
      {
        category: "snippets",
        key: "无触发词",
        outcome: "skipped",
        reason: "片段需要一个触发关键词",
      },
    ],
    finishedAt: 1_766_000_010,
    ...overrides,
  };
}

function render(overrides = {}) {
  const calls = {
    pick: 0,
    previewCalls: 0,
    passphrases: [],
    toggled: [],
    policies: [],
    commits: 0,
    cancels: 0,
    rows: [],
    back: 0,
  };
  const props = {
    sourceName: "/Users/tester/Downloads/raycast-snippets.json",
    preview: null,
    report: null,
    error: null,
    busy: false,
    encrypted: false,
    selected: ["snippets"],
    policy: "skip",
    passphraseState: "empty",
    selectedRow: 0,
    onPickFile: () => {
      calls.pick += 1;
    },
    onPreview: () => {
      calls.previewCalls += 1;
    },
    onPassphraseChange: (value) => calls.passphrases.push(value),
    onToggleCategory: (category) => calls.toggled.push(category),
    onPolicyChange: (policy) => calls.policies.push(policy),
    onCommit: () => {
      calls.commits += 1;
    },
    onCancel: () => {
      calls.cancels += 1;
    },
    onSelectRow: (index) => calls.rows.push(index),
    onBack: () => {
      calls.back += 1;
    },
    ...overrides,
  };
  return { html: renderToStaticMarkup(createElement(ImportView, props)), calls };
}

const text = (html) => html.replace(/<[^>]+>/g, "");

/* ------------------------------------------------------------- pure logic */

test("summarizePreview totals every category and stays complete", () => {
  const totals = summarizePreview(
    preview({
      categories: [
        summary("snippets", { total: 4, importable: 2, duplicates: 1, unsupported: 1 }),
        summary("quicklinks", { total: 3, importable: 1, conflicts: 1, partial: 1 }),
        summary("aliases", { total: 2, importable: 0, pending: 2 }),
      ],
    }),
  );
  assert.equal(totals.total, 9);
  assert.equal(totals.importable, 3);
  assert.equal(totals.conflicts, 1);
  assert.equal(totals.unsupported, 1);
  assert.equal(totals.pending, 2);
  assert.equal(totals.duplicates, 1);
  assert.deepEqual(
    totals.categories.map((row) => row.category),
    ["snippets", "quicklinks", "aliases"],
  );
});

test("summarizePreview ignores a broken payload instead of rendering NaN", () => {
  for (const value of [null, undefined, {}, { categories: null }, { categories: [null, 7] }]) {
    const totals = summarizePreview(value);
    assert.equal(totals.total, 0);
    assert.equal(totals.importable, 0);
    assert.deepEqual(totals.categories, []);
  }
  // A row with garbage numbers falls back to zero, and a missing `importable`
  // is recomputed from the statuses so count and list cannot disagree.
  const totals = summarizePreview({
    categories: [
      { category: "snippets", total: "4", importable: undefined, duplicates: 1, unsupported: 1 },
      { category: "nope", total: 9 },
      { category: "aliases", total: -3, conflicts: NaN, pending: Infinity },
    ],
  });
  assert.equal(totals.total, 4, "the unknown category is dropped");
  assert.equal(totals.categories.length, 2);
  assert.equal(totals.categories[0].importable, 2);
  assert.equal(totals.categories[1].conflicts, 0);
  assert.equal(totals.categories[1].pending, 0);
});

test("conflictPolicyOf falls back to skip for anything unknown", () => {
  assert.equal(conflictPolicyOf("rename"), "rename");
  assert.equal(conflictPolicyOf("overwrite"), "overwrite");
  for (const value of ["skip", "merge", "", null, undefined, 0, {}, "SKIP"]) {
    assert.equal(conflictPolicyOf(value), "skip");
  }
});

test("clampSelection keeps the index inside the list on screen", () => {
  assert.equal(clampSelection(0, 0), 0);
  assert.equal(clampSelection(5, 0), 0);
  assert.equal(clampSelection(-2, 3), 0);
  assert.equal(clampSelection(9, 3), 2);
  assert.equal(clampSelection(1.7, 3), 1);
  assert.equal(clampSelection(NaN, 3), 0);
  assert.equal(clampSelection(Infinity, 3), 2);
  assert.equal(clampSelection(2, -4), 0);
});

test("categoriesOf keeps the ticked categories without duplicates", () => {
  assert.deepEqual(categoriesOf(["snippets", "aliases"]), ["snippets", "aliases"]);
  assert.deepEqual(categoriesOf(["snippets", "snippets"]), ["snippets"]);
  assert.deepEqual(categoriesOf(["notes", null, 3, "quicklinks"]), ["quicklinks"]);
  assert.deepEqual(categoriesOf(null), []);
});

test("visibleItems filters to the ticked categories and drops broken rows", () => {
  const mixed = preview({
    categories: [
      summary("snippets", { total: 2, importable: 2 }),
      summary("quicklinks", { total: 1, importable: 1 }),
    ],
    items: [
      item("snippets", ";a", "new"),
      item("quicklinks", "文档", "new"),
      item("snippets", ";bad", "nonsense"),
      null,
      { category: "notes", key: "x", status: "new" },
    ],
  });
  assert.deepEqual(
    visibleItems(mixed, ["snippets"]).map((row) => row.key),
    [";a"],
  );
  assert.deepEqual(
    visibleItems(mixed, ["snippets", "quicklinks"]).map((row) => row.key),
    [";a", "文档"],
  );
  assert.deepEqual(visibleItems(null, ["snippets"]), []);
  assert.deepEqual(visibleItems({ items: null }, ["snippets"]), []);
});

test("canCommit needs a preview, a ticked category and something to write", () => {
  const writable = preview();
  assert.ok(canCommit({ preview: writable, selected: ["snippets"] }));
  assert.ok(!canCommit({ preview: null, selected: ["snippets"] }));
  assert.ok(!canCommit({ preview: writable, selected: [] }));
  assert.ok(!canCommit({ preview: writable, selected: ["aliases"] }));
  assert.ok(!canCommit({ preview: writable, selected: ["snippets"], busy: true }));
  assert.ok(!canCommit({ preview: writable, selected: ["snippets"], encrypted: true }));
  // A preview that refused every record cannot be committed.
  const refused = preview({
    categories: [summary("snippets", { total: 2, unsupported: 2 })],
    items: [item("snippets", "a", "unsupported"), item("snippets", "b", "unsupported")],
  });
  assert.ok(!canCommit({ preview: refused, selected: ["snippets"] }));
  // An encrypted preview never commits, whatever it claims to contain.
  assert.ok(!canCommit({ preview: preview({ encrypted: true }), selected: ["snippets"] }));
  assert.ok(!canCommit({ preview: writable, selected: "not-a-list" }));
});

test("reportRows puts failures first and labels every row", () => {
  const rows = reportRows(
    report({
      created: 1,
      skipped: 1,
      failed: 1,
      committed: false,
      rolledBack: true,
      entries: [
        { category: "snippets", key: ";a", outcome: "created", reason: null },
        { category: "quicklinks", key: "文档", outcome: "failed", reason: "地址不可导入" },
        { category: "aliases", key: "gh", outcome: "skipped", reason: "该类别未勾选" },
        null,
        { category: "notes", key: "x", outcome: "created" },
        { category: "snippets", key: ";b", outcome: "weird" },
      ],
    }),
  );
  assert.deepEqual(
    rows.map((row) => row.key),
    ["文档", ";a", "gh"],
  );
  assert.equal(rows[0].failed, true);
  assert.equal(rows[0].outcomeLabel, "失败");
  assert.equal(rows[0].categoryLabel, "快捷链接");
  assert.equal(rows[1].failed, false);
  assert.equal(rows[1].outcomeLabel, "已新增");
  assert.equal(rows[2].categoryLabel, "应用别名");
  assert.deepEqual(reportRows(null), []);
  assert.deepEqual(reportRows({ entries: null }), []);
});

test("reportTotals survives a partial payload", () => {
  assert.deepEqual(reportTotals(report()), {
    created: 2,
    updated: 0,
    skipped: 1,
    failed: 0,
  });
  assert.deepEqual(reportTotals(null), { created: 0, updated: 0, skipped: 0, failed: 0 });
  assert.deepEqual(reportTotals({ created: -2, updated: NaN }), {
    created: 0,
    updated: 0,
    skipped: 0,
    failed: 0,
  });
});

test("sourceLabel shows the file name only", () => {
  assert.equal(sourceLabel("/Users/tester/Downloads/export.json"), "export.json");
  assert.equal(sourceLabel("C:\\Users\\tester\\export.json"), "export.json");
  assert.equal(sourceLabel("export.json"), "export.json");
  assert.equal(sourceLabel(""), "（未选择文件）");
  assert.equal(sourceLabel(null), "（未选择文件）");
  assert.equal(sourceLabel("/only/dirs/"), "（未选择文件）");
});

test("the offered categories and policies are the documented ones", () => {
  assert.deepEqual(
    CATEGORIES.map((entry) => entry.id),
    ["snippets", "quicklinks", "aliases"],
  );
  assert.deepEqual(
    POLICIES.map((entry) => entry.id),
    ["skip", "rename", "overwrite"],
  );
  assert.ok(CATEGORIES.every((entry) => entry.label.length > 0 && entry.hint.length > 0));
});

/* --------------------------------------------------------------- rendering */

test("without a preview the view asks for a file and offers no commit", () => {
  const { html } = render();
  assert.ok(html.includes("还没有解析结果"), html);
  assert.ok(html.includes("选择文件"));
  assert.ok(!html.includes("导入 "), "no commit button before a preview");
  assert.ok(!html.includes("NaN") && !html.includes("undefined"), html);
});

test("no directory of the user is rendered", () => {
  const { html } = render({ sourceName: "/Users/tester/Downloads/raycast-snippets.json" });
  assert.ok(html.includes("raycast-snippets.json"));
  assert.ok(!html.includes("/Users/tester"), html);
  assert.ok(!html.includes("Downloads"), html);
});

test("the passphrase is never rendered back into the DOM", () => {
  const secret = "/passphrase";
  // A controller that leaked the password into any prop would show up here:
  // the view is rendered with every prop that could carry it, and the rendered
  // DOM must not contain it.
  const { html } = render({
    preview: preview(),
    passphraseState: "entered",
    error: "导入失败：密码错误或已失效",
    sourceName: secret,
  });
  assert.ok(!html.includes(secret), "no prop may echo the password");

  const { html: plain } = render({ preview: preview(), passphraseState: "empty" });
  // The field is uncontrolled: no value, no defaultValue, no mirror.
  const field = plain.match(/<input[^>]*type="password"[^>]*>/);
  assert.ok(field, plain);
  assert.ok(!/value=/.test(field[0]), field[0]);
  assert.ok(!/defaultValue/.test(field[0]), field[0]);
  assert.ok(/autocomplete="off"/i.test(field[0]), field[0]);
  assert.ok(field[0].includes('aria-label="归档密码"'), field[0]);
  assert.ok(plain.includes("不会写入日志、数据库或返回值"), plain);
});

test("the view never receives or echoes a passphrase prop", () => {
  // The contract is that a password reaches the backend through the launcher's
  // `onPassphraseChange`, so the rendered markup of any state must not contain
  // one. Every prop that could carry a secret is filled with it here.
  const secret = "/passphrase";
  for (const overrides of [
    { preview: null, report: null },
    { preview: preview({ sourceFile: secret, id: secret }), report: null },
    { preview: preview(), report: report({ sourceFile: secret, id: secret, previewId: secret }) },
    // An `error` is rendered verbatim on purpose: core guarantees that a
    // failure message never contains the password, so the view has no reason to
    // censor it. What is checked here is that no *other* prop can leak one.
    { preview: preview(), busy: true },
    { preview: preview(), passphraseState: "entered" },
    { preview: preview(), passphraseState: "refused" },
  ]) {
    const { html } = render(overrides);
    assert.ok(!html.includes(secret), JSON.stringify(overrides));
    assert.ok(!html.includes("console"), "nothing is logged from the view");
  }
  const { calls } = render();
  assert.deepEqual(calls.passphrases, [], "the view holds no password of its own");
});

test("a .rayconfig archive is refused with the reason and no commit", () => {
  const { html } = render({
    encrypted: true,
    preview: preview({ encrypted: true, format: "encryptedArchive" }),
  });
  assert.ok(html.includes("加密的 .rayconfig 归档"), html);
  assert.ok(html.includes("解密结构尚未验证"));
  assert.ok(html.includes("原文件未被改动"));
  assert.ok(html.includes('role="alert"'));
  assert.ok(!html.includes("导入 2 条"), "an archive can never be committed");
});

test("the preview shows counts, categories, policy and the privacy note", () => {
  const { html } = render({
    preview: preview({
      categories: [
        summary("snippets", { total: 4, importable: 2, duplicates: 1, unsupported: 1 }),
        summary("quicklinks", { total: 3, importable: 1, conflicts: 1, partial: 1 }),
      ],
      items: [
        item("snippets", ";sig", "new"),
        item("snippets", ";date", "partial", { notes: ["占位符 {uuid} 原样保留"] }),
        item("quicklinks", "文档", "conflict", { reason: "同名快捷链接已存在" }),
      ],
    }),
    selected: ["snippets", "quicklinks"],
    policy: "rename",
  });
  const plain = text(html);
  assert.ok(plain.includes("共 7 条"), plain);
  assert.ok(plain.includes("可导入 3"));
  assert.ok(plain.includes("已存在 1"));
  assert.ok(plain.includes("冲突 1"));
  assert.ok(plain.includes("不支持 1"));
  assert.ok(plain.includes("Raycast Snippets（公开 JSON）"));
  assert.ok(html.includes("文本片段") && html.includes("快捷链接"));
  assert.ok(html.includes('aria-checked="true"'), html);
  assert.ok(html.includes('aria-checked="false"'), html);
  assert.ok(html.includes("用一个未占用的名称导入"), "the active policy explains itself");
  assert.ok(plain.includes("占位符 {uuid} 原样保留"), plain);
  assert.ok(plain.includes("部分支持"));
  assert.ok(plain.includes("同名快捷链接已存在"));
  assert.ok(html.includes(PRIVACY_NOTE));
  assert.ok(plain.includes("导入 3 条"), plain);
  // Rows are only drawn for ticked categories.
  assert.equal(html.split("data-index=").length - 1, 3);
  assert.ok(!html.includes("NaN") && !html.includes("undefined"), html);
});

test("an unticked category hides its rows but keeps its count", () => {
  const mixed = preview({
    categories: [
      summary("snippets", { total: 2, importable: 2 }),
      summary("quicklinks", { total: 1, importable: 1 }),
    ],
    items: [item("snippets", ";a", "new"), item("quicklinks", "文档", "new")],
  });
  const { html } = render({ preview: mixed, selected: ["snippets"] });
  assert.equal(html.split("data-index=").length - 1, 1);
  assert.ok(text(html).includes("1 条 · 可导入 1"), "the count stays visible");
});

test("pending aliases are listed with their reason and never auto-imported", () => {
  const { html } = render({
    preview: preview({
      categories: [summary("aliases", { total: 2, importable: 0, pending: 2 })],
      items: [
        item("aliases", "gh", "pending", { reason: "找不到名为「GitHub」的命令，需人工确认" }),
        item("aliases", "sf", "pending", { reason: "「Safari」匹配到 2 个命令，需人工确认" }),
      ],
      pendingAliases: [
        { alias: "gh", command: "GitHub", reason: "找不到命令", candidates: [] },
        {
          alias: "sf",
          command: "Safari",
          reason: "匹配到 2 个命令",
          candidates: [
            { id: "app:com.apple.Safari", title: "Safari" },
            { id: "app:com.apple.SafariTech", title: "Safari 技术预览版" },
          ],
        },
      ],
    }),
    selected: ["aliases"],
  });
  const plain = text(html);
  assert.ok(plain.includes("待确认别名"), plain);
  assert.ok(plain.includes("找不到命令"));
  assert.ok(plain.includes("Safari / Safari 技术预览版"));
  assert.ok(plain.includes("无候选"));
  assert.ok(plain.includes("这些别名不会自动导入"));
  assert.ok(!canCommit({ preview: preview(), selected: ["aliases"] }));
});

test("a truncated preview says so and keeps the full counts", () => {
  const { html } = render({
    preview: preview({
      categories: [summary("snippets", { total: 225, importable: 225 })],
      items: Array.from({ length: 200 }, (_, index) => item("snippets", `;k${index}`, "new")),
      truncated: true,
    }),
  });
  const plain = text(html);
  assert.ok(plain.includes("共 225 条"), plain);
  assert.ok(plain.includes("列表只显示前 200 条"), plain);
  assert.equal(html.split("data-index=").length - 1, 200);
});

test("the report shows what was written, skipped and rolled back", () => {
  const { html } = render({ preview: preview(), report: report() });
  const plain = text(html);
  assert.ok(plain.includes("导入报告"), plain);
  assert.ok(plain.includes("新增 2 · 覆盖 0 · 跳过 1 · 失败 0"));
  assert.ok(plain.includes("已新增"));
  assert.ok(plain.includes("片段需要一个触发关键词"));
  assert.ok(!plain.includes("未回滚"));
  assert.ok(html.includes("返回"));
});

test("a rolled-back import says the data is unchanged", () => {
  const { html } = render({
    preview: preview(),
    report: report({
      created: 0,
      skipped: 1,
      failed: 2,
      committed: false,
      rolledBack: true,
      entries: [
        { category: "snippets", key: ";a", outcome: "failed", reason: "导入失败，已回滚" },
        { category: "snippets", key: ";b", outcome: "failed", reason: "写入失败" },
      ],
    }),
  });
  const plain = text(html);
  assert.ok(plain.includes("导入失败，已回滚：本机数据与导入前一致"), plain);
  assert.ok(plain.includes("失败 2"));
  assert.ok(html.includes('role="alert"'));
});

test("a rollback that did not finish is reported instead of hidden", () => {
  const { html } = render({
    preview: preview(),
    report: report({
      committed: false,
      rolledBack: false,
      rollbackError: "数据库被占用",
      failed: 1,
    }),
  });
  const plain = text(html);
  assert.ok(plain.includes("回滚未完成"), plain);
  assert.ok(plain.includes("数据库被占用"));
  const without = render({
    preview: preview(),
    report: report({ committed: false, rolledBack: false, rollbackError: null }),
  });
  assert.ok(text(without.html).includes("请检查数据库状态"));
});

test("a parse failure keeps the view usable and names no content", () => {
  const { html } = render({
    sourceName: "broken.json",
    error: "导出文件不是有效的 JSON，原文件未改动",
  });
  const plain = text(html);
  assert.ok(plain.includes("导出文件不是有效的 JSON"), plain);
  assert.ok(html.includes('role="alert"'));
  assert.ok(html.includes("还没有解析结果"), "no preview was invented");
});

test("callbacks are wired to the controls and never fired by rendering", () => {
  const { calls } = render();
  assert.deepEqual(calls, {
    pick: 0,
    previewCalls: 0,
    passphrases: [],
    toggled: [],
    policies: [],
    commits: 0,
    cancels: 0,
    rows: [],
    back: 0,
  });
});

test("the busy state disables every control that would act", () => {
  const { html } = render({ preview: preview(), busy: true });
  const disabled = html.match(/<button[^>]*>/g) ?? [];
  assert.ok(disabled.length > 0);
  for (const button of disabled) {
    // The commit button is disabled through `canCommit`; the rest carry it.
    assert.ok(/disabled=""/.test(button) || button.includes("导入 "), button);
  }
  assert.ok(html.includes("解析中…"));
  assert.ok(!canCommit({ preview: preview(), selected: ["snippets"], busy: true }));
});
