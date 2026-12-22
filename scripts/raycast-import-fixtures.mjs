#!/usr/bin/env node
/**
 * Generates the synthetic Raycast export fixtures the import is checked with.
 *
 * Everything here is invented: no fixture was exported from a real Raycast
 * install, no path below is read from the user's machine and no network is
 * touched. The passwords and bodies are placeholders chosen to be easy to grep
 * for, so a leak into a log, a report or the database is caught by a test.
 *
 * The files mirror the shapes `flickdash_core::raycast_import::parse_export`
 * accepts:
 *
 *   normal.json          all three categories, one refused record each
 *   conflict-seed.json   what the user already has
 *   conflict.json        the same keys with other content
 *   partial.json         placeholders, tags, `openWith`, unsupported targets
 *   broken.json          truncated JSON
 *   empty.json           whitespace only
 *   binary.dat           bytes that are not text
 *   no-records.json      valid JSON with no recognizable record
 *   settings.rayconfig   the encrypted archive, recognized and refused
 *
 * Usage:
 *   node scripts/raycast-import-fixtures.mjs [--out <dir>] [--json]
 *
 * The default output directory is
 * `src-tauri/target/batch1-20261221/agentD/fixtures`, which is outside the
 * tree Git tracks. Nothing is ever deleted: an existing file is overwritten one
 * path at a time.
 */

import { mkdirSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const repoRoot = resolve(dirname(fileURLToPath(import.meta.url)), "..");

/** The synthetic password of the archive fixture. Never a real one. */
export const FIXTURE_PASSPHRASE = "/passphrase";

/** The words a fixture payload must never contain, see the leak test in core. */
export const FORBIDDEN_WORDS = [FIXTURE_PASSPHRASE, "hunter2", "token=abc123", "intranet"];

export const DEFAULT_FIXTURE_DIR = resolve(
  repoRoot,
  "src-tauri/target/batch1-20261221/agentD/fixtures",
);

/** The command names the alias fixtures may point at, matching the core test. */
export const KNOWN_COMMANDS = ["GitHub Desktop", "Safari", "Visual Studio Code"];

/**
 * The normal export: three categories, and in each one a record that has to be
 * refused instead of guessed at.
 */
function normal() {
  return {
    snippets: [
      {
        name: "签名",
        keyword: ";sig",
        text: "你好，{clipboard}世界\n今天 {date} {time} {uuid}",
      },
      {
        name: "光标",
        keyword: ";cur",
        text: "邮件正文{cursor}此致",
      },
      {
        name: "大小写",
        keyword: ";case",
        text: "{upper:{clipboard}}",
      },
      // Refused: a trigger may not contain a space.
      { name: "空格触发词", keyword: "a b", text: "内容" },
    ],
    quicklinks: [
      { name: "文档", link: "https://example.com/docs" },
      { name: "搜索", url: "https://example.com/search?q=1", openWith: "Safari", tags: ["work"] },
      // Refused: `file:` is not a protocol Flickdash opens.
      { name: "本地文件", link: "file:///etc/passwd" },
    ],
    aliases: {
      gh: "GitHub Desktop",
      vs: "Visual Studio Code",
      // Pending: no command of that name exists.
      zz: "不存在的应用",
    },
  };
}

/** What the user already has, before the conflicting file arrives. */
function conflictSeed() {
  return {
    snippets: [{ name: "旧签名", keyword: ";sig", text: "旧内容 password=hunter2" }],
    quicklinks: [{ name: "文档", link: "https://old.example.com/docs" }],
    aliases: { gh: "Safari" },
  };
}

/** The same keys as the seed, with other content. */
function conflict() {
  return {
    // The keys are spelled exactly as in the seed, so the collision is on the
    // key and not on a different spelling of it: the *content* is what differs.
    snippets: [{ name: "新签名", keyword: ";sig", text: "新内容" }],
    quicklinks: [{ name: "文档", link: "https://new.example.com/docs" }],
    aliases: { gh: "GitHub Desktop" },
  };
}

/** Records that import with a caveat, and records that cannot import at all. */
/** Records that import with a caveat, and records that cannot import at all. */
function partial() {
  return {
    snippets: [
      // `{date format=…}` keeps the value and loses the format argument.
      { name: "带格式日期", keyword: ";d", text: '今天 {date format="yyyy-MM-dd"}' },
      // An unknown placeholder stays in the body verbatim.
      {
        name: "带参数",
        keyword: ";arg",
        text: '给 {argument name="who"} 的 {clipboard}',
      },
      // Refused: no trigger and no name to show.
      { text: "只有正文" },
      // Refused: a trigger longer than the model allows.
      { name: "超长触发词", keyword: `;${"k".repeat(64)}`, text: "内容" },
    ],
    quicklinks: [
      // Imports, with the target placeholder, `openWith` and the tags reported
      // as things that do not survive the mapping.
      {
        name: "带占位符",
        link: "https://example.com/search?q={query}",
        openWith: "Visual Studio Code",
        tags: ["dev", "daily"],
      },
      // Refused: `file:` is not a protocol Flickdash opens.
      { name: "本地文件", link: "file:///etc/passwd" },
      // Refused: a credential in the authority would leak into the list.
      { name: "内网面板", link: "https://user:synthetic-credential@intranet.example.com/dashboard" },
    ],
  };
}

/** The bytes of the encrypted archive fixture. */
function encryptedArchive() {
  const header = Buffer.from("RAYCONFIG-v3", "utf8");
  // A NUL byte inside the first 512 bytes is what marks a file as binary.
  const salt = Buffer.from([0x00, 0x01, 0x02, 0x03, 0xff, 0xfe, 0xfd, 0xfc]);
  const body = Buffer.alloc(256);
  for (let index = 0; index < body.length; index += 1) {
    // Deterministic filler: the archive is never decrypted by anything here.
    body[index] = (index * 37 + 11) % 251;
  }
  return Buffer.concat([header, salt, body]);
}

/** The fixtures, as `name → bytes`. */
export function fixtureFiles() {
  const text = (value) => Buffer.from(`${JSON.stringify(value, null, 2)}\n`, "utf8");
  return new Map([
    ["normal.json", text(normal())],
    ["conflict-seed.json", text(conflictSeed())],
    ["conflict.json", text(conflict())],
    ["partial.json", text(partial())],
    ["broken.json", Buffer.from('{"snippets":[{"name":"a","text":"b"},]', "utf8")],
    ["empty.json", Buffer.from("   \n\t \n", "utf8")],
    ["binary.dat", Buffer.from([0xff, 0xfe, 0xfd, 0x80])],
    ["no-records.json", text({ version: 1, exportedAt: "2026-12-21" })],
    ["settings.rayconfig", encryptedArchive()],
  ]);
}

/**
 * Writes the fixtures into `directory`, creating it when needed.
 *
 * Returns the paths that were written. Files are written one at a time; nothing
 * is removed, so a previous run's leftovers stay put.
 */
export function writeFixtures(directory = DEFAULT_FIXTURE_DIR) {
  mkdirSync(directory, { recursive: true });
  const written = [];
  for (const [name, bytes] of fixtureFiles()) {
    const path = join(directory, name);
    writeFileSync(path, bytes);
    written.push(path);
  }
  return written;
}

function main() {
  const argv = process.argv.slice(2);
  const index = argv.indexOf("--out");
  const directory = index !== -1 && argv[index + 1] ? resolve(process.cwd(), argv[index + 1]) : DEFAULT_FIXTURE_DIR;
  const written = writeFixtures(directory);
  if (argv.includes("--json")) {
    process.stdout.write(`${JSON.stringify({ directory, files: written }, null, 2)}\n`);
    return;
  }
  process.stdout.write(`生成 ${written.length} 个合成夹具 → ${directory}\n`);
  for (const path of written) {
    process.stdout.write(`  ${path}\n`);
  }
  process.stdout.write("全部为合成数据，不含真实 Raycast 导出、真实剪贴板或真实密码。\n");
}

const invoked = process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url);
if (invoked) main();
