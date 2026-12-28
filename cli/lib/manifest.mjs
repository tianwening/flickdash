import fs from "node:fs";
import path from "node:path";

import { isInside, readJson } from "./util.mjs";

const ID_RE = /^[a-z0-9][a-z0-9-]{0,62}$/;
const SEMVER_RE = /^\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?(?:\+[0-9A-Za-z.-]+)?$/;
const COMMAND_RE = /^[A-Za-z0-9_-]{1,64}$/;
const PLATFORMS = new Set(["macos", "windows"]);
const MODES = new Set(["view", "no-view"]);
const PERMISSIONS = new Set([
  "clipboard.read",
  "clipboard.write",
  "clipboard.paste",
  "selection.read",
  "storage",
  "open",
  "network",
  "secrets",
  "oauth",
  "commands.launch",
  "applications.read",
  "windows",
  "browser.tabs",
]);
const SOURCE_EXTENSIONS = new Set([".ts", ".tsx", ".js", ".jsx", ".mjs", ".cjs"]);
const PREFERENCE_TYPES = new Set([
  "textfield",
  "password",
  "checkbox",
  "dropdown",
  "file",
  "directory",
  "appPicker",
]);

export const SDK_NAME = "@flickdash/api";

function validHost(value) {
  const host = value.startsWith("*.") ? value.slice(2) : value;
  return (
    host.length > 0 &&
    host.length <= 253 &&
    host.split(".").every((label) =>
      label.length > 0 &&
      label.length <= 63 &&
      !label.startsWith("-") &&
      !label.endsWith("-") &&
      /^[A-Za-z0-9-]+$/.test(label),
    ) &&
    (!value.startsWith("*.") || !host.startsWith("*"))
  );
}

export function validateSourceManifest(manifest, projectRoot) {
  const errors = [];
  if (!manifest || typeof manifest !== "object" || Array.isArray(manifest)) {
    return ["package.json must contain a JSON object"];
  }
  if (typeof manifest.id !== "string" || !ID_RE.test(manifest.id)) {
    errors.push("id must be lowercase kebab-case and at most 63 characters");
  }
  if (manifest.name !== undefined && manifest.name !== manifest.id) {
    errors.push("source name must equal id; use title for the display name");
  }
  if (typeof manifest.version !== "string" || !SEMVER_RE.test(manifest.version)) {
    errors.push("version must be a semantic version");
  }
  for (const field of ["title", "description", "author", "license"]) {
    if (typeof manifest[field] !== "string" || manifest[field].trim() === "") {
      errors.push(`${field} must be a non-empty string`);
    }
  }
  if (manifest.sdk !== SDK_NAME) {
    errors.push(`sdk must be "${SDK_NAME}"`);
  }
  if (!Array.isArray(manifest.platforms) || manifest.platforms.length === 0) {
    errors.push("platforms must be a non-empty array");
  } else {
    for (const platform of manifest.platforms) {
      if (!PLATFORMS.has(platform)) errors.push(`unsupported platform: ${platform}`);
    }
  }
  if (!Array.isArray(manifest.categories) || manifest.categories.length === 0) {
    errors.push("categories must be a non-empty array");
  }
  if (!Array.isArray(manifest.permissions)) {
    errors.push("permissions must be an explicit array (use [] when none are needed)");
  } else {
    const seen = new Set();
    for (const permission of manifest.permissions) {
      if (!PERMISSIONS.has(permission)) errors.push(`unknown permission: ${permission}`);
      if (seen.has(permission)) errors.push(`duplicate permission: ${permission}`);
      seen.add(permission);
    }
  }
  if (manifest.network === undefined) {
    errors.push("network must be an array (use [] when no host is needed)");
  } else if (!Array.isArray(manifest.network)) {
    errors.push("network must be an array");
  } else {
    const seen = new Set();
    for (const host of manifest.network) {
      if (typeof host !== "string" || !validHost(host)) {
        errors.push(`invalid network host: ${String(host)}`);
      }
      if (seen.has(host)) errors.push(`duplicate network host: ${host}`);
      seen.add(host);
    }
  }
  if (Array.isArray(manifest.permissions) && manifest.permissions.includes("network") && manifest.network?.length === 0) {
    errors.push("network permission requires at least one declared network host");
  }
  if (!Array.isArray(manifest.commands) || manifest.commands.length === 0) {
    errors.push("commands must be a non-empty array");
  } else {
    const names = new Set();
    for (const command of manifest.commands) {
      if (!command || typeof command !== "object") {
        errors.push("command must be an object");
        continue;
      }
      if (typeof command.name !== "string" || !COMMAND_RE.test(command.name)) {
        errors.push(`invalid command name: ${String(command.name)}`);
      } else if (names.has(command.name.toLowerCase())) {
        errors.push(`duplicate command name: ${command.name}`);
      } else {
        names.add(command.name.toLowerCase());
      }
      if (typeof command.title !== "string" || command.title.trim() === "") {
        errors.push(`command ${command.name ?? "?"} needs a title`);
      }
      if (!MODES.has(command.mode)) {
        errors.push(`command ${command.name ?? "?"} has invalid mode ${String(command.mode)}`);
      }
      if (typeof command.entry !== "string" || command.entry.trim() === "") {
        errors.push(`command ${command.name ?? "?"} needs an entry`);
      } else {
        const absolute = path.resolve(projectRoot, command.entry);
        if (!isInside(projectRoot, absolute)) {
          errors.push(`command ${command.name} entry escapes the project`);
        } else if (!fs.existsSync(absolute) || !fs.statSync(absolute).isFile()) {
          errors.push(`command ${command.name} entry does not exist: ${command.entry}`);
        } else if (!SOURCE_EXTENSIONS.has(path.extname(absolute))) {
          errors.push(`command ${command.name} entry must be TypeScript or JavaScript source`);
        }
      }
    }
  }
  for (const list of [manifest.preferences ?? [], ...(manifest.commands ?? []).map((command) => command.preferences ?? [])]) {
    if (!Array.isArray(list)) {
      errors.push("preferences must be arrays");
      continue;
    }
    for (const field of list) {
      if (!field || typeof field.name !== "string" || field.name.trim() === "") {
        errors.push("every preference needs a name");
      }
      if (!PREFERENCE_TYPES.has(field?.type)) {
        errors.push(`unknown preference type: ${String(field?.type)}`);
      }
    }
  }
  return errors;
}

export function loadProject(dir = ".") {
  const projectRoot = path.resolve(dir);
  const manifestPath = path.join(projectRoot, "package.json");
  if (!fs.existsSync(manifestPath)) {
    throw new Error(`package.json not found in ${projectRoot}`);
  }
  const manifest = readJson(manifestPath);
  return { projectRoot, manifestPath, manifest };
}

export function buildManifest(manifest) {
  return {
    id: manifest.id,
    name: manifest.id,
    title: manifest.title,
    description: manifest.description,
    author: manifest.author,
    version: manifest.version,
    license: manifest.license,
    private: true,
    platforms: [...manifest.platforms],
    categories: [...manifest.categories],
    sdk: manifest.sdk,
    permissions: [...manifest.permissions],
    network: [...manifest.network],
    ...(manifest.preferences ? { preferences: manifest.preferences } : {}),
    commands: manifest.commands.map((command) => ({
      name: command.name,
      title: command.title,
      ...(command.description ? { description: command.description } : {}),
      mode: command.mode,
      entry: `${command.name}.js`,
      ...(command.platforms ? { platforms: command.platforms } : {}),
      ...(command.keywords ? { keywords: command.keywords } : {}),
      ...(command.preferences ? { preferences: command.preferences } : {}),
    })),
  };
}

export function registryEntryFor(manifest, { archiveUrl, sha256, sizeBytes }) {
  return {
    id: manifest.id,
    name: manifest.title,
    version: manifest.version,
    description: manifest.description,
    author: manifest.author,
    platforms: [...manifest.platforms],
    categories: [...manifest.categories],
    license: manifest.license,
    sdk: manifest.sdk,
    permissions: [...manifest.permissions],
    network: [...manifest.network],
    archiveUrl,
    sha256,
    sizeBytes,
    commands: manifest.commands.map((command) => ({
      name: command.name,
      title: command.title,
      mode: command.mode,
      entry: command.entry,
    })),
  };
}
