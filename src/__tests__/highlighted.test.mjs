import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
import test from "node:test";
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import ts from "typescript";

const source = readFileSync(new URL("../components/Highlighted.tsx", import.meta.url), "utf8");
const { outputText } = ts.transpileModule(source, {
  fileName: "Highlighted.tsx",
  compilerOptions: {
    jsx: ts.JsxEmit.ReactJSX,
    module: ts.ModuleKind.CommonJS,
    target: ts.ScriptTarget.ES2022,
  },
});
const components = {};
new Function("require", "exports", outputText)(createRequire(import.meta.url), components);

function render(text, positions) {
  return renderToStaticMarkup(createElement(components.Highlighted, { text, positions }));
}

test("invalid positions leave the original text unmarked", () => {
  assert.equal(render("😀Ａ", [-1, 0.5, 2, 999, NaN, Infinity]), "😀Ａ");
  assert.equal(render("", [0]), "");
  assert.equal(render("abc", []), "abc");
});

test("positions count original code points including separators", () => {
  assert.equal(
    render("😀Ａ-B", [3, 1, 1, -1, 4]),
    "<span>😀</span><mark>Ａ</mark><span>-</span><mark>B</mark>",
  );
});

test("the last searchable character is marked and the full suffix survives", () => {
  const text = "😀".repeat(255) + "Ｂ尾部";
  const html = render(text, [255, 258, 999]);
  assert.equal(html.replace(/<[^>]+>/g, ""), text);
  assert.deepEqual(html.match(/<mark>.*?<\/mark>/g), ["<mark>Ｂ</mark>"]);
  assert.ok(!html.includes("undefined"));
});
