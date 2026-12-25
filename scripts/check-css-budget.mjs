#!/usr/bin/env node
import { readFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const MAX_CSS_LINES = 350;
const __dirname = path.dirname(fileURLToPath(import.meta.url));
const cssPath = path.resolve(__dirname, "../src/styles.css");

const content = readFileSync(cssPath, "utf8");
const lines = content === "" ? 0 : content.replace(/\n$/, "").split("\n").length;

if (lines > MAX_CSS_LINES) {
  console.error(
    `[check:css] FAIL · src/styles.css has ${lines} lines (budget <= ${MAX_CSS_LINES})`,
  );
  process.exit(1);
}

console.log(`[check:css] OK · src/styles.css (${lines}/${MAX_CSS_LINES} lines)`);
