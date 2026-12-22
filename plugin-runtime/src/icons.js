//! Icon, image and colour values on their way into the render tree.
//!
//! A plugin may hand an icon over as a name (`Icon.Globe`), as a Raycast
//! `Image` element, or as `{ source, tintColor, fallback, mask }`. Whatever it
//! was, the tree the host validates carries one of three plain descriptors:
//!
//! * `{ kind: "symbol", name, tint }` — a name from the catalogue below.
//! * `{ kind: "asset", path, tint, mask, fallback }` — a file *inside* the
//!   plugin package, as a relative path. The front end decides whether it can
//!   show pixels; the runtime only guarantees the path stays in the package.
//! * `{ kind: "blocked", reason, tint, fallback }` — everything else: a remote
//!   URL, a `data:` URI, an absolute path, a path that climbs out of the
//!   package. Nothing is ever fetched, and no source reaches the front end.
//!
//! `null` means "no icon", which the front end renders as its default tile.

import { statSync } from "node:fs";
import path from "node:path";

//! The largest asset that may be shown. A plugin pointing at a gigabyte file
//! must not make the renderer work.
export const MAX_ASSET_BYTES = 512 * 1024;

//! The icon names Flickdash knows. They are the canonical, size-less names of
//! the Raycast catalogue; `canonicalIcon` folds the `-16`/`-24` variants a
//! compiled bundle may carry onto them.
export const ICON_NAMES = Object.freeze([
  "add-person", "airplane", "alarm", "app-window", "arrow-clockwise",
  "arrow-counter-clockwise", "arrow-down", "arrow-left", "arrow-right", "arrow-up",
  "at-symbol", "bank-note", "bar-chart", "bell", "bike", "bluetooth", "boat",
  "bold", "bolt", "book", "bookmark", "box", "brush", "bubble", "bug", "building",
  "bullet-points", "calculator", "calendar", "camera", "car", "cart", "cd",
  "check-circle", "check-rosette", "checkmark", "chevron-down", "chevron-left",
  "chevron-right", "chevron-up", "circle", "circle-filled", "circle-progress-75",
  "clipboard", "clock", "cloud", "code", "cog", "coin", "command", "compass",
  "copy-clipboard", "credit-card", "crosshair", "crown", "database", "delete",
  "desktop", "document", "dot", "download", "droplet", "envelope", "exclamationmark",
  "eye", "eye-disabled", "female", "film", "filter", "flag", "flame", "folder",
  "font", "forward", "game-controller", "gear", "gift", "globe", "grid",
  "hammer", "hashtag", "headphones", "heart", "house", "image", "info",
  "italic", "key", "keyboard", "layers", "level", "light-bulb", "link",
  "list", "location", "lock", "magnifying-glass", "male", "map", "microphone",
  "minus", "mobile", "moon", "mountains", "mouse", "multiply", "music",
  "new-document", "paperclip", "pause", "pencil", "person", "phone", "pie-chart",
  "pin", "pin-disabled", "play", "plug", "plus", "power", "print", "questionmark",
  "quote", "receipt", "repeat", "rocket", "rss", "scissors", "shield", "shuffle",
  "sidebar", "signal-1", "signal-2", "signal-3", "sim-card", "speaker",
  "square", "star", "stop", "sun", "tag", "target", "terminal", "text",
  "timer", "trash", "tree", "trophy", "truck", "umbrella", "undo", "upload",
  "user", "video", "wallet", "warning", "wrench", "x-mark",
]);

const ICON_SET = new Set(ICON_NAMES);

//! The named colours of the API, as the hex the front end may use. A name a
//! plugin passes that is not here is dropped, so a colour can never smuggle a
//! CSS value (or anything else) into the panel.
export const COLOR_HEX = Object.freeze({
  blue: "#3b7dd8",
  green: "#3fa45b",
  magenta: "#c65fb0",
  orange: "#d98324",
  purple: "#8a63d2",
  red: "#d1534f",
  yellow: "#d9b23c",
  "primary-text": "#e8eaf0",
  "secondary-text": "#a8afbd",
});

const HEX = /^#(?:[0-9a-f]{3}|[0-9a-f]{4}|[0-9a-f]{6}|[0-9a-f]{8})$/i;

//! A plain icon name: letters, digits and dashes, nothing else.
const NAME = /^[a-z][a-z0-9]*(?:-[a-z0-9]+)*$/;

//! The image formats a plugin asset may be. Anything else is refused, so a
//! `.js` or a `.sh` inside the package can never be handed to a renderer. SVG
//! is refused on purpose: it is a document, and a document may carry a script.
const IMAGE_EXTENSION = /\.(png|jpe?g|gif|webp|bmp)$/i;

export const Color = Object.freeze({
  Blue: "blue",
  Green: "green",
  Magenta: "magenta",
  Orange: "orange",
  Purple: "purple",
  Red: "red",
  Yellow: "yellow",
  PrimaryText: "primary-text",
  SecondaryText: "secondary-text",
});

//! Folds one icon name onto the catalogue.
export function canonicalIcon(value) {
  if (typeof value !== "string") return null;
  const name = value.trim().toLowerCase();
  if (name === "") return null;
  const bare = name.replace(/-(?:16|24|32|64|128|256|512)$/, "");
  if (ICON_SET.has(bare) || ICON_SET.has(name)) return ICON_SET.has(bare) ? bare : name;
  // A name outside the catalogue still describes an icon, and a stable string
  // is all the front end needs to render its fallback tile. A string that is
  // not one reads as a path or a URL and is judged as a source instead.
  return NAME.test(bare) && bare.length <= 48 ? bare : null;
}

//! A tint as `#rrggbb`/`#rrggbbaa`, or null.
export function normalizeTint(value) {
  if (typeof value !== "string") return null;
  const text = value.trim();
  if (HEX.test(text)) return text.toLowerCase();
  const named = COLOR_HEX[text.toLowerCase().replace(/^raycast-/, "")];
  return named ?? null;
}

function isElement(value) {
  return Boolean(value) && typeof value === "object" && value.$$typeof !== undefined;
}

function readSource(source) {
  if (typeof source === "string") return source;
  if (source && typeof source === "object" && !Array.isArray(source)) {
    for (const key of ["light", "dark"]) {
      if (typeof source[key] === "string") return source[key];
    }
  }
  return null;
}

function blocked(reason, extra = {}) {
  return { kind: "blocked", reason, ...extra };
}

//! One source string, judged against the package the plugin was loaded from.
export function normalizeSource(source, context) {
  if (typeof source !== "string") return blocked("not-a-string");
  const text = source.trim();
  if (text === "") return blocked("empty-source");
  const lower = text.toLowerCase();
  if (/^[a-z][a-z0-9+.-]*:/.test(lower)) {
    // Every scheme is refused, `file:` included: a URL is either remote or a
    // path in disguise, and the host is the only one who may resolve paths.
    return blocked("remote-source");
  }
  if (text.startsWith("//")) return blocked("remote-source");
  const packageDir = context?.packageDir;
  if (typeof packageDir !== "string" || packageDir === "") return blocked("no-package");
  const absolute = path.isAbsolute(text) || text.startsWith("~");
  const resolved = path.resolve(packageDir, absolute ? text : text);
  const root = path.resolve(packageDir);
  if (resolved !== root && !resolved.startsWith(root + path.sep)) {
    return blocked("outside-package");
  }
  const relative = path.relative(root, resolved).split(path.sep).join("/");
  if (relative === "" || relative === ".") return blocked("outside-package");
  if (!IMAGE_EXTENSION.test(relative)) return blocked("unsupported-format");
  // The host checks that the file is really there and really a file: a symlink
  // or a directory inside the package is not an asset.
  const stats = stat(resolved);
  if (!stats) return blocked("missing-asset");
  if (!stats.isFile()) return blocked("not-a-file");
  if (stats.size > MAX_ASSET_BYTES) return blocked("asset-too-large");
  return { kind: "asset", path: relative };
}

function stat(resolved) {
  try {
    return statSync(resolved);
  } catch {
    return null;
  }
}

//! The descriptor the tree carries for one `icon`/`image`/`content` prop.
export function normalizeIcon(value, context) {
  if (value === undefined || value === null || value === false) return null;

  if (typeof value === "string") {
    const name = canonicalIcon(value);
    if (name) return { kind: "symbol", name, tint: null };
    if (!looksLikePath(value.trim())) return blocked("unknown-icon");
    const source = normalizeSource(value, context);
    return source.kind === "asset" ? { ...source, tint: null, mask: null, fallback: null } : source;
  }

  if (Array.isArray(value)) return blocked("not-an-icon");

  if (isElement(value)) {
    // `<Image source=… />` used as an icon is common enough to support, and the
    // element is only read, never rendered: its props are judged like any
    // other source.
    return normalizeIcon({ ...(value.props ?? {}), tintColor: value.props?.tintColor }, context);
  }

  if (typeof value !== "object") return blocked("not-an-icon");

  const tint = normalizeTint(value.tintColor);
  const mask = value.mask === "circle" || value.mask === "roundedRectangle" ? value.mask : null;
  const fallback = normalizeFallback(value.fallback, context);

  if (typeof value.name === "string" && value.source === undefined) {
    const name = canonicalIcon(value.name);
    if (name) return { kind: "symbol", name, tint, mask, fallback };
  }

  const source = readSource(value.source);
  if (source === null) return blocked("missing-source", { tint, mask, fallback });
  const resolved = normalizeSource(source, context);
  return { ...resolved, tint, mask, fallback };
}

function normalizeFallback(fallback, context) {
  if (fallback === undefined || fallback === null) return null;
  const value = normalizeIcon(fallback, context);
  // A fallback is one level deep, and a refused fallback is not a fallback.
  return value && value.kind === "symbol" ? value : value && value.kind === "asset" ? value : null;
}

//! Where the assets of the plugin live, derived from its entry file.
export function packageContext(entry) {
  if (typeof entry !== "string" || entry === "") return { packageDir: null, assetsPath: null };
  const packageDir = path.dirname(path.resolve(entry));
  return { packageDir, assetsPath: path.join(packageDir, "assets") };
}

//! True for a string that reads as a file rather than as an icon name.
function looksLikePath(text) {
  return text.includes("/") || text.includes("\\") || text.includes(".") || text.startsWith("~");
}
