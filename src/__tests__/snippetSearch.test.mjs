import assert from "node:assert/strict";
import test from "node:test";

import {
  SNIPPET_RESULT_PREFIX,
  caretOffset,
  exactSnippetTrigger,
  isSnippetResultId,
  matchSnippets,
  mergeSnippetResults,
  snippetResult,
  snippetResultId,
} from "../lib/snippetSearch.ts";

function snippet(overrides = {}) {
  return {
    id: "s1",
    name: "Mail address",
    keyword: "mail",
    body: "hello@example.com",
    ...overrides,
  };
}

function result(id, title, kind = "app") {
  return { id, kind, title, subtitle: null, positions: [] };
}

test("an empty query never answers with a snippet", () => {
  assert.deepEqual(matchSnippets([snippet()], ""), []);
  assert.deepEqual(matchSnippets([snippet()], "   "), []);
  const merged = mergeSnippetResults([result("a", "App")], [snippet()], "");
  assert.equal(merged.length, 1);
  assert.equal(merged[0].id, "a");
});

test("the keyword of a snippet answers the query", () => {
  const hits = matchSnippets([snippet()], "mail");
  assert.equal(hits.length, 1);
  assert.equal(hits[0].match, "keyword");
});

test("the keyword answers a prefix of the query and the name a part of it", () => {
  const hits = matchSnippets([snippet()], "mai");
  assert.equal(hits[0].match, "keyword-prefix");
  const byName = matchSnippets([snippet()], "address");
  assert.equal(byName[0].match, "name");
});

test("the body of a snippet never answers a query", () => {
  assert.deepEqual(matchSnippets([snippet()], "example.com"), []);
});

test("the query is matched without regard to the case", () => {
  const hits = matchSnippets([snippet()], "MAIL");
  assert.equal(hits.length, 1);
  assert.equal(hits[0].match, "keyword");
});

test("a snippet without a name or a keyword never answers", () => {
  assert.deepEqual(matchSnippets([snippet({ name: "", keyword: "" })], "mail"), []);
});

test("the row of a snippet carries its name and its keyword", () => {
  const row = snippetResult(snippet(), 0);
  assert.equal(row.kind, "snippet");
  assert.equal(row.title, "Mail address");
  assert.equal(row.subtitle, "mail");
  assert.deepEqual(row.positions, []);
  assert.ok(row.id.startsWith(SNIPPET_RESULT_PREFIX));
  assert.equal(isSnippetResultId(row.id), true);
  assert.equal(isSnippetResultId("app-1"), false);
});

test("a snippet without a name answers with its keyword", () => {
  const row = snippetResult(snippet({ name: "" }), 0);
  assert.equal(row.title, "mail");
});

test("the id of a snippet row is stable and finds the row again", () => {
  assert.equal(snippetResultId(snippet(), 0), snippetResultId(snippet(), 0));
  assert.equal(snippetResultId(snippet({ id: "s2" }), 0), `${SNIPPET_RESULT_PREFIX}s2`);
  assert.notEqual(snippetResultId(snippet({ id: "" }), 0), snippetResultId(snippet({ id: "" }), 1));
});

test("a snippet whose keyword is the query comes first", () => {
  const merged = mergeSnippetResults(
    [result("app-1", "Mail app"), result("app-2", "Other")],
    [snippet()],
    "mail",
  );
  assert.equal(merged.length, 3);
  assert.equal(merged[0].kind, "snippet");
  assert.equal(merged[1].id, "app-1");
  assert.equal(merged[2].id, "app-2");
});

test("a snippet that only matches by name stays behind the rows of the backend", () => {
  const merged = mergeSnippetResults(
    [result("app-1", "Mail app")],
    [snippet({ keyword: "addr", name: "Mail address" })],
    "mail",
  );
  assert.equal(merged.length, 2);
  assert.equal(merged[0].id, "app-1");
  assert.equal(merged[1].kind, "snippet");
});

test("the rows of the backend keep their order", () => {
  const base = [result("app-1", "One"), result("app-2", "Two")];
  const merged = mergeSnippetResults(base, [], "one");
  assert.deepEqual(merged.map((row) => row.id), ["app-1", "app-2"]);
});

test("a query without a snippet leaves the rows of the backend alone", () => {
  const base = [result("app-1", "One")];
  const merged = mergeSnippetResults(base, [snippet()], "nothing");
  assert.deepEqual(merged, base);
});

test("only the whole keyword triggers a snippet", () => {
  const items = [snippet({ keyword: "::docs", name: "docs" })];
  assert.equal(exactSnippetTrigger(items, "::docs")?.keyword, "::docs");
  assert.equal(exactSnippetTrigger(items, "::DOCS")?.keyword, "::docs");
  assert.equal(exactSnippetTrigger(items, "  ::docs  ")?.keyword, "::docs");
  // A word that is still being typed never fires.
  assert.equal(exactSnippetTrigger(items, "::doc"), null);
  assert.equal(exactSnippetTrigger(items, "::docsx"), null);
  assert.equal(exactSnippetTrigger(items, ""), null);
  assert.equal(exactSnippetTrigger(items, "   "), null);
  // A snippet without a keyword never triggers.
  assert.equal(exactSnippetTrigger([snippet({ keyword: "" })], ""), null);
});

test("the caret is counted over characters, not bytes", () => {
  assert.equal(caretOffset("hello", 2), 2);
  assert.equal(caretOffset("hello", null), 5);
  assert.equal(caretOffset("hello", 99), 5);
  assert.equal(caretOffset("hello", -3), 0);
  // An emoji is one character but two units, so the offset moves with it.
  assert.equal(caretOffset("🐛fix", 1), 2);
  assert.equal(caretOffset("你好世界", 2), 2);
});
