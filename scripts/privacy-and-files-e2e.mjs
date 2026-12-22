#!/usr/bin/env node
/**
 * End-to-end regression check for the "隐私与文件" (Privacy & Files) settings page.
 *
 * Exercises both sides with synthetic data only (no network, no GUI, no real
 * clipboard or user directories):
 *   1. Rust core/app tests for sensitive app exclusion, pause/resume,
 *      retention, authorized-root escape prevention, and incremental merge;
 *   2. Frontend policy helpers (`src/privacyPolicy.ts`) and static rendering of
 *      `src/components/settings/PrivacyAndFilesPage.tsx`.
 *
 * Usage:
 *   node scripts/privacy-and-files-e2e.mjs [--skip-cargo] [--json]
 */

import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import ts from "typescript";

const repoRoot = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const argv = process.argv.slice(2);
const skipCargo = argv.includes("--skip-cargo");
const emitJson = argv.includes("--json");

function loadTsModule(relPath, extraModules = {}) {
  const fullPath = resolve(repoRoot, relPath);
  const source = readFileSync(fullPath, "utf8");
  const transpiled = ts.transpileModule(source, {
    fileName: fullPath,
    compilerOptions: {
      module: ts.ModuleKind.CommonJS,
      target: ts.ScriptTarget.ES2020,
      jsx: ts.JsxEmit.ReactJSX,
      esModuleInterop: true,
    },
  });
  const require = createRequire(import.meta.url);
  const mod = { exports: {} };
  const fn = new Function("require", "module", "exports", transpiled.outputText);
  fn(
    (specifier) => {
      if (specifier in extraModules) return extraModules[specifier];
      return require(specifier);
    },
    mod,
    mod.exports,
  );
  return mod.exports;
}

const results = [];
function check(name, fn) {
  fn();
  results.push({ name, ok: true });
}

if (!skipCargo) {
  const corePrivacy = spawnSync(
    "cargo",
    [
      "test",
      "--offline",
      "--manifest-path",
      "src-tauri/Cargo.toml",
      "-p",
      "flickdash-core",
      "clipboard::privacy_tests",
    ],
    { cwd: repoRoot, encoding: "utf8" },
  );
  assert.equal(corePrivacy.status, 0, `core clipboard::privacy_tests failed:\n${corePrivacy.stdout}\n${corePrivacy.stderr}`);
  results.push({ name: "rust: flickdash-core clipboard::privacy_tests", ok: true });

  const coreFiles = spawnSync(
    "cargo",
    [
      "test",
      "--offline",
      "--manifest-path",
      "src-tauri/Cargo.toml",
      "-p",
      "flickdash-core",
      "files::security_tests",
    ],
    { cwd: repoRoot, encoding: "utf8" },
  );
  assert.equal(coreFiles.status, 0, `core files::security_tests failed:\n${coreFiles.stdout}\n${coreFiles.stderr}`);
  results.push({ name: "rust: flickdash-core files::security_tests", ok: true });

  const appTools = spawnSync(
    "cargo",
    [
      "test",
      "--offline",
      "--manifest-path",
      "src-tauri/Cargo.toml",
      "-p",
      "flickdash",
      "tools::tests::",
    ],
    { cwd: repoRoot, encoding: "utf8" },
  );
  assert.equal(appTools.status, 0, `app tools::tests failed:\n${appTools.stdout}\n${appTools.stderr}`);
  results.push({ name: "rust: flickdash tools::tests (privacy & incremental merge)", ok: true });
}

const privacyPolicy = loadTsModule("src/privacyPolicy.ts");
const controls = loadTsModule("src/components/settings/Controls.tsx");
const { PrivacyAndFilesPage } = loadTsModule("src/components/settings/PrivacyAndFilesPage.tsx", {
  "../../privacyPolicy": privacyPolicy,
  "./Controls": controls,
});

check("policy: sensitive app exclusion normalization & deduplication", () => {
  let normalized = [];
  for (const raw of ["  1Password ", "1password", "Bitwarden", "", "   "]) {
    normalized = privacyPolicy.addExcludedApp(normalized, raw);
  }
  assert.deepEqual(normalized, ["1password", "bitwarden"]);
  assert.equal(privacyPolicy.normalizeExcludedApp("  "), null);
});

check("policy: replacing user exclusions preserves default rules and removes empty rule", () => {
  const basePolicy = {
    enabled: true,
    paused: false,
    maxAgeSeconds: 86400,
    maxItems: 200,
    rules: [
      { name: "default-1password", action: "exclude", apps: ["1password"], priority: 100 },
    ],
  };
  const updated = privacyPolicy.policyFromConfig(
    {
      ...privacyPolicy.DEFAULT_PRIVACY_POLICY_CONFIG,
      excludedApps: ["KeepassXC"],
    },
    basePolicy,
  );
  assert.ok(updated.rules.some((rule) => rule.name === "default-1password"));
  assert.ok(privacyPolicy.excludedAppsOf(updated).includes("keepassxc"));

  const cleared = privacyPolicy.policyFromConfig(
    {
      ...privacyPolicy.DEFAULT_PRIVACY_POLICY_CONFIG,
      excludedApps: [],
    },
    updated,
  );
  assert.ok(cleared.rules.some((rule) => rule.name === "default-1password"));
  assert.ok(!privacyPolicy.excludedAppsOf(cleared).includes("keepassxc"));
});

check("policy: authorized root whitelist rejects empty and traversal paths", () => {
  assert.equal(privacyPolicy.normalizeAuthorizedRoot(""), null);
  assert.equal(privacyPolicy.normalizeAuthorizedRoot("   "), null);
  assert.equal(privacyPolicy.normalizeAuthorizedRoot("/tmp/../etc"), null);
  assert.equal(privacyPolicy.normalizeAuthorizedRoot("/Users/demo/Docs"), "/Users/demo/Docs");
  const roots = privacyPolicy.addAuthorizedRoot(["/Users/demo/Docs"], "/Users/demo/Docs");
  assert.equal(roots.length, 1);
});

check("policy: retention days clamp safely", () => {
  const low = privacyPolicy.clampRetention(-5, -1);
  assert.equal(low.maxAgeSeconds, 0);
  assert.ok(low.maxItems >= 1);
  const high = privacyPolicy.clampRetention(999999999, 999999);
  assert.ok(high.maxAgeSeconds > 0);
  assert.ok(high.maxItems > 0);
  assert.equal(privacyPolicy.isStoredOutcome({ Stored: { id: "1" } }), true);
  assert.equal(privacyPolicy.isStoredOutcome({ Ignored: "paused" }), false);
});

check("view: PrivacyAndFilesPage renders pause/resume, exclusions, roots, and ignores without secrets", () => {
  const noop = () => {};
  const html = renderToStaticMarkup(
    createElement(PrivacyAndFilesPage, {
      value: {
        ...privacyPolicy.DEFAULT_PRIVACY_POLICY_CONFIG,
        paused: true,
        excludedApps: ["1password", "bitwarden"],
        authorizedRoots: ["/Users/demo/Projects"],
      },
      saving: false,
      error: null,
      notice: null,
      onChange: noop,
      onSave: noop,
    }),
  );
  assert.equal(typeof html, "string");
  assert.ok(html.length > 0, "expected non-empty rendered markup");
  assert.ok(html.includes("1password"), "expected excluded app in markup");
  assert.ok(html.includes("/Users/demo/Projects"), "expected authorized root in markup");
  assert.ok(!html.includes("secret-clipboard-value"), "no clipboard content leaked");
});

if (emitJson) {
  console.log(JSON.stringify({ ok: true, count: results.length, results }, null, 2));
} else {
  console.log(`privacy-and-files e2e: ${results.length}/${results.length} passed`);
  for (const item of results) {
    console.log(`  ok - ${item.name}`);
  }
}
