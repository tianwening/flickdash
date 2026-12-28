import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import test from "node:test";

const root = process.cwd();
const source = JSON.parse(fs.readFileSync(path.join(root, "package.json"), "utf8"));
const built = JSON.parse(fs.readFileSync(path.join(root, "dist/package.json"), "utf8"));

test("manifest declares fixed DeepL hosts and minimal permissions", () => {
  assert.equal(source.id, "translate");
  assert.equal(source.id, source.name);
  assert.equal(source.sdk, "@flickdash/api");
  assert.deepEqual(source.network, ["api-free.deepl.com", "api.deepl.com"]);
  assert.deepEqual(
    [...source.permissions].sort(),
    ["clipboard.write", "network", "secrets", "selection.read"],
  );
  assert.deepEqual(
    built.commands.map((command) => command.entry),
    ["translate.js", "translate-selection.js"],
  );
});

test("locales share keys and placeholder variables", () => {
  const en = JSON.parse(fs.readFileSync(path.join(root, "src/locales/en-US.json"), "utf8"));
  const zh = JSON.parse(fs.readFileSync(path.join(root, "src/locales/zh-CN.json"), "utf8"));
  assert.deepEqual(Object.keys(en).sort(), Object.keys(zh).sort());
  for (const key of Object.keys(en)) {
    const placeholders = (text) =>
      [...text.matchAll(/\{([a-zA-Z0-9_]+)\}/g)].map((match) => match[1]).sort();
    assert.deepEqual(placeholders(en[key]), placeholders(zh[key]), key);
    assert.ok(en[key].trim().length > 0, key);
    assert.ok(zh[key].trim().length > 0, key);
  }
});

test("plugin source keeps credentials out of storage, logs and direct fetch", () => {
  const pending = [path.join(root, "src")];
  const files = [];
  while (pending.length > 0) {
    const current = pending.pop();
    for (const entry of fs.readdirSync(current, { withFileTypes: true })) {
      const full = path.join(current, entry.name);
      if (entry.isDirectory()) pending.push(full);
      else if (/\.(ts|tsx)$/.test(entry.name)) files.push(full);
    }
  }
  assert.ok(files.length >= 6);
  for (const file of files) {
    const text = fs.readFileSync(file, "utf8");
    const relative = path.relative(root, file);
    assert.doesNotMatch(text, /\bStorage\./, relative);
    assert.doesNotMatch(text, /\bconsole\./, relative);
    assert.doesNotMatch(text, /(?<!Network\.)\bfetch\s*\(/, relative);
    assert.doesNotMatch(text, /@raycast\/api|@tauri-apps\/api/, relative);
  }
});
