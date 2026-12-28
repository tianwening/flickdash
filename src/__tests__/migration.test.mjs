import assert from "node:assert/strict";
import test from "node:test";
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { defaultCategories, migrationSession, selectedCount, reviewRows } from "../lib/migration.ts";
import { loadTsx } from "./tsxHarness.mjs";

function preview() {
  return {
    id: "preview-1", sourceFile: "test.json", extensions: ["fixture"], extensionCount: 1,
    categories: ["favorites", "hotkeys", "notes", "layouts", "clipboard"].map((category) => ({
      category, total: 2, importable: 2, conflicts: 1, partial: 0, unsupported: 0, pending: 0, duplicates: 0,
    })),
    items: ["favorites", "hotkeys"].flatMap((category) => [
      { category, status: "new", key: "alt+1 → Alpha" },
      { category, status: "conflict", key: "alt+2 → Beta", reason: "import.binding.conflict" },
    ]),
  };
}

test("review and cancel do not write, confirmation consumes the exact target once", async () => {
  const writes = [];
  const session = migrationSession({
    preview: async () => preview(),
    commit: async (...args) => { writes.push(args); return { committed: true }; },
  });
  const result = await session.review("a.json");
  assert.equal(selectedCount(result, ["favorites"]), 1);
  session.cancel();
  await session.confirm(result.id, ["favorites"]);
  assert.deepEqual(writes, []);
  await session.review("b.json");
  await session.confirm("other", ["hotkeys"]);
  await session.confirm(result.id, []);
  assert.deepEqual(writes, []);
  await Promise.all([session.confirm(result.id, ["favorites"]), session.confirm(result.id, ["hotkeys"])]);
  assert.deepEqual(writes, [["b.json", result.id, ["favorites"], "skip", undefined]]);
});

test("late previews and truncated shortcut sets cannot register unseen bindings", async () => {
  const pending = Promise.withResolvers();
  const session = migrationSession({ preview: () => pending.promise, commit: () => assert.fail("unexpected commit") });
  const late = session.review("stale.json");
  session.cancel();
  pending.resolve(preview());
  assert.equal(await late, null);
  const partial = preview();
  partial.items.pop();
  assert.equal(reviewRows(partial)[1].incomplete, true);
  assert.equal(selectedCount(partial, ["hotkeys"]), 0);
  const hidden = migrationSession({ preview: async () => partial, commit: () => assert.fail("partial shortcut review") });
  await hidden.review("large.json");
  assert.equal(await hidden.confirm(partial.id, ["hotkeys"]), null);
});

test("both languages expose the reviewed targets, opt-in shortcut and extension notice", async () => {
  const i18n = await import("../i18n/i18n.ts");
  const { MigrationReview } = loadTsx("./components/Migration.tsx", { "../i18n/i18n": i18n, "../ipc": {} });
  for (const locale of ["zh-CN", "en-US"]) {
    await i18n.loadLocale(locale);
    const html = renderToStaticMarkup(createElement(MigrationReview, {
      preview: preview(), selected: ["favorites"], toggle: () => assert.fail("render must not dispatch"),
    }));
    assert.equal(html.match(/checked=""/g)?.length, 1);
    assert.ok(html.includes("alt+1 → Alpha"));
    assert.ok(html.includes("fixture"));
    for (const key of ["import.review.store", "import.cat.clipboard.hint", "import.cat.notes.hint", "import.cat.layouts.hint"]) {
      assert.ok(html.includes(i18n.t(key)));
    }
    assert.ok(html.includes(i18n.t("import.cat.hotkeys.hint")));
    assert.ok(html.includes(i18n.t("import.binding.conflict")));
  }
});

test("clipboard and shortcuts require opt-in and only selected categories reach commit", async () => {
  const writes = [];
  const session = migrationSession({
    preview: async () => preview(),
    commit: async (...args) => { writes.push(args); return { committed: true }; },
  });
  const first = await session.review("local.rayconfig");
  assert.deepEqual(defaultCategories(first), ["favorites", "notes", "layouts"]);
  await session.confirm(first.id, defaultCategories(first));
  const second = await session.review("local.rayconfig");
  await session.confirm(second.id, ["clipboard"]);
  assert.deepEqual(writes.map((args) => args[2]), [["favorites", "notes", "layouts"], ["clipboard"]]);
});
