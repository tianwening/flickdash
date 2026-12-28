#!/usr/bin/env node
// Native WKWebView scroll benchmark for the virtualized long lists.
//
// macOS only. It loads an isolated production build with a synthetic Tauri
// IPC fixture, drives a real borderless WKWebView with synthetic pixel wheel
// ticks, and reports frame intervals, empty frames and mounted row bounds.
//
// Usage:
//   node scripts/scroll-perf.mjs [build-dir=dist]
//     [--views=all|emoji,home,files,...] [--scenario=wheel|all|drag]
//     [--rate=60|120] [--unlock-120] [--screen=auto|0|1]
//     [--report=path.json] [--no-activate]
//
// `--rate=120 --unlock-120` opts the test host out of WebKit's near-60fps
// page-update preference and picks the highest-refresh display (the built-in
// ProMotion panel on this Mac). That preference is a benchmark switch only;
// the shipped app does not use it. Without it WKWebView stays near 60 fps.
import { spawn, spawnSync } from "node:child_process";
import { existsSync, mkdirSync, statSync, writeFileSync } from "node:fs";
import { readFile } from "node:fs/promises";
import { createServer } from "node:http";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const allViews = [
  "home",
  "files",
  "emoji",
  "bookmarks",
  "browser",
  "search-windows",
  "workspaces",
  "file-contents",
  "screenshots",
];
const options = {
  buildDir: "dist",
  views: allViews,
  scenario: "wheel",
  rate: 120,
  unlock: false,
  screen: "auto",
  report: "",
  activate: true,
};
for (const arg of process.argv.slice(2)) {
  if (!arg.startsWith("--")) {
    options.buildDir = arg;
    continue;
  }
  const [flag, value] = arg.slice(2).split("=", 2);
  if (flag === "views") {
    options.views = value === "all" || !value ? allViews : value.split(",").filter(Boolean);
  } else if (flag === "scenario") {
    options.scenario = value || "wheel";
  } else if (flag === "rate") {
    options.rate = Number(value);
  } else if (flag === "unlock-120") {
    options.unlock = true;
  } else if (flag === "screen") {
    options.screen = value || "auto";
  } else if (flag === "report") {
    options.report = value || "";
  } else if (flag === "no-activate") {
    options.activate = false;
  } else {
    console.error("unknown option: " + arg);
    process.exit(2);
  }
}
if (![60, 120].includes(options.rate)) {
  console.error("--rate must be 60 or 120");
  process.exit(2);
}
if (!["wheel", "drag", "all"].includes(options.scenario)) {
  console.error("--scenario must be wheel, drag or all");
  process.exit(2);
}
for (const view of options.views) {
  if (!allViews.includes(view)) {
    console.error("unknown view: " + view);
    process.exit(2);
  }
}

const scratch = path.join(root, ".tmp-ui-preview");
mkdirSync(scratch, { recursive: true });
const binary = path.join(scratch, "scroll-perf-wk");
const swiftSource = path.join(root, "scripts/scroll-perf/wk-scroll.swift");
if (!existsSync(binary) || statSync(swiftSource).mtimeMs > statSync(binary).mtimeMs) {
  console.error("compiling WKWebView scroll host…");
  const compile = spawnSync(
    "swiftc",
    ["-O", swiftSource, "-o", binary],
    { cwd: root, encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] },
  );
  if (compile.status !== 0) {
    console.error(compile.stderr || compile.stdout);
    process.exit(1);
  }
}

const dist = path.resolve(root, options.buildDir);
const mime = {
  ".html": "text/html; charset=utf-8",
  ".js": "text/javascript; charset=utf-8",
  ".css": "text/css; charset=utf-8",
  ".json": "application/json; charset=utf-8",
  ".svg": "image/svg+xml",
  ".png": "image/png",
  ".woff2": "font/woff2",
};
const server = createServer(async (request, response) => {
  let pathname = decodeURIComponent(new URL(request.url, "http://localhost").pathname);
  if (pathname === "/") pathname = "/index.html";
  const file = path.resolve(dist, "." + pathname);
  if (!file.startsWith(dist + path.sep)) {
    response.writeHead(403);
    response.end();
    return;
  }
  try {
    const body = await readFile(file);
    response.writeHead(200, { "content-type": mime[path.extname(file)] || "application/octet-stream" });
    response.end(body);
  } catch {
    response.writeHead(404);
    response.end();
  }
});
await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
const url = `http://127.0.0.1:${server.address().port}/`;
const baseArgs = [
  url,
  path.join(root, "scripts/scroll-perf/fixture.js"),
  path.join(root, "scripts/scroll-perf/probe.js"),
];
const runs = [];
const failures = [];
const peakLimit = (view) => (view === "emoji" ? 420 : 160);
const reportFailure = (message) => {
  failures.push(message);
  console.error("FAIL: " + message);
};
function runHost(hostArgs) {
  return new Promise((resolve) => {
    const child = spawn(binary, hostArgs, { cwd: root, env: process.env });
    let stdout = "";
    let stderr = "";
    child.stdout.on("data", (chunk) => { stdout += chunk; });
    child.stderr.on("data", (chunk) => { stderr += chunk; });
    const timer = setTimeout(() => child.kill("SIGKILL"), 45000);
    child.on("close", (status, signal) => {
      clearTimeout(timer);
      resolve({ status, signal, stdout, stderr });
    });
  });
}

console.error(`rate=${options.rate} unlock120=${options.unlock} scenario=${options.scenario} views=${options.views.join(",")}`);
for (const view of options.views) {
  const started = Date.now();
  const child = await runHost([
    ...baseArgs,
    view,
    options.scenario,
    String(options.rate),
    options.screen,
    options.unlock ? "1" : "0",
    options.activate ? "1" : "0",
  ]);
  let parsed = null;
  try {
    const line = (child.stdout || "").trim().split("\n").filter((entry) => entry.startsWith("{")).at(-1);
    if (line) parsed = JSON.parse(line);
  } catch (error) {
    reportFailure(`${view}: cannot parse output: ${error.message}`);
  }
  if (!parsed) {
    reportFailure(`${view}: host exited ${child.status} ${(child.stderr || "").trim().slice(0, 400)}`);
    continue;
  }
  if (child.status !== 0) {
    reportFailure(`${view}: host exited ${child.status}`);
  }
  if (options.rate === 120 && options.unlock && parsed.displayHz < 120) {
    reportFailure(`${view}: display is ${parsed.displayHz}Hz, cannot measure 120Hz`);
  }
  if (parsed.limit <= 0) reportFailure(`${view}: scroll container has no range`);
  for (const result of parsed.results || []) {
    const kind = result.kind || "wheel";
    const direction = result.direction !== undefined ? (result.direction > 0 ? "down" : "up") : "";
    const record = {
      view,
      kind,
      direction,
      ...result,
      displayHz: parsed.displayHz,
      rate: parsed.rate,
      openMs: parsed.openMs,
      resting: parsed.resting,
    };
    runs.push(record);
    console.log(
      [
        view.padEnd(15),
        (kind + (direction ? ":" + direction : "")).padEnd(10),
        `blank=${result.blanks}`,
        `peak=${result.peak}`,
        `p50=${result.p50}`,
        `p95=${result.p95}`,
        `p99=${result.p99}`,
        `max=${result.max}`,
        `>16.7=${result.over16_7}`,
        `>33.3=${result.over33_3}`,
        `>50=${result.over50}`,
      ].join(" "),
    );
    if (result.blanks !== 0) {
      reportFailure(`${view} ${kind}${direction ? ":" + direction : ""} exposed ${result.blanks} blank frame(s)`);
    }
    if (result.peak > peakLimit(view)) {
      reportFailure(`${view} mounted ${result.peak} rows (limit ${peakLimit(view)})`);
    }
  }
  if (!parsed.results?.length) reportFailure(`${view}: no measurements`);
  console.error(`  ${view} finished in ${Date.now() - started}ms (open ${parsed.openMs}ms, resting ${parsed.resting})`);
}
await new Promise((resolve) => server.close(resolve));
const report = {
  generatedAt: new Date().toISOString(),
  platform: process.platform,
  buildDir: options.buildDir,
  options: { ...options },
  runs,
  failures,
};
if (options.report) writeFileSync(path.resolve(root, options.report), JSON.stringify(report, null, 2));
if (failures.length) {
  console.error(`\n${failures.length} failure(s)`);
  process.exit(1);
}
console.error(`\n${runs.length} scroll measurements passed`);
