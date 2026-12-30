import assert from "node:assert/strict";
import test from "node:test";
import { loadTsx } from "./tsxHarness.mjs";

const i18nMock = await import("../i18n/i18n.ts");
await i18nMock.loadLocale("zh-CN");
const fileSearchLogicMock = loadTsx("./lib/fileSearchLogic.ts", {
  "../i18n/i18n": i18nMock,
});
const {
  FILE_PREFETCH_PX,
  acceptFileRows,
  isStalePage,
  shouldPrefetchFilePage,
  viewportBottomGap,
} = loadTsx("./lib/filePaging.ts", { "./fileSearchLogic": fileSearchLogicMock });

function row(name, path, isDir = false) {
  return { name, path, isDir, subtitle: "", size: 10, modified: 1 };
}

test("appended pages keep order and drop unsafe or repeated paths", () => {
  const seen = new Set();
  const first = acceptFileRows(seen, [
    row("a.txt", "/demo/a.txt"),
    row("a.txt", "/demo/a.txt"),
    row("../escape", "/demo/../escape"),
    row("b.txt", "/demo/b.txt"),
  ]);
  assert.deepEqual(first.map((item) => item.path), ["/demo/a.txt", "/demo/b.txt"]);
  const second = acceptFileRows(seen, [
    row("b.txt", "/demo/b.txt"),
    row("c.txt", "/demo/c.txt"),
  ]);
  assert.deepEqual(second.map((item) => item.path), ["/demo/c.txt"]);
  assert.deepEqual([...seen], ["/demo/a.txt", "/demo/b.txt", "/demo/c.txt"]);
});

test("a page is stale when flagged or when its snapshot revision moved", () => {
  assert.equal(isStalePage({ stale: false, revision: 5 }, null), false);
  assert.equal(isStalePage({ stale: false, revision: 5 }, 5), false);
  assert.equal(isStalePage({ stale: false, revision: 6 }, 5), true);
  assert.equal(isStalePage({ stale: true, revision: 5 }, 5), true);
});

test("prefetch triggers near the selected row and near the viewport bottom", () => {
  const base = {
    hasMore: true,
    loadingMore: false,
    error: null,
    selected: 0,
    visibleCount: 100,
    bottomGap: 5000,
  };
  assert.equal(shouldPrefetchFilePage(base), false);
  assert.equal(shouldPrefetchFilePage({ ...base, selected: 59 }), false);
  assert.equal(shouldPrefetchFilePage({ ...base, selected: 60 }), true);
  assert.equal(
    shouldPrefetchFilePage({ ...base, bottomGap: FILE_PREFETCH_PX }),
    true,
  );
  assert.equal(
    shouldPrefetchFilePage({ ...base, bottomGap: FILE_PREFETCH_PX + 1 }),
    false,
  );
  // A short page is immediately close to its own end.
  assert.equal(shouldPrefetchFilePage({ ...base, visibleCount: 12 }), true);
  assert.equal(shouldPrefetchFilePage({ ...base, visibleCount: 0 }), false);
  assert.equal(shouldPrefetchFilePage({ ...base, hasMore: false }), false);
  assert.equal(shouldPrefetchFilePage({ ...base, loadingMore: true }), false);
  assert.equal(shouldPrefetchFilePage({ ...base, error: "failed" }), false);
});

test("viewport bottom gap stays non-negative when scrolled past the virtual height", () => {
  assert.equal(viewportBottomGap(null, 1000), null);
  assert.equal(
    viewportBottomGap({ scrollTop: 500, clientHeight: 200 }, 1200),
    500,
  );
  assert.equal(
    viewportBottomGap({ scrollTop: 1400, clientHeight: 200 }, 1200),
    0,
  );
});
