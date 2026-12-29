#!/usr/bin/env node
// A narrow regression check for direct waits in synchronous commands. Indirect
// calls and per-platform behavior still need review and native testing.
import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";
import { join } from "node:path";

const expensive = /(?:\.(?:wait|try_wait|wait_with_output|status|output)\s*\(|\b(?:sleep|read_dir|scan_applications_with_options|list_applications|scan_authorized_dirs|list_windows)\s*\(|\bureq::)/;
const windowWorkers = new Set(["settings_open", "note_open", "preview_open"]);
const workers = new Set([
  ...windowWorkers,
  "search", "commands_list", "command_details", "activate", "file_search",
  "file_roots_add_canonical", "file_roots_remove", "file_preview_text", "file_preview_image",
  "file_preview_document", "clip_history", "clip_restore_and_paste",
  "clip_image_preview", "clip_privacy_set", "clip_apply_retention", "window_layout_apply",
  "window_open_accessibility_settings", "uninstall_list", "uninstall_run", "process_list",
  "plugin_preferences", "store_install_remote", "store_verify_and_install_local",
]);
function check(source, required = new Set()) {
  const problems = [];
  const pattern = /^#\[tauri::command(?:\([^\n]*\))?\]\s*(?:#\[[^\n]*\]\s*)*(?:pub(?:\(crate\))?\s+)?(async\s+)?fn\s+(\w+)\b[^]*?^\}/gm;
  for (const [body, asyncFlag, name] of source.matchAll(pattern)) {
    const mustBeAsync = required.delete(name);
    if (asyncFlag) {
      if (windowWorkers.has(name) && !/\bspawn_blocking\s*\(/.test(body)) {
        problems.push(name + " must create its WebView from a worker");
      }
      continue;
    }
    const wait = body.replace(/\/\/[^\n]*/g, "").match(expensive);
    if (mustBeAsync || wait) problems.push(name + " needs a background worker" + (wait ? " (" + wait[0] + ")" : ""));
  }
  return problems;
}
const sample = "#[tauri::command]\npub fn slow() {\n child.wait();\n}";
assert.equal(check(sample).length, 1);
assert.equal(check(sample.replace("pub fn", "pub async fn")).length, 0);
assert.equal(check(sample.replace("child.wait()", "list_applications()")).length, 1);
assert.equal(check("#[tauri::command]\npub async fn settings_open() {\n  build_window();\n}").length, 1);
assert.equal(check("#[tauri::command]\npub async fn settings_open() {\n  spawn_blocking(build_window);\n}").length, 0);

const dir = "src-tauri/src";
const problems = [];
for (const path of readdirSync(dir, { recursive: true })) {
  if (!path.endsWith(".rs")) continue;
  const source = readFileSync(join(dir, path), "utf8");
  for (const issue of check(source, workers)) problems.push(path + " " + issue);
  for (const [, name, body] of source.matchAll(/^fn (activate_inner|dispatch_command_hotkey)\b([^]*?)^\}/gm)) {
    if (expensive.test(body.replace(/\/\/[^\n]*/g, ""))) problems.push(path + " " + name + " waits for external work");
  }
}
for (const name of workers) problems.push("Missing async command " + name);
if (problems.length) {
  console.error(problems.join("\n"));
  process.exitCode = 1;
} else {
  console.log("Synchronous command and activation checks passed.");
}
