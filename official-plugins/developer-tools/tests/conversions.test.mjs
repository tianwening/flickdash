import assert from "node:assert/strict";
import { createRequire } from "node:module";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const repoRoot = path.resolve(root, "../..");
const requireFromRuntime = createRequire(path.join(repoRoot, "plugin-runtime/package.json"));
const esbuild = requireFromRuntime("esbuild");

const bundle = await esbuild.build({
  entryPoints: [path.join(root, "src/lib/conversions.ts")],
  bundle: true,
  write: false,
  format: "esm",
  platform: "node",
  target: "node20",
  logLevel: "silent",
});
const code = bundle.outputFiles[0].text;
const tools = await import(`data:text/javascript;base64,${Buffer.from(code).toString("base64")}`);

test("formats and minifies JSON without changing values", () => {
  const input = '{"name":"flickdash","nested":{"ok":true},"list":[1,2,3]}';
  const pretty = tools.formatJson(input, "pretty");
  assert.equal(pretty.ok, true);
  assert.match(pretty.value, /\n  "name": "flickdash"/);
  const minified = tools.formatJson(input, "minify");
  assert.equal(minified.ok, true);
  assert.equal(minified.value, input);
  assert.deepEqual(JSON.parse(pretty.value), JSON.parse(minified.value));
});

test("reports JSON errors without echoing input", () => {
  assert.deepEqual(tools.formatJson("  ", "pretty"), { ok: false, code: "error.json.empty" });
  const invalid = tools.formatJson('{"secret":"synthetic-secret"', "pretty");
  assert.equal(invalid.ok, false);
  assert.equal(invalid.code, "error.json.invalid");
  assert.ok(!JSON.stringify(invalid).includes("synthetic-secret"));
});

test("round-trips UTF-8 Base64 and rejects malformed values", () => {
  const samples = ["hello", "你好，Flickdash", "emoji 🚀 line\nbreak"];
  for (const sample of samples) {
    const encoded = tools.transformBase64(sample, "encode");
    assert.equal(encoded.ok, true);
    const decoded = tools.transformBase64(encoded.value, "decode");
    assert.equal(decoded.ok, true);
    assert.equal(decoded.value, sample);
  }
  assert.deepEqual(tools.transformBase64("aGVsbG8=", "decode"), { ok: true, value: "hello" });
  assert.equal(tools.transformBase64("a", "decode").code, "error.base64.invalid");
  assert.equal(tools.transformBase64("!!!!", "decode").code, "error.base64.invalid");
  assert.equal(tools.transformBase64("//8=", "decode").code, "error.base64.invalid");
});

test("encodes and decodes URL components and rejects broken escapes", () => {
  assert.deepEqual(tools.transformUrl("你好 world&x=1", "encode"), {
    ok: true,
    value: "%E4%BD%A0%E5%A5%BD%20world%26x%3D1",
  });
  assert.deepEqual(tools.transformUrl("%E4%BD%A0%E5%A5%BD", "decode"), { ok: true, value: "你好" });
  assert.equal(tools.transformUrl("%E0%A4%A", "decode").code, "error.url.invalid");
  assert.equal(tools.transformUrl("", "encode").code, "error.url.invalid");
});

test("converts seconds, milliseconds and the current time", () => {
  const seconds = tools.convertTimestamp("1704164645", { unit: "auto", now: 0 });
  assert.equal(seconds.ok, true);
  assert.equal(seconds.iso, "2024-01-02T03:04:05.000Z");
  assert.equal(seconds.unixSeconds, "1704164645");
  assert.equal(seconds.unixMilliseconds, "1704164645000");
  assert.equal(seconds.utc, "2024-01-02 03:04:05 UTC");

  const milliseconds = tools.convertTimestamp("1704164645123", { unit: "auto", now: 0 });
  assert.equal(milliseconds.ok, true);
  assert.equal(milliseconds.iso, "2024-01-02T03:04:05.123Z");

  const explicit = tools.convertTimestamp("1704164645", { unit: "seconds", now: 0 });
  assert.equal(explicit.iso, seconds.iso);

  const current = tools.convertTimestamp("", { unit: "auto", now: 1704164645000 });
  assert.equal(current.iso, "2024-01-02T03:04:05.000Z");

  assert.equal(tools.convertTimestamp("not-a-number").code, "error.timestamp.invalid");
  assert.equal(tools.convertTimestamp("9".repeat(17)).code, "error.timestamp.invalid");
});

test("rejects results over the preview budget", () => {
  const huge = tools.transformUrl("a".repeat(tools.MAX_RESULT_LENGTH + 1), "encode");
  assert.equal(huge.ok, false);
  assert.equal(huge.code, "error.result.too_large");
});

test("generates RFC 4122 version 4 UUIDs", () => {
  const first = tools.generateUuid();
  const second = tools.generateUuid();
  assert.match(first, /^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/);
  assert.match(second, /^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/);
  assert.notEqual(first, second);
});
