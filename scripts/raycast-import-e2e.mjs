#!/usr/bin/env node
/**
 * End-to-end check of the Raycast import, from bytes on disk to the rendered
 * view.
 *
 * The script runs the three sides of the import against the *same* synthetic
 * fixtures:
 *
 *   1. core — `cargo test -p flickdash-core raycast_import` with
 *      `FLICKDASH_RAYCAST_FIXTURES` pointing at the fixtures and
 *      `FLICKDASH_RAYCAST_REPORT_DIR` pointing at this run's directory, so
 *      core writes the real previews and reports as JSON;
 *   2. the fixtures themselves — a Node-side re-read that checks the shapes
 *      core is documented to accept, and that no fixture contains real user
 *      data;
 *   3. the view — `src/components/ImportView.tsx` rendered with those JSON
 *      payloads, so the markup is produced from what core really returns rather
 *      than from a hand-written copy.
 *
 * Nothing is downloaded, no application instance is started, no window is shown
 * and no real Raycast, clipboard or user directory is read. Output goes to
 * `src-tauri/target/batch1-20261221/agentD/e2e` by default; nothing is deleted.
 *
 * Usage:
 *   node scripts/raycast-import-e2e.mjs [--keep-cargo] [--skip-cargo] [--json]
 */

import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import {
  cpSync,
  existsSync,
  mkdirSync,
  readFileSync,
  writeFileSync,
} from "node:fs";
import { loadTsx } from "../src/__tests__/tsxHarness.mjs";
import { dirname, join, resolve } from "node:path";
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import * as i18n from "../src/i18n/i18n.ts";
import { defaultCategories } from "../src/lib/migration.ts";
import { fileURLToPath } from "node:url";

import {
  DEFAULT_FIXTURE_DIR,
  FIXTURE_PASSPHRASE,
  FORBIDDEN_WORDS,
  KNOWN_COMMANDS,
  writeFixtures,
} from "./raycast-import-fixtures.mjs";

await i18n.loadLocale("zh-CN");
const repoRoot = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const argv = process.argv.slice(2);
const flag = (name) => argv.includes(name);
const option = (name, fallback) => {
  const index = argv.indexOf(name);
  return index !== -1 && argv[index + 1] ? resolve(process.cwd(), argv[index + 1]) : fallback;
};

const FIXTURES = option("--fixtures", DEFAULT_FIXTURE_DIR);
const WORK = option(
  "--out",
  resolve(repoRoot, "src-tauri/target/batch1-20261221/agentD/e2e"),
);
const PAYLOADS = join(WORK, "payloads");

const checks = [];
function check(name, run) {
  const started = Date.now();
  try {
    run();
    checks.push({ name, ok: true, ms: Date.now() - started });
  } catch (error) {
    checks.push({ name, ok: false, ms: Date.now() - started, error: String(error?.message ?? error) });
  }
}

/* --------------------------------------------------------------- 1. fixtures */

mkdirSync(PAYLOADS, { recursive: true });
const fixturePaths = writeFixtures(FIXTURES);
const originalBroken = readFileSync(join(FIXTURES, "broken.json"));

/** The bytes of one fixture. */
const readFixture = (name) => readFileSync(join(FIXTURES, name));
const readJson = (name) => JSON.parse(readFixture(name).toString("utf8"));

check("the fixtures are generated and readable", () => {
  assert.equal(fixturePaths.length, 9);
  for (const name of [
    "normal.json",
    "conflict-seed.json",
    "conflict.json",
    "partial.json",
    "broken.json",
    "empty.json",
    "binary.dat",
    "no-records.json",
    "settings.rayconfig",
  ]) {
    assert.ok(existsSync(join(FIXTURES, name)), `${name} is missing`);
  }
});

check("the normal fixture covers all three categories", () => {
  const data = readJson("normal.json");
  assert.equal(data.snippets.length, 4);
  assert.equal(data.quicklinks.length, 3);
  assert.equal(Object.keys(data.aliases).length, 3);
  // One record per category has to be refused, so the report is exercised.
  assert.ok(data.snippets.some((row) => row.keyword.includes(" ")));
  assert.ok(data.quicklinks.some((row) => String(row.link).startsWith("file:")));
  assert.ok(Object.values(data.aliases).some((command) => !KNOWN_COMMANDS.includes(command)));
});

check("the conflict fixture collides on keys, not on content", () => {
  const seed = readJson("conflict-seed.json");
  const other = readJson("conflict.json");
  assert.equal(seed.snippets[0].keyword.toLowerCase(), other.snippets[0].keyword.toLowerCase());
  assert.notEqual(seed.snippets[0].text, other.snippets[0].text);
  assert.equal(seed.quicklinks[0].name, other.quicklinks[0].name);
  assert.notEqual(seed.quicklinks[0].link, other.quicklinks[0].link);
  assert.deepEqual(Object.keys(seed.aliases), Object.keys(other.aliases));
  assert.notEqual(seed.aliases.gh, other.aliases.gh);
});

check("the partial fixture has caveats and refusals in every category", () => {
  const data = readJson("partial.json");
  assert.ok(data.snippets.some((row) => String(row.text ?? "").includes("{date format=")));
  assert.ok(data.snippets.some((row) => String(row.text ?? "").includes("{argument")));
  assert.ok(data.snippets.some((row) => !row.keyword));
  assert.ok(data.snippets.some((row) => String(row.keyword).length > 64));
  assert.ok(data.quicklinks.some((row) => String(row.link).includes("{query}")));
  assert.ok(data.quicklinks.some((row) => row.openWith));
  assert.ok(data.quicklinks.some((row) => Array.isArray(row.tags) && row.tags.length > 0));
  assert.ok(data.quicklinks.some((row) => String(row.link).startsWith("file:")));
  assert.ok(data.quicklinks.some((row) => String(row.link).includes("@")));
});

check("the broken fixtures are broken in the documented ways", () => {
  assert.throws(() => JSON.parse(readFixture("broken.json").toString("utf8")));
  assert.equal(readFixture("empty.json").toString("utf8").trim(), "");
  assert.equal(JSON.parse(readFixture("no-records.json").toString("utf8")).snippets, undefined);
  const binary = readFixture("binary.dat");
  assert.ok(binary.includes(0xff), "a byte no text encoder produces");
  assert.throws(() => new TextDecoder("utf-8", { fatal: true }).decode(binary));
  const archive = readFixture("settings.rayconfig");
  assert.ok(archive.subarray(0, 64).includes(0), "a NUL byte marks it as binary");
  assert.ok(archive.subarray(0, 16).toString("utf8").startsWith("RAYCONFIG"));
});

check("no fixture pretends to be a real export of user data", () => {
  for (const name of ["normal.json", "conflict-seed.json", "conflict.json", "partial.json"]) {
    const text = readFixture(name).toString("utf8");
    // Only the synthetic hostnames and words of the generator.
    assert.ok(!/\/Users\/[^"]*\//.test(text), `${name} carries an absolute home path`);
    assert.ok(!text.includes(FIXTURE_PASSPHRASE), `${name} carries the archive password`);
  }
});

/* ------------------------------------------------------------------ 2. core */

/**
 * Where core is tested.
 *
 * `raycast_import` is a new module of `flickdash-core`, and `lib.rs` is a file
 * the main controller owns: until it carries `pub mod raycast_import;` the
 * workspace will not compile the module at all. In that case the crate is
 * copied into this run's directory, the one `pub mod` line is added to the
 * *copy*, and the tests run there. Nothing in the repository is modified, and
 * nothing is deleted — an existing copy is simply overwritten file by file.
 *
 * Once `lib.rs` is wired up, the real workspace is used instead.
 */
function coreWorkspace() {
  const libPath = join(repoRoot, "src-tauri/crates/core/src/lib.rs");
  const lib = readFileSync(libPath, "utf8");
  if (/^\s*pub mod raycast_import;/m.test(lib)) {
    return { cwd: join(repoRoot, "src-tauri"), package: true, wired: true, copy: null };
  }
  const copyRoot = join(WORK, "corecopy");
  const copy = join(copyRoot, "core");
  mkdirSync(copyRoot, { recursive: true });
  // `core::fixture_dir()` puts its temporary files in `<crate>/../../target`,
  // which is this run's directory for a copy. It has to exist.
  mkdirSync(join(WORK, "target"), { recursive: true });
  cpSync(join(repoRoot, "src-tauri/crates/core"), copy, { recursive: true });
  const copyLib = join(copy, "src/lib.rs");
  const source = readFileSync(copyLib, "utf8");
  if (!/^\s*pub mod raycast_import;/m.test(source)) {
    writeFileSync(copyLib, source.replace("pub mod rank;", "pub mod rank;\npub mod raycast_import;"));
  }
  const manifest = join(copy, "Cargo.toml");
  const cargo = readFileSync(manifest, "utf8");
  if (!/^\[workspace\]/m.test(cargo)) {
    // The copy sits under `src-tauri/`, which is itself a workspace, so it has
    // to declare one of its own.
    writeFileSync(manifest, `${cargo}\n[workspace]\n`);
  }
  return { cwd: copy, package: false, wired: false, copy };
}

function runCore() {
  const target = option("--target-dir", resolve(repoRoot, "src-tauri/target/agent-d"));
  const workspace = coreWorkspace();
  const args = workspace.package
    ? ["test", "-p", "flickdash-core", "--offline", "raycast_import", "--", "--nocapture"]
    : ["test", "--offline", "raycast_import", "--", "--nocapture"];
  const result = spawnSync("cargo", args, {
    cwd: workspace.cwd,
    env: {
      ...process.env,
      CARGO_TARGET_DIR: target,
      FLICKDASH_RAYCAST_FIXTURES: FIXTURES,
      FLICKDASH_RAYCAST_REPORT_DIR: PAYLOADS,
      TMPDIR: WORK,
    },
    encoding: "utf8",
  });
  return {
    ok: result.status === 0,
    status: result.status,
    stdout: `${result.stdout ?? ""}${result.stderr ?? ""}`,
    target,
    wired: workspace.wired,
    copy: workspace.copy,
  };
}

let core = { ok: false, skipped: true, stdout: "" };
if (!flag("--skip-cargo")) {
  core = runCore();
}

check("core imports, rolls back and reports the fixtures", () => {
  if (core.skipped) throw new Error("skipped with --skip-cargo");
  const match = core.stdout.match(/test result: (ok|FAILED)\. (\d+) passed; (\d+) failed/);
  assert.ok(core.ok, `cargo test failed:\n${core.stdout.slice(-4000)}`);
  assert.ok(match, `no test result line:\n${core.stdout.slice(-2000)}`);
  assert.equal(match[3], "0", "a core test failed");
  assert.ok(Number(match[2]) >= 64, `expected at least 64 tests, got ${match[2]}`);
});

/* ------------------------------------------------------ 3. payloads from core */

function payload(name) {
  const path = join(PAYLOADS, name);
  if (!existsSync(path)) return null;
  return JSON.parse(readFileSync(path, "utf8"));
}

check("core wrote the previews and the reports of every scenario", () => {
  if (core.skipped) throw new Error("skipped with --skip-cargo");
  for (const name of [
    "preview-normal.json",
    "preview-personal.json",
    "report-normal.json",
    "report-repeat.json",
    "preview-conflict.json",
    "report-conflict-skip.json",
    "report-conflict-rename.json",
    "report-conflict-overwrite.json",
    "preview-partial.json",
    "report-partial.json",
    "report-rollback.json",
    "report-cancelled.json",
    "report-encrypted.json",
  ]) {
    assert.ok(payload(name) !== null, `core did not write ${name}`);
  }
});

check("the core payloads carry no password, body or target", () => {
  if (core.skipped) throw new Error("skipped with --skip-cargo");
  const names = [
    "preview-normal.json",
    "preview-personal.json",
    "report-normal.json",
    "report-repeat.json",
    "preview-conflict.json",
    "report-conflict-skip.json",
    "report-conflict-rename.json",
    "report-conflict-overwrite.json",
    "preview-partial.json",
    "report-partial.json",
    "report-rollback.json",
    "report-cancelled.json",
    "report-encrypted.json",
  ];
  for (const name of names) {
    const text = JSON.stringify(payload(name));
    for (const word of FORBIDDEN_WORDS) {
      assert.ok(!text.includes(word), `${name} leaked ${word}`);
    }
    // Neither a snippet body nor a link target is part of a preview or a report.
    assert.ok(!text.includes("example.com/docs"), `${name} leaked a link target`);
    assert.ok(!text.includes("你好"), `${name} leaked a snippet body`);
  }
});

check("the encrypted archive is refused even with the right password", () => {
  if (core.skipped) throw new Error("skipped with --skip-cargo");
  const message = payload("report-encrypted.json");
  assert.equal(typeof message, "string");
  assert.equal(message, "error.import.encrypted_unsupported");
  assert.ok(i18n.errorMessage(message).includes("加密归档"));
  assert.ok(!message.includes(FIXTURE_PASSPHRASE), "the password must not be echoed");
  assert.ok(!message.includes("wrong-password"));
});

check("a broken file keeps its reason and its bytes", () => {
  if (core.skipped) throw new Error("skipped with --skip-cargo");
  const broken = payload("error-broken.json");
  assert.equal(typeof broken, "string");
  assert.equal(broken, "error.import.invalid_json");
  assert.ok(i18n.errorMessage(broken).includes("JSON"));
  assert.ok(i18n.errorMessage(broken).includes("原文件未改动"));
  // Re-reading the fixture proves core left it exactly as it was.
  assert.deepEqual(originalBroken, readFixture("broken.json"));
  // Core names these payloads after the file stem, not the file name.
  for (const stem of ["empty", "binary", "no-records"]) {
    const reason = payload(`error-${stem}.json`);
    assert.equal(typeof reason, "string", `${stem} has no reason`);
    assert.ok(reason.length > 0, `${stem} has an empty reason`);
  }
});

check("the reports distinguish new, existing and refused records", () => {
  if (core.skipped) throw new Error("skipped with --skip-cargo");
  const normal = payload("report-normal.json");
  assert.equal(normal.committed, true);
  assert.equal(normal.created, 7);
  assert.equal(normal.skipped, 3);
  assert.equal(normal.failed, 0);
  const repeat = payload("report-repeat.json");
  assert.equal(repeat.created, 0, "a repeat import adds nothing");
  assert.equal(repeat.updated, 0);
  assert.equal(repeat.skipped, 10);
  const rollback = payload("report-rollback.json");
  assert.equal(rollback.committed, false);
  assert.equal(rollback.rolledBack, true);
  assert.ok(rollback.failed >= 1);
  assert.ok(rollback.entries.some((row) => row.reason === "模拟写入失败"));
  const cancelled = payload("report-cancelled.json");
  assert.equal(cancelled.committed, false);
  assert.equal(cancelled.created + cancelled.updated + cancelled.failed, 0);
  assert.equal(cancelled.skipped, 10);
  const overwrite = payload("report-conflict-overwrite.json");
  assert.equal(overwrite.updated, 3);
  assert.equal(overwrite.created, 0);
  const rename = payload("report-conflict-rename.json");
  assert.equal(rename.created, 3);
  assert.equal(rename.updated, 0);
  const skip = payload("report-conflict-skip.json");
  assert.equal(skip.skipped, 3);
  assert.equal(skip.created + skip.updated, 0);
});

/* ------------------------------------------------------------------ 4. view */

const mocks = { "../i18n/i18n": i18n, "../ipc": {} };
const view = loadTsx("./components/ImportView.tsx", mocks);
const { MigrationReview } = loadTsx("./components/Migration.tsx", mocks);
const { ImportView, canCommit, summarizePreview, reportRows, clampSelection } = view;

function renderView(overrides = {}) {
  const noop = () => {};
  return renderToStaticMarkup(
    createElement(ImportView, {
      sourceName: "raycast-snippets.json",
      preview: null,
      report: null,
      error: null,
      busy: false,
      encrypted: false,
      selected: ["snippets", "quicklinks", "aliases"],
      policy: "skip",
      passphraseState: "empty",
      selectedRow: 0,
      onPickFile: noop,
      onPreview: noop,
      onPassphraseChange: noop,
      onToggleCategory: noop,
      onPolicyChange: noop,
      onCommit: noop,
      onCancel: noop,
      onSelectRow: noop,
      onBack: noop,
      ...overrides,
    }),
  );
}

const textOf = (html) => html.replace(/<[^>]+>/g, "");

check("settings and onboarding review the actual Rust payload without side effects", () => {
  const preview = payload("preview-normal.json");
  const html = renderToStaticMarkup(createElement(MigrationReview, {
    preview, selected: ["snippets", "quicklinks"], toggle: () => assert.fail("render dispatched"),
  }));
  assert.equal(html.match(/checked=""/g)?.length, 2);
  assert.ok(html.includes(";sig") && html.includes("文档") && html.includes("未匹配 1"));
  for (const word of [...FORBIDDEN_WORDS, "你好", "example.com/docs"]) {
    assert.ok(!html.includes(word), "review exposed user content");
  }
});

check("RAYCFG3 review offers personal data, requires clipboard opt-in and points to the store", () => {
  const preview = payload("preview-personal.json");
  const selected = defaultCategories(preview);
  assert.ok(selected.includes("notes") && selected.includes("layouts"));
  assert.ok(!selected.includes("clipboard"));
  const html = renderToStaticMarkup(createElement(MigrationReview, {
    preview, selected, toggle: () => assert.fail("render dispatched"),
  }));
  for (const key of ["import.cat.clipboard.label", "import.cat.notes.label", "import.cat.layouts.label", "import.review.store"]) {
    assert.ok(html.includes(i18n.t(key)));
  }
  assert.ok(html.includes("Study") && html.includes("sample"));
  assert.ok(!html.includes("synthetic") && !html.includes("excluded"));
});

check("the view renders the real preview payload of core", () => {
  if (core.skipped) throw new Error("skipped with --skip-cargo");
  const preview = payload("preview-normal.json");
  const totals = summarizePreview(preview);
  assert.equal(totals.total, 10);
  assert.equal(totals.importable, 7);
  assert.equal(totals.pending, 1);
  assert.equal(totals.unsupported, 2);
  const html = renderView({ preview, sourceName: "/Users/tester/Downloads/normal.json" });
  const plain = textOf(html);
  assert.ok(plain.includes("共 10 条"), plain.slice(0, 400));
  assert.ok(plain.includes("可导入 7"), plain);
  assert.ok(plain.includes("待确认 1"), plain);
  assert.ok(plain.includes("待确认别名"), plain);
  assert.ok(plain.includes("zz"), plain, "the pending alias is listed");
  assert.ok(plain.includes("找不到名为「不存在的应用」的命令"), plain);
  assert.ok(html.includes("normal.json") && !html.includes("/Users/tester"), "no user path");
  assert.ok(canCommit({ preview, selected: ["snippets", "quicklinks", "aliases"] }));
  assert.ok(!canCommit({ preview, selected: [] }));
  // The identifiers are on screen, the content is not.
  assert.ok(plain.includes(";sig") && plain.includes("文档"));
  for (const word of [...FORBIDDEN_WORDS, "你好", "example.com/docs"]) {
    assert.ok(!plain.includes(word), `the view leaked ${word}`);
  }
  writeFileSync(join(WORK, "render-normal.html"), html);
});

check("the view renders the real report payloads of core", () => {
  if (core.skipped) throw new Error("skipped with --skip-cargo");
  for (const [name, expectation] of [
    ["report-normal.json", "新增 7 · 覆盖 0 · 跳过 3 · 失败 0"],
    ["report-repeat.json", "新增 0 · 覆盖 0 · 跳过 10 · 失败 0"],
    ["report-conflict-overwrite.json", "新增 0 · 覆盖 3 · 跳过 0 · 失败 0"],
    ["report-conflict-rename.json", "新增 3 · 覆盖 0 · 跳过 0 · 失败 0"],
  ]) {
    const report = payload(name);
    const plain = textOf(renderView({ report }));
    assert.ok(plain.includes(expectation), `${name}: ${plain.slice(0, 300)}`);
    assert.ok(!plain.includes("回滚"), `${name} claims a rollback it did not do`);
    assert.ok(reportRows(report).length === report.entries.length);
  }
});

check("the view tells a rolled-back import apart from a broken rollback", () => {
  if (core.skipped) throw new Error("skipped with --skip-cargo");
  const rollback = payload("report-rollback.json");
  const plain = textOf(renderView({ report: rollback }));
  assert.ok(plain.includes("导入失败，已回滚：本机数据与导入前一致"), plain.slice(0, 400));
  assert.ok(plain.includes("模拟写入失败"));
  const cancelled = payload("report-cancelled.json");
  assert.ok(textOf(renderView({ report: cancelled })).includes("已跳过"));
});

check("the view refuses the archive with the reason core gave", () => {
  if (core.skipped) throw new Error("skipped with --skip-cargo");
  const reason = i18n.errorMessage(payload("report-encrypted.json"));
  const html = renderView({ encrypted: true, error: reason, sourceName: "settings.rayconfig" });
  const plain = textOf(html);
  assert.ok(plain.includes("无法识别此加密归档"), plain.slice(0, 400));
  assert.ok(plain.includes("单独导出的 JSON 文件"), plain);
  assert.ok(plain.includes(reason), "the core error is localized");
  assert.ok(!plain.includes(FIXTURE_PASSPHRASE), "the password must not appear");
  assert.ok(!canCommit({ encrypted: true, preview: null, selected: ["snippets"] }));
  // A passphrase does not change the answer, so the field stays optional.
  const withPassword = renderView({
    encrypted: true,
    error: reason,
    passphraseState: "entered",
  });
  assert.ok(!withPassword.includes(FIXTURE_PASSPHRASE));
  writeFileSync(join(WORK, "render-encrypted.html"), html);
});

check("the view shows the partial mapping with its caveats", () => {
  if (core.skipped) throw new Error("skipped with --skip-cargo");
  const preview = payload("preview-partial.json");
  const html = renderView({ preview, sourceName: "partial.json" });
  const plain = textOf(html);
  assert.ok(plain.includes("部分支持"), plain.slice(0, 400));
  assert.ok(plain.includes("占位符"), plain);
  assert.ok(plain.includes("标签 2 个未导入"), plain);
  assert.ok(plain.includes("打开方式「Visual Studio Code」被忽略"), plain);
  assert.ok(plain.includes("不支持"), plain);
  assert.ok(!plain.includes("abc123") && !plain.includes("hunter2"), plain);
  writeFileSync(join(WORK, "render-partial.html"), html);
});

check("the password field never holds a value in the markup", () => {
  for (const state of ["empty", "entered", "refused"]) {
    const html = renderView({ encrypted: true, passphraseState: state });
    const field = html.match(/<input[^>]*type="password"[^>]*>/);
    assert.ok(field, `no password field in state ${state}`);
    assert.ok(!/value=/.test(field[0]), field[0]);
    assert.ok(!/defaultValue/.test(field[0]), field[0]);
    assert.ok(/autocomplete="off"/i.test(field[0]), field[0]);
    assert.ok(!html.includes(FIXTURE_PASSPHRASE));
  }
});

check("the conflict policies are offered and the default is skip", () => {
  if (core.skipped) throw new Error("skipped with --skip-cargo");
  const preview = payload("preview-conflict.json");
  for (const policy of ["skip", "rename", "overwrite"]) {
    const html = renderView({ preview, policy });
    assert.ok(html.includes(`aria-label`) || html.includes("segment"), "the policy switch renders");
    assert.ok(html.includes(policy === "skip" ? "保留本机已有的记录" : policy === "rename" ? "用一个未占用的名称导入" : "替换本机已有的记录"), policy);
  }
  assert.equal(view.conflictPolicyOf(undefined), "skip");
  assert.equal(view.conflictPolicyOf("merge"), "skip");
  assert.equal(clampSelection(99, 3), 2);
});

/* ------------------------------------------------------------------- report */

const failed = checks.filter((entry) => !entry.ok);
const summary = {
  fixtures: FIXTURES,
  work: WORK,
  cargo: {
    skipped: Boolean(core.skipped),
    ok: Boolean(core.ok),
    target: core.target ?? null,
    /** False while `crates/core/src/lib.rs` still needs the `pub mod` line. */
    wired: Boolean(core.wired),
    copy: core.copy ?? null,
  },
  checks: checks.length,
  failed: failed.length,
};
writeFileSync(join(WORK, "summary.json"), JSON.stringify(summary, null, 2));

if (flag("--json")) {
  process.stdout.write(`${JSON.stringify({ summary, checks }, null, 2)}\n`);
} else {
  for (const entry of checks) {
    const mark = entry.ok ? "ok  " : "FAIL";
    process.stdout.write(`${mark} ${entry.name} (${entry.ms} ms)\n`);
    if (!entry.ok) process.stdout.write(`     ${entry.error}\n`);
  }
  process.stdout.write(
    `\n${checks.length - failed.length}/${checks.length} 项通过 · 夹具 ${FIXTURES} · 产物 ${WORK}\n`,
  );
}

process.exit(failed.length === 0 ? 0 : 1);
