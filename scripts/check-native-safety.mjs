#!/usr/bin/env node
// Guardrails for native code that can take down the whole launcher.
import { readFileSync, readdirSync } from "node:fs";
import { join } from "node:path";

const problems = [];
const hostDir = "src-tauri/src";

function read(path) {
  return readFileSync(path, "utf8");
}

function stripComments(source) {
  return source.replace(/\/\*[\s\S]*?\*\//g, "").replace(/\/\/[^\n]*/g, "");
}

const cargo = read("src-tauri/Cargo.toml");
const release = cargo.match(/\[profile\.release\]([\s\S]*?)(?:\n\[|$)/)?.[1] ?? "";
if (/^\s*panic\s*=\s*"abort"\s*$/m.test(release)) {
  problems.push("src-tauri/Cargo.toml: release profile must not use panic = \"abort\"");
}
if (!/^\s*panic\s*=\s*"unwind"\s*$/m.test(release)) {
  problems.push("src-tauri/Cargo.toml: release profile must pin panic = \"unwind\"");
}

const launcher = read(join(hostDir, "color_picker.rs"));
const launcherCode = stripComments(launcher);
if (/\bunsafe\s*(?:\{|fn\b|extern\b|impl\b)/.test(launcherCode)) {
  problems.push("src-tauri/src/color_picker.rs: the launcher side must not contain unsafe code");
}
if (!/\.arg\(HELPER_ARG\)/.test(launcherCode) || !/current_exe\(\)/.test(launcherCode)) {
  problems.push("src-tauri/src/color_picker.rs: the color picker must run in the helper process");
}
if (/\b(?:Session::start|Overlay::show)\b/.test(launcherCode)) {
  problems.push("src-tauri/src/color_picker.rs: native capture and overlay belong in color_picker_helper.rs");
}

const helper = read(join(hostDir, "color_picker_helper.rs"));
const helperCode = stripComments(helper);
if (!/catch_unwind/.test(helperCode)) {
  problems.push("src-tauri/src/color_picker_helper.rs: helper worker must catch panics");
}
if (
  !/\bscreen_overlay::show\b/.test(helperCode) ||
  !/\bSession::start\b/.test(helperCode)
) {
  problems.push("src-tauri/src/color_picker_helper.rs: helper must own capture and overlay");
}

const lib = read(join(hostDir, "lib.rs"));
const helperEntry = lib.indexOf("color_picker_helper::run_if_requested()");
const wsearchHelperEntry = lib.indexOf("file_contents::run_windows_search_helper_if_requested()");
const pdfHelperEntry = lib.indexOf("file_text::run_pdf_text_helper_if_requested()");
const ocrHelperEntry = lib.indexOf("screenshot_ocr::run_ocr_helper_if_requested()");
const thumbnailHelperEntry = lib.indexOf("thumbnails::run_thumbnail_helper_if_requested()");
const tauriStart = lib.indexOf("tauri::generate_context!");
if (helperEntry < 0 || tauriStart < 0 || helperEntry > tauriStart) {
  problems.push("src-tauri/src/lib.rs: helper mode must exit before Tauri starts");
}
if (wsearchHelperEntry < 0 || wsearchHelperEntry > tauriStart) {
  problems.push("src-tauri/src/lib.rs: Windows search helper must exit before Tauri starts");
}
if (pdfHelperEntry < 0 || pdfHelperEntry > tauriStart) {
  problems.push("src-tauri/src/lib.rs: PDF text helper must exit before Tauri starts");
}
if (ocrHelperEntry < 0 || ocrHelperEntry > tauriStart) {
  problems.push("src-tauri/src/lib.rs: OCR helper must exit before Tauri starts");
}
if (thumbnailHelperEntry < 0 || thumbnailHelperEntry > tauriStart) {
  problems.push("src-tauri/src/lib.rs: thumbnail helper must exit before Tauri starts");
}
if (!lib.includes("shutdown_pdf_text_helper()")) {
  problems.push("src-tauri/src/lib.rs: PDF text helper must be stopped on exit");
}
if (!lib.includes("shutdown_ocr_helper()")) {
  problems.push("src-tauri/src/lib.rs: OCR helper must be stopped on exit");
}
if (!lib.includes("shutdown_thumbnail_helper()")) {
  problems.push("src-tauri/src/lib.rs: thumbnail helper must be stopped on exit");
}

const contentIndex = stripComments(read(join(hostDir, "file_content_index.rs")));
if (/\bextract_pdf_text\s*\(/.test(contentIndex)) {
  problems.push(
    "src-tauri/src/file_content_index.rs: PDF extraction must use isolated PdfTextSession, not in-process PDFKit",
  );
}

const fileText = stripComments(read("src-tauri/crates/platform/src/file_text.rs"));
if (/\bpub\s+fn\s+extract_pdf_text\b/.test(fileText)) {
  problems.push(
    "src-tauri/crates/platform/src/file_text.rs: in-process PDFKit extraction must stay private to the helper",
  );
}
if (
  !/PDF_TEXT_HELPER_ARG/.test(fileText) ||
  !/current_exe\(\)/.test(fileText) ||
  !/catch_unwind/.test(fileText)
) {
  problems.push(
    "src-tauri/crates/platform/src/file_text.rs: PDF text helper must spawn current_exe() with catch_unwind",
  );
}

const screenshotOcr = stripComments(read("src-tauri/crates/platform/src/screenshot_ocr.rs"));
if (/#\[link\(name\s*=\s*"(?:Vision|CoreML)"/.test(screenshotOcr)) {
  problems.push(
    "src-tauri/crates/platform/src/screenshot_ocr.rs: load Vision/CoreML lazily inside the OCR helper, not at main binary link time",
  );
}
if (
  !/OCR_HELPER_ARG/.test(screenshotOcr) ||
  !/current_exe\(\)/.test(screenshotOcr) ||
  !/catch_unwind/.test(screenshotOcr)
) {
  problems.push(
    "src-tauri/crates/platform/src/screenshot_ocr.rs: OCR helper must spawn current_exe() with catch_unwind",
  );
}

const thumbnails = stripComments(read("src-tauri/crates/platform/src/thumbnails.rs"));
if (
  !/THUMBNAIL_HELPER_ARG/.test(thumbnails) ||
  !/current_exe\(\)/.test(thumbnails) ||
  !/catch_unwind/.test(thumbnails)
) {
  problems.push(
    "src-tauri/crates/platform/src/thumbnails.rs: thumbnail helper must spawn current_exe() with catch_unwind",
  );
}

const hostUnsafeAllowlist = new Set(["lib.rs", "high_refresh.rs", "webview_suspend.rs"]);
for (const path of readdirSync(hostDir, { recursive: true })) {
  if (!path.endsWith(".rs")) continue;
  const name = path.split("/").pop();
  if (hostUnsafeAllowlist.has(name)) continue;
  const source = stripComments(read(join(hostDir, path)));
  if (/\bunsafe\s*(?:\{|fn\b|extern\b|impl\b)/.test(source)) {
    problems.push(
      `${join(hostDir, path)}: new unsafe code in the main process; isolate it or review the allowlist`,
    );
  }
}

if (problems.length) {
  console.error("[check:native-safety] FAIL");
  for (const problem of problems) console.error(" - " + problem);
  process.exit(1);
}
console.log("[check:native-safety] OK · helper isolation, unwind profile, host unsafe allowlist");
