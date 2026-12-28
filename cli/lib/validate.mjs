import fs from "node:fs";
import path from "node:path";

import { buildManifest, loadProject, SDK_NAME, validateSourceManifest } from "./manifest.mjs";
import { collectFiles, isInside, readJson } from "./util.mjs";

const MAX_FILE_BYTES = 5 * 1024 * 1024;
const MAX_TOTAL_BYTES = 16 * 1024 * 1024;
const SENSITIVE_NAME = /^(?:\.env(?:\..+)?|.*\.pem|.*\.key|id_rsa|id_ed25519|credentials\.json|secrets\.json)$/i;
const FORBIDDEN_IMPORTS = new Set([
  "@raycast/api",
  "@raycast/utils",
  "@tauri-apps/api",
  "tauri",
  "fs",
  "node:fs",
  "fs/promises",
  "node:fs/promises",
  "child_process",
  "node:child_process",
  "net",
  "node:net",
  "tls",
  "node:tls",
  "http",
  "node:http",
  "https",
  "node:https",
  "dgram",
  "node:dgram",
  "dns",
  "node:dns",
  "worker_threads",
  "node:worker_threads",
  "vm",
  "node:vm",
  "module",
  "node:module",
  "process",
  "node:process",
]);

const IMPORT_RE = /\b(?:from\s+|import\s*\(\s*|require\s*\(\s*)["']([^"']+)["']/g;

function scanSourceImports(projectRoot, manifest) {
  const issues = [];
  const candidates = new Set();
  for (const command of manifest.commands) candidates.add(path.resolve(projectRoot, command.entry));
  const sourceRoot = path.join(projectRoot, "src");
  if (fs.existsSync(sourceRoot) && fs.statSync(sourceRoot).isDirectory()) {
    for (const file of collectFiles(sourceRoot)) {
      if (/\.[cm]?[jt]sx?$/.test(file)) candidates.add(file);
    }
  }
  for (const file of candidates) {
    const source = fs.readFileSync(file, "utf8");
    for (const match of source.matchAll(IMPORT_RE)) {
      const request = match[1];
      if (FORBIDDEN_IMPORTS.has(request) || request.startsWith("node:")) {
        issues.push(`${path.relative(projectRoot, file)} imports forbidden module "${request}"`);
      }
    }
    if (/\b(?:dangerouslySetInnerHTML|eval\s*\(|new\s+Function\s*\()/.test(source)) {
      issues.push(`${path.relative(projectRoot, file)} contains a forbidden execution or HTML primitive`);
    }
  }
  return issues;
}

const IGNORED_SOURCE_DIRS = new Set([
  ".git",
  ".flickdash",
  "dist",
  "release",
  "node_modules",
  "target",
]);

function scanSourceFiles(projectRoot) {
  const issues = [];
  const pending = [projectRoot];
  while (pending.length > 0) {
    const current = pending.pop();
    for (const entry of fs.readdirSync(current, { withFileTypes: true })) {
      const full = path.join(current, entry.name);
      const relative = path.relative(projectRoot, full).split(path.sep).join("/");
      if (entry.isSymbolicLink()) {
        issues.push(`source contains a symbolic link: ${relative}`);
      } else if (entry.isDirectory()) {
        if (!IGNORED_SOURCE_DIRS.has(entry.name)) pending.push(full);
      } else if (entry.isFile() && SENSITIVE_NAME.test(entry.name)) {
        issues.push(`sensitive file is not allowed: ${relative}`);
      }
    }
  }
  return issues;
}

export function validateSource(dir = ".") {
  const { projectRoot, manifest } = loadProject(dir);
  const errors = validateSourceManifest(manifest, projectRoot);
  errors.push(...scanSourceFiles(projectRoot));
  errors.push(...scanSourceImports(projectRoot, manifest));
  return { projectRoot, manifest, errors };
}

export function validateDist(projectRoot, outDir) {
  const dist = path.resolve(projectRoot, outDir);
  const errors = [];
  const manifestPath = path.join(dist, "package.json");
  if (!fs.existsSync(manifestPath)) {
    return { errors: [`built manifest not found: ${manifestPath}`], manifest: null, files: [] };
  }
  let manifest;
  try {
    manifest = readJson(manifestPath);
  } catch (error) {
    return { errors: [`built manifest is not valid JSON: ${error.message}`], manifest: null, files: [] };
  }
  if (manifest.sdk !== SDK_NAME) errors.push(`built manifest sdk must be "${SDK_NAME}"`);
  if (manifest.id !== manifest.name) errors.push("built manifest must use id as name");
  if (!Array.isArray(manifest.permissions)) errors.push("built manifest needs an explicit permissions array");
  if (!Array.isArray(manifest.network)) errors.push("built manifest needs a network array");
  if (!Array.isArray(manifest.commands) || manifest.commands.length === 0) {
    errors.push("built manifest has no commands");
  } else {
    const names = new Set();
    for (const command of manifest.commands) {
      const expected = `${command.name}.js`;
      if (command.entry !== expected) {
        errors.push(`command ${command.name} entry must be ${expected}`);
      }
      if (!names.add(command.name.toLowerCase())) {
        errors.push(`duplicate built command ${command.name}`);
      }
      const file = path.resolve(dist, command.entry);
      if (!isInside(dist, file)) {
        errors.push(`command ${command.name} entry escapes dist`);
      } else if (!fs.existsSync(file) || !fs.statSync(file).isFile()) {
        errors.push(`built entry missing: ${command.entry}`);
      } else {
        const source = fs.readFileSync(file, "utf8");
        for (const match of source.matchAll(IMPORT_RE)) {
          const request = match[1];
          if (FORBIDDEN_IMPORTS.has(request) || request.startsWith("node:")) {
            errors.push(`built entry ${command.entry} requires forbidden module "${request}"`);
          }
        }
      }
    }
  }
  const files = fs.existsSync(dist) ? collectFiles(dist) : [];
  let total = 0;
  for (const file of files) {
    const relative = path.relative(dist, file).split(path.sep).join("/");
    const base = path.basename(file);
    if (SENSITIVE_NAME.test(base)) errors.push(`sensitive file is not allowed: ${relative}`);
    const stat = fs.statSync(file);
    if (stat.size > MAX_FILE_BYTES) errors.push(`file exceeds 5 MiB: ${relative}`);
    total += stat.size;
  }
  if (total > MAX_TOTAL_BYTES) errors.push(`built extension exceeds 16 MiB (${total} bytes)`);
  return { errors, manifest, files };
}

export function validatePlugin(dir = ".", { outDir = "dist" } = {}) {
  const source = validateSource(dir);
  const dist = validateDist(source.projectRoot, outDir);
  const errors = [...source.errors, ...dist.errors];
  if (dist.manifest && !sourceManifestMatchesDist(source.manifest, dist.manifest)) {
    errors.push("built manifest does not match the source manifest; run build again");
  }
  return {
    projectRoot: source.projectRoot,
    manifest: source.manifest,
    errors,
    built: dist,
  };
}

export function sourceManifestMatchesDist(sourceManifest, distManifest) {
  const expected = buildManifest(sourceManifest);
  return JSON.stringify(expected) === JSON.stringify(distManifest);
}
