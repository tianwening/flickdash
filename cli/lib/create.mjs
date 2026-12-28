import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

import { collectFiles, repoRoot } from "./util.mjs";

const cliRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const TEMPLATES = new Set(["no-view", "list", "form"]);

function titleFromId(id) {
  return id
    .split("-")
    .filter(Boolean)
    .map((part) => part[0].toUpperCase() + part.slice(1))
    .join(" ");
}

function replaceAll(text, values) {
  let output = text;
  for (const [key, value] of Object.entries(values)) {
    output = output.split(`__${key}__`).join(value);
  }
  return output;
}

export function createPlugin(
  destination,
  {
    template = "list",
    id,
    title,
    description,
    author = "Plugin Author",
    command,
  } = {},
) {
  if (!TEMPLATES.has(template)) {
    throw new Error(`unknown template "${template}"; expected no-view, list or form`);
  }
  if (!destination) throw new Error("create needs a destination directory");
  const target = path.resolve(destination);
  const pluginId = id ?? path.basename(target).toLowerCase().replace(/[^a-z0-9-]+/g, "-");
  if (!/^[a-z0-9][a-z0-9-]{0,62}$/.test(pluginId)) {
    throw new Error(`invalid plugin id "${pluginId}"`);
  }
  if (fs.existsSync(target)) {
    if (!fs.statSync(target).isDirectory() || fs.readdirSync(target).length > 0) {
      throw new Error(`destination already exists and is not empty: ${target}`);
    }
  }
  const displayTitle = title ?? titleFromId(pluginId);
  const commandName = command ?? (template === "no-view" ? "run" : template);
  if (!/^[A-Za-z0-9_-]{1,64}$/.test(commandName)) {
    throw new Error(`invalid command name "${commandName}"`);
  }
  const values = {
    ID: pluginId,
    TITLE: displayTitle,
    DESCRIPTION: description ?? `${displayTitle} plugin for Flickdash`,
    AUTHOR: author,
    COMMAND: commandName,
  };
  const templateRoot = path.join(cliRoot, "templates", template);
  const files = collectFiles(templateRoot);
  for (const source of files) {
    const relative = replaceAll(
      path.relative(templateRoot, source).split(path.sep).join("/"),
      values,
    );
    const destinationFile = path.join(target, relative);
    fs.mkdirSync(path.dirname(destinationFile), { recursive: true });
    const content = replaceAll(fs.readFileSync(source, "utf8"), values);
    fs.writeFileSync(destinationFile, content, { flag: "wx" });
  }
  const typesTarget = path.join(target, "types/flickdash-api.d.ts");
  fs.mkdirSync(path.dirname(typesTarget), { recursive: true });
  fs.copyFileSync(path.join(repoRoot, "sdk/api/index.d.ts"), typesTarget);
  return {
    target,
    template,
    id: pluginId,
    command: commandName,
    files: [...files.map((file) => path.relative(templateRoot, file)), "types/flickdash-api.d.ts"],
  };
}
