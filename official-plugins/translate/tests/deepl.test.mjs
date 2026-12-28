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
  entryPoints: [path.join(root, "src/lib/deepl.ts")],
  bundle: true,
  write: false,
  format: "esm",
  platform: "node",
  target: "node20",
  logLevel: "silent",
});
const code = bundle.outputFiles[0].text;
const deepl = await import(
  `data:text/javascript;base64,${Buffer.from(code).toString("base64")}`
);

test("builds free and pro DeepL requests without leaking credentials into the body", () => {
  const free = deepl.buildTranslateRequest({
    text: "hello world",
    source: "en",
    target: "zh-hans",
    apiKey: "synthetic-key",
    plan: "free",
  });
  assert.equal(free.url, "https://api-free.deepl.com/v2/translate");
  assert.equal(free.headers.Authorization, "DeepL-Auth-Key synthetic-key");
  assert.match(free.body, /text=hello\+world/);
  assert.match(free.body, /target_lang=ZH-HANS/);
  assert.match(free.body, /source_lang=EN/);
  assert.ok(!free.body.includes("synthetic-key"));

  const pro = deepl.buildTranslateRequest({
    text: "hello",
    source: "",
    target: "ja",
    apiKey: "synthetic-key",
    plan: "pro",
  });
  assert.equal(pro.url, "https://api.deepl.com/v2/translate");
  assert.ok(!pro.body.includes("source_lang"));
});

test("parses DeepL responses and maps failures to stable keys", () => {
  const ok = deepl.parseTranslateResponse(
    200,
    JSON.stringify({ translations: [{ text: "你好", detected_source_language: "EN" }] }),
  );
  assert.deepEqual(ok, { ok: true, text: "你好", detectedSource: "EN" });
  assert.deepEqual(deepl.parseTranslateResponse(401, ""), {
    ok: false,
    code: "error.translate.auth",
  });
  assert.deepEqual(deepl.parseTranslateResponse(429, ""), {
    ok: false,
    code: "error.translate.quota",
  });
  assert.deepEqual(deepl.parseTranslateResponse(500, ""), {
    ok: false,
    code: "error.translate.http",
  });
  assert.deepEqual(deepl.parseTranslateResponse(200, "not json"), {
    ok: false,
    code: "error.translate.response",
  });
});

test("resolves submitted keys over saved ones without keeping whitespace", () => {
  assert.deepEqual(deepl.resolveApiKeyFromSubmission("  typed  ", "saved"), {
    key: "typed",
    shouldSave: true,
  });
  assert.deepEqual(deepl.resolveApiKeyFromSubmission("", "  saved  "), {
    key: "saved",
    shouldSave: false,
  });
  assert.deepEqual(deepl.resolveApiKeyFromSubmission("", null), {
    key: null,
    shouldSave: false,
  });
});
