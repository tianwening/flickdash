import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import test from "node:test";

const root = process.cwd();
const source = JSON.parse(fs.readFileSync(path.join(root, "package.json"), "utf8"));
const built = JSON.parse(fs.readFileSync(path.join(root, "dist/package.json"), "utf8"));

test("manifest follows the Flickdash build contract", () => {
  assert.equal(source.id, source.name);
  assert.equal(source.sdk, "@flickdash/api");
  assert.ok(Array.isArray(source.permissions));
  assert.deepEqual(built.permissions, source.permissions);
  assert.deepEqual(built.network, source.network);
  assert.ok(built.commands.length > 0);
});

test("every command has a compiled CommonJS entry", () => {
  for (const command of built.commands) {
    const file = path.join(root, "dist", command.entry);
    assert.ok(fs.existsSync(file), `missing ${command.entry}`);
    assert.match(fs.readFileSync(file, "utf8"), /require\(["']@flickdash\/api["']\)/);
  }
});
