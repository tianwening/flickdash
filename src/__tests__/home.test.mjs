import assert from "node:assert/strict";
import test from "node:test";
import { fileResults, homeRows, homeView, reorderVisible } from "../launcher/home.ts";
import { FILTERABLE_VIEWS, isFilterShortcut } from "../interaction/contract.ts";

test("home has no filter and file search keeps its exact filter shortcuts", () => {
  assert.equal(FILTERABLE_VIEWS.has("root"), false);
  assert.equal(homeView.filters, undefined);
  assert.equal(FILTERABLE_VIEWS.has("files"), true);
  for (const mod of [{ metaKey: true }, { ctrlKey: true }]) {
    assert.equal(isFilterShortcut({ key: "p", ...mod }), true);
    for (const extras of [
      { keyCode: 229 },
      { shiftKey: true },
      { repeat: true },
      { ctrlKey: true, metaKey: true },
    ]) {
      assert.equal(isFilterShortcut({ key: "p", ...mod, ...extras }), false);
    }
  }
});

test("home keeps all logical IDs and positions independent of headings", () => {
  for (const count of [50, 1000, 10000]) {
    const matches = Array.from({ length: count }, (_, i) => ({
      id: "app:" + i,
      kind: "app",
      favorite: i < 2,
      suggested: i >= 2 && i < 8,
    }));
    const { rows, byId, favoriteIds } = homeRows(matches, true);
    assert.deepEqual(favoriteIds, ["app:0", "app:1"]);
    assert.deepEqual(
      rows.filter((row) => row.group).map((row) => row.group),
      ["favorites", "suggestions", "results"],
    );
    assert.equal(byId.size, count);
    assert.equal(new Set(rows.map((row) => row.key)).size, count + 3);
    for (const index of [0, 1, 2, 7, 8, 50, count - 1].filter((i) => i < count)) {
      assert.equal(rows[byId.get(matches[index].id)].index, index);
    }
  }
});

test("scoped drag preserves unavailable favorites and rejects stale IDs", () => {
  const ids = ["a", "hidden", "b", "other", "c"];
  assert.deepEqual(reorderVisible(ids, ["b", "c", "a"]), ["b", "hidden", "c", "other", "a"]);
  assert.equal(reorderVisible(ids, ["b", "gone"]), ids);
  assert.equal(reorderVisible(ids, ["b", "b"]), ids);
});

test("file preview has its own budget and expanded results include the last path", () => {
  const rows = Array.from({ length: 1000 }, (_, i) => ({ path: "/fixture/" + i, name: "same" }));
  assert.equal(fileResults(rows, true).length, 8);
  const files = fileResults(rows, false);
  assert.equal(files.at(-1).id, "file:/fixture/999");
  assert.equal(homeRows(files, false).byId.get("file:/fixture/999"), 1000);
});
