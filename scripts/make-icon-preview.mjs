// Regenerate docs/design/ICON_PREVIEW.png from the live Artwork / ActionIcon components.
// Usage: node scripts/make-icon-preview.mjs
// Needs a local Chrome/Chromium; override with CHROME_BIN. Uses sips to downscale on macOS.
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { execFileSync } from "node:child_process";
import { createRequire } from "node:module";

const root = path.resolve(import.meta.dirname, "..");
const require = createRequire(path.join(root, "package.json"));
const ts = require("typescript");
const React = require("react");
const jsxRuntime = require("react/jsx-runtime");
const { renderToStaticMarkup } = require("react-dom/server");
const lucide = require("lucide-react");

function loadTsx(file, extra) {
  const source = fs.readFileSync(path.join(root, file), "utf8");
  const out = ts.transpileModule(source, {
    compilerOptions: {
      jsx: ts.JsxEmit.ReactJSX,
      module: ts.ModuleKind.CommonJS,
      target: ts.ScriptTarget.ES2022,
      esModuleInterop: true,
    },
    fileName: file,
  });
  const mod = { exports: {} };
  new Function("require", "module", "exports", out.outputText)(
    (id) => {
      if (id === "react") return React;
      if (id === "react/jsx-runtime") return jsxRuntime;
      if (id === "lucide-react") return lucide;
      if (extra && Object.hasOwn(extra, id)) return extra[id];
      throw new Error("unexpected require: " + id);
    },
    mod,
    mod.exports,
  );
  return mod.exports;
}

const { Artwork } = loadTsx("src/components/icons/Artwork.tsx");
const { ActionIcon } = loadTsx("src/components/icons/ActionIcon.tsx");

const feature = ["clipboard", "files", "file-contents", "screenshots", "quicklinks", "snippets", "notes", "create-note", "search-notes", "daily-note", "search-windows", "workspaces", "bookmarks", "browser", "install-browser-extension", "packages", "plugins", "store", "emoji", "apple-shortcuts", "powertoys", "calculator", "monitor", "kill-process"];
const system = ["general", "shortcuts", "privacy", "advanced", "about", "import", "aliases", "apps", "rescan", "clear-history", "quit", "lock-screen", "sleep", "restart", "shut-down", "log-out", "screensaver", "toggle-appearance", "empty-trash", "uninstall", "generic"];
const layout = ["window.left-half", "window.right-half", "window.top-half", "window.bottom-half", "window.top-left-quarter", "window.top-right-quarter", "window.bottom-left-quarter", "window.bottom-right-quarter", "window.left-third", "window.center-third", "window.right-third", "window.first-two-thirds", "window.last-two-thirds", "window.maximize", "window.almost-maximize", "window.maximize-height", "window.center", "window.larger", "window.smaller", "window.restore", "window.next-screen", "window.previous-screen"];
const actions = ["open", "reveal", "preview", "external", "edit", "copy", "duplicate", "paste", "link", "remove", "clear", "pin", "add", "create", "favorite", "restore", "run", "settings"];

const h = React.createElement;
const art = (name, size) => h(Artwork, { name, size });
const cell = (key, node) => h("div", { className: "cell", key }, node);

const tree = h(
  "div",
  null,
  h("section", { className: "light" }, feature.map((name) => cell(name, art(name, 84)))),
  h("section", { className: "dark" }, system.map((name) => cell(name, art(name, 84)))),
  h("section", { className: "light" }, layout.map((layoutId) => cell(layoutId, h(Artwork, { name: "layout", size: 96, layoutId })))),
  h("section", { className: "dark actions" }, actions.map((name) => cell(name, h(ActionIcon, { name })))),
);

const css = [
  "* { box-sizing: border-box; }",
  "html, body { margin: 0; padding: 0; }",
  "section { display: grid; grid-template-columns: repeat(12, 1fr); gap: 16px 6px; padding: 18px 22px; }",
  "section.light { background: #f4f4f5; }",
  "section.dark { background: #1b1b1e; }",
  "section.actions { padding-top: 12px; padding-bottom: 22px; }",
  ".cell { display: flex; align-items: center; justify-content: center; height: 104px; line-height: 0; }",
  "section.actions .cell { height: 44px; }",
  "section.actions .cell svg { width: 24px; height: 24px; color: #d4d4d8; opacity: .8; }",
].join("\n");

const outDir = path.join(root, "src-tauri/target/app-icons/preview");
fs.mkdirSync(outDir, { recursive: true });
const htmlPath = path.join(outDir, "preview.html");
fs.writeFileSync(htmlPath, '<!doctype html><meta charset="utf-8"><style>' + css + "</style>" + renderToStaticMarkup(tree));

const actionRows = Math.ceil(actions.length / 12);
const rows = 3 * (104 * 2 + 16 + 36) + 12 + actionRows * 44 + (actionRows - 1) * 16 + 22;
const width = 1760;
const height = rows;
const chrome = process.env.CHROME_BIN || "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome";
const raw = path.join(outDir, "preview@2x.png");
execFileSync(chrome, [
  "--headless=new",
  "--disable-gpu",
  "--hide-scrollbars",
  "--user-data-dir=" + path.join(outDir, "chrome-profile"),
  "--force-device-scale-factor=2",
  "--window-size=" + width + "," + height,
  "--screenshot=" + raw,
  "file://" + htmlPath,
], { stdio: "ignore" });

const target = path.join(root, "docs/design/ICON_PREVIEW.png");
if (os.platform() === "darwin") {
  execFileSync("sips", ["--resampleWidth", String(width), raw, "--out", target], { stdio: "ignore" });
} else {
  fs.copyFileSync(raw, target);
}
console.log("wrote", path.relative(root, target), width + "x" + height, "from", feature.length + system.length + layout.length + actions.length, "icons");
