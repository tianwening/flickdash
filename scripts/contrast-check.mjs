#!/usr/bin/env node
/**
 * WCAG contrast check for the panel palette.
 *
 * Every colour is read from `src/styles.css`, nothing is hard coded here, so
 * the script notices when a token is renamed or moved. It resolves the custom
 * properties of the theme blocks (light `:root`, dark theme), the material
 * blocks (glass / solid), the `prefers-contrast` and
 * `prefers-reduced-transparency` overrides, then grades the foreground and
 * background pairs that the stylesheet actually renders.
 *
 * The glass panel is translucent, so the colour behind the window decides the
 * real contrast. The graded glass contexts composite over the theme's own
 * base colour, which is the best case and reproducible. A neutral grey
 * desktop is graded too, but only reported: it is informational, because the
 * desktop wallpaper is not part of this repository.
 *
 * `--warning` is only used as a toast border, so it is graded as a non-text
 * UI boundary (3:1) and not as text (4.5:1).
 *
 * Usage:
 *   node scripts/contrast-check.mjs                  grade every pair
 *   node scripts/contrast-check.mjs --all            also print passing pairs
 *   node scripts/contrast-check.mjs --informational  also print the grey-desktop pairs
 *   node scripts/contrast-check.mjs --json           machine readable report
 *   node scripts/contrast-check.mjs --print-known    KNOWN_SUB_AA snippet
 */

import { readFileSync, writeSync } from "node:fs";
import { existsSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const scriptDir = dirname(fileURLToPath(import.meta.url));
const repoRoot = resolve(scriptDir, "..");
const argv = process.argv.slice(2);
const flag = (name) => argv.includes(name);
const cssFlag = argv.indexOf("--css");
const cssPath =
  cssFlag !== -1 && argv[cssFlag + 1]
    ? resolve(process.cwd(), argv[cssFlag + 1])
    : resolve(repoRoot, "src/styles.css");

/* ---------------------------------------------------------------- colour */

function parseHex(value) {
  const digits = value.trim().replace(/^#/, "");
  const full = digits.length === 3 ? [...digits].map((char) => char + char).join("") : digits;
  if (!/^[0-9a-fA-F]{6}$/.test(full)) return null;
  return [0, 2, 4].map((offset) => Number.parseInt(full.slice(offset, offset + 2), 16));
}

/** sRGB hex to OKLCH, so the chroma discipline can be measured. */
function oklchFromHex(value) {
  const rgb = parseHex(value);
  if (!rgb) return null;
  const linear = rgb.map((channel) => {
    const raw = channel / 255;
    return raw <= 0.04045 ? raw / 12.92 : ((raw + 0.055) / 1.055) ** 2.4;
  });
  const [r, g, b] = linear;
  const l = Math.cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b);
  const m = Math.cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b);
  const s = Math.cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b);
  const lightness = 0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s;
  const a = 1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s;
  const bb = 0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s;
  return { L: lightness, C: Math.hypot(a, bb) };
}

/** Converts CSS `oklch(L C H [/ A])` to clamped sRGB `[r, g, b]` + `alpha`. */
function parseOklch(value) {
  const match = String(value)
    .trim()
    .match(/^oklch\(\s*(\d+(?:\.\d+)?)(%?)\s+(\d+(?:\.\d+)?)\s+(\d+(?:\.\d+)?)(?:deg)?(?:\s*\/\s*(\d+(?:\.\d+)?)(%?))?\s*\)$/i);
  if (!match) return null;
  const L = match[2] === "%" ? Number(match[1]) / 100 : Number(match[1]);
  const C = Number(match[3]);
  const h = (Number(match[4]) * Math.PI) / 180;
  const alpha = match[5] == null ? 1 : match[6] === "%" ? Number(match[5]) / 100 : Number(match[5]);
  const a = C * Math.cos(h);
  const b = C * Math.sin(h);
  const l_ = L + 0.3963377774 * a + 0.2158037573 * b;
  const m_ = L - 0.1055613458 * a - 0.0638541728 * b;
  const s_ = L - 0.0894841775 * a - 1.291485548 * b;
  const l = l_ ** 3;
  const m = m_ ** 3;
  const s = s_ ** 3;
  const rl = 4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s;
  const gl = -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s;
  const bl = -0.0041960863 * l - 0.7034186147 * m + 1.707614701 * s;
  const enc = (channel) => {
    const encoded = channel <= 0.0031308 ? 12.92 * channel : 1.055 * channel ** (1 / 2.4) - 0.055;
    return Math.max(0, Math.min(255, Math.round(encoded * 255)));
  };
  return { rgb: [enc(rl), enc(gl), enc(bl)], alpha: Math.max(0, Math.min(1, alpha)) };
}

/** sRGB channel to linear light, per the WCAG 2.1 definition. */
function linearChannel(value) {
  const channel = value / 255;
  return channel <= 0.03928 ? channel / 12.92 : ((channel + 0.055) / 1.055) ** 2.4;
}

function luminance(rgb) {
  return (
    0.2126 * linearChannel(rgb[0]) + 0.7152 * linearChannel(rgb[1]) + 0.0722 * linearChannel(rgb[2])
  );
}

function contrastRatio(foreground, background) {
  const first = luminance(foreground);
  const second = luminance(background);
  return (Math.max(first, second) + 0.05) / (Math.min(first, second) + 0.05);
}

/** Paints `rgb` at `alpha` over the opaque colour `below`. */
function composite(rgb, alpha, below) {
  return rgb.map((channel, index) => channel * alpha + below[index] * (1 - alpha));
}

const round = (value, digits = 2) => Number(value.toFixed(digits));

/* ------------------------------------------------------------- css parse */

const stripComments = (text) => text.replace(/\/\*[\s\S]*?\*\//g, " ");

function findBlockEnd(text, open) {
  let depth = 0;
  for (let index = open; index < text.length; index += 1) {
    if (text[index] === "{") depth += 1;
    else if (text[index] === "}") {
      depth -= 1;
      if (depth === 0) return index;
    }
  }
  return -1;
}

/** Start of the prelude of the first nested rule inside `body`. */
function nestedRuleStart(body) {
  const open = body.indexOf("{");
  if (open === -1) return -1;
  let start = open;
  while (start > 0 && body[start - 1] !== "}" && body[start - 1] !== ";") start -= 1;
  return start;
}

/** Collects the `--x: y` declarations of a rule body, ignoring nested rules. */
function parseDeclarations(body) {
  const nested = nestedRuleStart(body);
  const head = nested === -1 ? body : body.slice(0, nested);
  const declarations = new Map();
  for (const raw of head.split(";")) {
    const trimmed = raw.trim();
    if (trimmed.startsWith("@apply ")) {
      const prev = declarations.get("@apply") ?? "";
      declarations.set("@apply", `${prev} ${trimmed.slice(7).trim()}`.trim());
      continue;
    }
    const colon = raw.indexOf(":");
    if (colon === -1) continue;
    const name = raw.slice(0, colon).trim();
    if (name.startsWith("--") || name === "color") declarations.set(name, raw.slice(colon + 1).trim());
  }
  return declarations;
}

/** Flattens the stylesheet into `{ path, declarations }` records. */
function parseRules(text, path = [], out = []) {
  let index = 0;
  while (index < text.length) {
    const open = text.indexOf("{", index);
    if (open === -1) break;
    const close = findBlockEnd(text, open);
    if (close === -1) break;
    const prelude = text.slice(index, open).trim().replace(/\s+/g, " ");
    const body = text.slice(open + 1, close);
    if (prelude.startsWith("@")) {
      parseRules(body, [...path, prelude], out);
    } else {
      out.push({ path: [...path, prelude], declarations: parseDeclarations(body) });
      const nested = nestedRuleStart(body);
      if (nested !== -1) parseRules(body.slice(nested), [...path, prelude], out);
    }
    index = close + 1;
  }
  return out;
}

const normalize = (selector) => selector.replace(/\s+/g, " ").trim();

/**
 * Declarations of the rules whose path is exactly `match`. Exact matching is
 * deliberate: `:root` alone must not pick up the dark or material blocks,
 * which are `:root[...]` as well.
 */
function blockFor(rules, match) {
  const found = rules.filter(
    (rule) =>
      rule.path.length === match.length &&
      rule.path.every((entry, position) => normalize(entry) === match[position]),
  );
  if (found.length === 0) throw new Error(`styles.css: no rule matching ${JSON.stringify(match)}`);
  const merged = new Map();
  for (const rule of found) {
    for (const [name, value] of rule.declarations) merged.set(name, value);
  }
  return merged;
}

/* --------------------------------------------------------------- palette */

const COLOR_MIX = /^color-mix\(\s*in\s+srgb\s*,\s*(.+?)\s+(\d+(?:\.\d+)?)%\s*,\s*transparent\s*\)$/i;
const VAR_ONLY = /^var\(\s*(--[\w-]+)\s*\)$/;

/** Resolves a declaration to `{ rgb, alpha }`, or null when not understood. */
function resolveColor(value, lookup, seen = new Set()) {
  const text = String(value).trim();
  if (text.startsWith("#")) {
    const rgb = parseHex(text);
    return rgb ? { rgb, alpha: 1 } : null;
  }
  if (/^oklch\(/i.test(text)) {
    return parseOklch(text);
  }
  const variable = text.match(VAR_ONLY);
  if (variable) {
    if (seen.has(variable[1])) return null;
    const target = lookup(variable[1]);
    if (target == null) return null;
    return resolveColor(target, lookup, new Set(seen).add(variable[1]));
  }
  const mix = text.match(COLOR_MIX);
  if (mix) {
    const base = resolveColor(mix[1], lookup, seen);
    if (!base) return null;
    return { rgb: base.rgb, alpha: (Number(mix[2]) / 100) * base.alpha };
  }
  return null;
}

const THEME_TOKENS = [
  "--c-bg",
  "--c-elevated",
  "--c-sunken",
  "--c-text",
  "--c-text-dim",
  "--c-text-faint",
  "--c-placeholder",
  "--c-accent",
  "--c-on-accent",
  "--c-selected",
  "--c-danger",
  "--c-success",
  "--c-warning",
];

const MATERIAL_TOKENS = [
  "--bg",
  "--bg-elevated",
  "--bg-sunken",
  "--text",
  "--text-dim",
  "--text-faint",
  "--accent",
  "--accent-soft",
  "--selected",
  "--danger",
  "--success",
  "--warning",
];

/**
 * One concrete combination of theme, material and accessibility override.
 * Translucent layers are painted over `backdrop`, so every token ends up as
 * an opaque colour that can be compared.
 */
function createContext({ label, theme, material, override = new Map(), backdrop, informational = false }) {
  const raw = new Map(theme);
  for (const [name, value] of tailwindTokens) {
    if (!raw.has(name)) raw.set(name, value);
  }
  for (const [name, value] of material) raw.set(name, value);
  for (const [name, value] of override) raw.set(name, value);

  const lookup = (name) => (raw.has(name) ? raw.get(name) : null);

  /** Stacks surface layers, top layer first, down to the backdrop. */
  const surface = (layers) => {
    let below = backdrop;
    for (let index = layers.length - 1; index >= 0; index -= 1) {
      const layer = layers[index];
      const name = typeof layer === "string" ? layer : layer.token;
      const value = lookup(name);
      const color = resolveColor(value ?? name, lookup);
      if (!color) throw new Error(`${label}: cannot resolve surface layer ${name}`);
      if (typeof layer !== "string") {
        color.alpha *= layer.alpha;
      }
      below = color.alpha >= 1 ? color.rgb : composite(color.rgb, color.alpha, below);
    }
    return below;
  };

  return { label, surface, backdrop, informational };
}

const css = readFileSync(cssPath, "utf8");
const rules = parseRules(stripComments(css));

const tailwindThemePath = resolve(repoRoot, "node_modules/tailwindcss/theme.css");
const tailwindTokens = new Map();
if (existsSync(tailwindThemePath)) {
  const twText = stripComments(readFileSync(tailwindThemePath, "utf8"));
  for (const match of twText.matchAll(/(--color-[\w-]+)\s*:\s*([^;]+);/g)) {
    tailwindTokens.set(match[1], match[2].trim());
  }
}

function resolveTailwindTextUtility(utility) {
  const name = utility.replace(/^text-/, "");
  const token = `--color-${name}`;
  return tailwindTokens.has(token) ? token : null;
}

function findTailwindKindChecks(allRules, selectors) {
  const found = [];
  for (const selector of selectors) {
    const matches = allRules.filter((rule) => normalize(rule.path[rule.path.length - 1]) === selector);
    let lightToken = null;
    let darkToken = null;
    let lightUtility = null;
    let darkUtility = null;
    for (const rule of matches) {
      const apply = rule.declarations.get("@apply");
      if (!apply) continue;
      for (const part of apply.split(/\s+/)) {
        if (part.startsWith("dark:text-")) {
          const token = resolveTailwindTextUtility(part.slice(5));
          if (token) {
            darkToken = token;
            darkUtility = part;
          }
        } else if (part.startsWith("text-")) {
          const token = resolveTailwindTextUtility(part);
          if (token) {
            lightToken = token;
            lightUtility = part;
          }
        }
      }
    }
    if (!lightToken && !darkToken) continue;
    found.push({
      selector,
      lightToken,
      darkToken: darkToken ?? lightToken,
      lightUtility,
      darkUtility: darkUtility ?? lightUtility,
    });
  }
  return found;
}

const TAILWIND_KIND_CHECKS = findTailwindKindChecks(rules, [
  ".kind-link",
  ".kind-plugin",
  ".kind-calculator",
]);

const lightTheme = blockFor(rules, [":root"]);
const darkTheme = blockFor(rules, [':root[data-theme="dark"]']);
const darkThemeMedia = blockFor(rules, [
  "@media (prefers-color-scheme: dark)",
  ":root:not([data-theme])",
]);
const glassMaterial = blockFor(rules, [':root[data-material="glass"]']);
const solidMaterial = blockFor(rules, [
  ':root[data-material="solid"], :root:not([data-material])',
]);
const contrastMore = blockFor(rules, ["@media (prefers-contrast: more)", ":root[data-material], :root:not([data-material])"]);
const reducedTransparency = blockFor(rules, [
  "@media (prefers-reduced-transparency: reduce), (prefers-contrast: more)",
  ':root[data-material="glass"]',
]);

function requireTokens(label, block, tokens) {
  const missing = tokens.filter((token) => !block.has(token));
  if (missing.length > 0) throw new Error(`${label}: styles.css is missing ${missing.join(", ")}`);
}

requireTokens("light theme (:root)", lightTheme, THEME_TOKENS);
requireTokens("dark theme (:root[data-theme=dark])", darkTheme, THEME_TOKENS);
requireTokens("glass material", glassMaterial, MATERIAL_TOKENS);
requireTokens("solid material", solidMaterial, MATERIAL_TOKENS);
requireTokens("dark theme (prefers-color-scheme)", darkThemeMedia, THEME_TOKENS);

// The dark palette is written twice: once for the system preference and once
// for the explicit attribute. They have to agree, otherwise "auto" and "dark"
// would render different colours.
for (const token of THEME_TOKENS) {
  if (darkTheme.get(token) !== darkThemeMedia.get(token)) {
    throw new Error(
      `styles.css: dark ${token} differs between :root[data-theme="dark"] ` +
        `(${darkTheme.get(token)}) and prefers-color-scheme (${darkThemeMedia.get(token)})`,
    );
  }
}

/* ---------------------------------------------------------------- checks */

const TEXT = 4.5;
const NON_TEXT = 3;

/**
 * `fg` is a token name or a literal hex. `bg` is a layer stack, top layer
 * first; `["--selected", "--bg"]` means the selected row painted on the panel.
 */
/**
 * The surfaces the panel actually paints. Every entry is a layer stack, top
 * layer first; the backdrop is appended by `grade` unless `stack` says the
 * stack is already complete.
 *
 * `alpha` scales the alpha of a layer, which is how the Tailwind opacity
 * modifiers (`bg-elevated/60`, `bg-accent/70`, …) render.
 */
const SURFACES = {
  panel: { id: "panel", layers: ["--bg"], usage: "the panel body" },
  elevated: { id: "elevated", layers: ["--bg-elevated"], usage: "a raised surface" },
  sunken: { id: "sunken", layers: ["--bg-sunken"], usage: "an inset surface" },
  selected: { id: "selected", layers: ["--selected", "--bg"], usage: "the selected row" },
  "accent-soft": {
    id: "accent-soft",
    layers: ["--accent-soft", "--bg-sunken"],
    usage: "the active settings nav item",
  },
  "hover-elevated": {
    id: "hover-elevated",
    layers: [{ token: "--c-elevated", alpha: 0.6 }, "--bg"],
    usage: "a hovered row (bg-elevated/60)",
  },
  "hover-selected": {
    id: "hover-selected",
    layers: [{ token: "--c-selected", alpha: 0.7 }, "--bg"],
    usage: "a hovered primary button (bg-accent/70)",
  },
  "soft-sunken": {
    id: "soft-sunken",
    layers: [{ token: "--c-sunken", alpha: 0.7 }, "--bg"],
    usage: "a soft inset chip (bg-sunken/70)",
  },
  overlay: {
    id: "overlay",
    layers: [{ token: "--c-bg", alpha: 0.95 }],
    stack: true,
    usage: "the action panel floating over the desktop (bg-background/95)",
  },
};

/** Foregrounds that are painted on every surface. */
const SURFACE_FOREGROUNDS = [
  { id: "body-text", fg: "--text", usage: "row title, input value, section value" },
  { id: "secondary-text", fg: "--text-dim", usage: "row subtitle, chip label, footer" },
  { id: "faint-text", fg: "--text-faint", usage: "placeholder, hint, badge" },
  { id: "accent-text", fg: "--accent", usage: "link, kind badge, focus ring" },
  { id: "danger-text", fg: "--danger", usage: "error label" },
  { id: "success-text", fg: "--success", usage: "success badge" },
];

const CHECKS = [
  { id: "body-text/panel", fg: "--text", bg: ["--bg"], min: TEXT, usage: "row title, search input, settings value" },
  { id: "body-text/elevated", fg: "--text", bg: ["--bg-elevated"], min: TEXT, usage: "footer kbd, toast title, crumb hover" },
  { id: "body-text/sunken", fg: "--text", bg: ["--bg-sunken"], min: TEXT, usage: "settings nav item label" },
  { id: "body-text/selected", fg: "--text", bg: ["--selected", "--bg"], min: TEXT, usage: "selected row title" },

  { id: "secondary-text/panel", fg: "--text-dim", bg: ["--bg"], min: TEXT, usage: "row subtitle, empty state, detail body" },
  { id: "secondary-text/elevated", fg: "--text-dim", bg: ["--bg-elevated"], min: TEXT, usage: "footer, crumb, history chip, toast message" },
  { id: "secondary-text/sunken", fg: "--text-dim", bg: ["--bg-sunken"], min: TEXT, usage: "nav close button" },
  { id: "secondary-text/selected", fg: "--text-dim", bg: ["--selected", "--bg"], min: TEXT, usage: "selected row subtitle" },

  { id: "faint-text/panel", fg: "--text-faint", bg: ["--bg"], min: TEXT, usage: "input placeholder, empty hint, about labels" },
  { id: "faint-text/elevated", fg: "--text-faint", bg: ["--bg-elevated"], min: TEXT, usage: "settings section title, list sub, nav hint" },
  { id: "faint-text/sunken", fg: "--text-faint", bg: ["--bg-sunken"], min: TEXT, usage: "settings nav title" },
  { id: "faint-text/selected", fg: "--text-faint", bg: ["--selected", "--bg"], min: TEXT, usage: "selected row kind badge" },

  { id: "accent-text/panel", fg: "--accent", bg: ["--bg"], min: TEXT, usage: "title mark, link and plugin kind, ghost button" },
  { id: "accent-text/elevated", fg: "--accent", bg: ["--bg-elevated"], min: TEXT, usage: "accent label on a raised surface" },
  { id: "accent-text/selected", fg: "--accent", bg: ["--selected", "--bg"], min: TEXT, usage: "accent kind badge on the selected row" },
  { id: "accent-text/accent-soft", fg: "--accent", bg: ["--accent-soft", "--bg-sunken"], min: TEXT, usage: "active settings nav item" },
  { id: "primary-button-label/accent", fg: "--c-on-accent", bg: ["--accent"], min: TEXT, usage: "primary button label (--color-primary-foreground)" },
  { id: "success-text/selected", fg: "--success", bg: ["--selected", "--bg"], min: TEXT, usage: "selected calculator badge" },

  { id: "danger-text/panel", fg: "--danger", bg: ["--bg"], min: TEXT, usage: ".list-sub.missing" },
  { id: "danger-text/elevated", fg: "--danger", bg: ["--bg-elevated"], min: TEXT, usage: "footer .status message" },
  { id: "danger-text/sunken", fg: "--danger", bg: ["--bg-sunken"], min: TEXT, usage: ".settings-error text" },
  { id: "success-text/panel", fg: "--success", bg: ["--bg"], min: TEXT, usage: ".kind-calculator badge" },
  { id: "success-text/elevated", fg: "--success", bg: ["--bg-elevated"], min: TEXT, usage: "success badge on a raised surface" },

  { id: "icon-faint/panel", fg: "--text-faint", bg: ["--bg"], min: NON_TEXT, usage: ".search-glyph and other decorative icons" },
  { id: "icon-accent/elevated", fg: "--accent", bg: ["--bg-elevated"], min: NON_TEXT, usage: ".row-icon.kind-link and kind-plugin glyph" },
  { id: "icon-success/elevated", fg: "--success", bg: ["--bg-elevated"], min: NON_TEXT, usage: ".row-icon.kind-calculator glyph" },
  { id: "icon-dim/elevated", fg: "--text-dim", bg: ["--bg-elevated"], min: NON_TEXT, usage: "fallback letter inside .row-icon" },
  { id: "focus-ring/panel", fg: "--accent", bg: ["--bg"], min: NON_TEXT, usage: "focused input border" },
  { id: "border-danger/elevated", fg: "--danger", bg: ["--bg-elevated"], min: NON_TEXT, usage: ".toast-error border" },
  { id: "border-success/elevated", fg: "--success", bg: ["--bg-elevated"], min: NON_TEXT, usage: ".toast-success border" },
  { id: "border-warning/elevated", fg: "--warning", bg: ["--bg-elevated"], min: NON_TEXT, usage: ".toast-warning border (non-text boundary)" },
];

/*
 * Every surface of the panel carries the same set of foregrounds. The
 * hand-written list above keeps the historical check ids, and this loop
 * adds the surfaces that only exist as Tailwind colour modifiers
 * (`bg-elevated/60`, `bg-accent/70`, `bg-sunken/70`) plus the floating
 * action panel (`bg-background/95`).
 */
const EXTRA_SURFACE_CHECKS = [];
for (const surface of Object.values(SURFACES)) {
  if (["panel", "elevated", "sunken", "selected", "accent-soft"].includes(surface.id)) continue;
  for (const foreground of SURFACE_FOREGROUNDS) {
    EXTRA_SURFACE_CHECKS.push({
      id: `${foreground.id}/${surface.id}`,
      fg: foreground.fg,
      bg: surface.layers,
      stack: surface.stack === true,
      min: TEXT,
      usage: `${foreground.usage} on ${surface.usage}`,
    });
  }
}
CHECKS.push(...EXTRA_SURFACE_CHECKS);

const knownBlock = (context, ratios) => ({ context, ratios });


/**
 * Historical D4 measurements for reporting regressions. All pairs must pass.
 */
const KNOWN_SUB_AA = [
  knownBlock("light · solid", {
    "secondary-text/elevated": 4.35,
    "secondary-text/sunken": 4.24,
    "secondary-text/selected": 4.15,
    "faint-text/panel": 2.54,
    "faint-text/elevated": 2.36,
    "faint-text/sunken": 2.3,
    "faint-text/selected": 2.25,
    "accent-text/selected": 4.44,
    "accent-text/accent-soft": 3.87,
    "danger-text/panel": 4.24,
    "danger-text/elevated": 3.94,
    "danger-text/sunken": 3.84,
    "success-text/panel": 4.19,
    "success-text/elevated": 3.9,
    "icon-faint/panel": 2.54,
    "border-warning/elevated": 2.03,
  }),
  knownBlock("light · solid · prefers-contrast more", {
    "faint-text/elevated": 4.35,
    "faint-text/sunken": 4.24,
    "faint-text/selected": 4.15,
    "accent-text/selected": 4.44,
    "accent-text/accent-soft": 3.87,
    "danger-text/panel": 4.24,
    "danger-text/elevated": 3.94,
    "danger-text/sunken": 3.84,
    "success-text/panel": 4.19,
    "success-text/elevated": 3.9,
    "border-warning/elevated": 2.03,
  }),
  knownBlock("light · glass over theme base", {
    "secondary-text/panel": 3.71,
    "secondary-text/elevated": 3.55,
    "secondary-text/sunken": 3.52,
    "secondary-text/selected": 3.38,
    "faint-text/panel": 2.09,
    "faint-text/elevated": 2,
    "faint-text/sunken": 1.98,
    "faint-text/selected": 1.91,
    "accent-text/accent-soft": 3.92,
    "danger-text/panel": 4.24,
    "danger-text/elevated": 4.05,
    "danger-text/sunken": 4.01,
    "success-text/panel": 4.19,
    "success-text/elevated": 4.01,
    "icon-faint/panel": 2.09,
    "border-warning/elevated": 2.08,
  }),
  knownBlock("light · glass · reduced-transparency over theme base", {
    "secondary-text/elevated": 4.35,
    "secondary-text/sunken": 4.24,
    "secondary-text/selected": 4.15,
    "faint-text/panel": 2.54,
    "faint-text/elevated": 2.36,
    "faint-text/sunken": 2.3,
    "faint-text/selected": 2.25,
    "accent-text/selected": 4.44,
    "accent-text/accent-soft": 3.77,
    "danger-text/panel": 4.24,
    "danger-text/elevated": 3.94,
    "danger-text/sunken": 3.84,
    "success-text/panel": 4.19,
    "success-text/elevated": 3.9,
    "icon-faint/panel": 2.54,
    "border-warning/elevated": 2.03,
  }),
  knownBlock("dark · solid", {
    "faint-text/panel": 3.74,
    "faint-text/elevated": 3.36,
    "faint-text/sunken": 3.91,
    "faint-text/selected": 2.69,
    "primary-button-label/accent": 2.58,
  }),
  knownBlock("dark · solid · prefers-contrast more", {
    "primary-button-label/accent": 2.58,
  }),
  knownBlock("dark · glass over theme base", {
    "secondary-text/selected": 4.17,
    "faint-text/panel": 2.96,
    "faint-text/elevated": 2.77,
    "faint-text/sunken": 3.03,
    "faint-text/selected": 2.31,
    "primary-button-label/accent": 2.58,
    "icon-faint/panel": 2.96,
  }),
  knownBlock("dark · glass · reduced-transparency over theme base", {
    "faint-text/panel": 3.74,
    "faint-text/elevated": 3.36,
    "faint-text/sunken": 3.91,
    "faint-text/selected": 2.69,
    "primary-button-label/accent": 2.58,
  }),
];

/* -------------------------------------------------------------- contexts */

function buildContexts() {
  const contexts = [];
  for (const theme of [
    { key: "light", block: lightTheme },
    { key: "dark", block: darkTheme },
  ]) {
    const base = resolveColor(theme.block.get("--c-bg"), (name) => theme.block.get(name) ?? null);
    if (!base) throw new Error(`${theme.key}: cannot resolve --c-bg`);
    const backdrops = [
      { label: "theme base", rgb: base.rgb },
      { label: "neutral desktop", rgb: [128, 128, 128], informational: true },
    ];
    for (const backdrop of backdrops) {
      contexts.push(
        createContext({
          label: `${theme.key} · solid${backdrop.informational ? ` over ${backdrop.label}` : ""}`,
          theme: theme.block,
          material: solidMaterial,
          backdrop: backdrop.rgb,
          informational: Boolean(backdrop.informational),
        }),
      );
      contexts.push(
        createContext({
          label: `${theme.key} · solid · prefers-contrast more${
            backdrop.informational ? ` over ${backdrop.label}` : ""
          }`,
          theme: theme.block,
          material: solidMaterial,
          override: contrastMore,
          backdrop: backdrop.rgb,
          informational: Boolean(backdrop.informational),
        }),
      );
      contexts.push(
        createContext({
          label: `${theme.key} · glass over ${backdrop.label}`,
          theme: theme.block,
          material: glassMaterial,
          backdrop: backdrop.rgb,
          informational: Boolean(backdrop.informational),
        }),
      );
      contexts.push(
        createContext({
          label: `${theme.key} · glass · prefers-contrast more over ${backdrop.label}`,
          theme: theme.block,
          material: glassMaterial,
          override: new Map([...reducedTransparency, ...contrastMore]),
          backdrop: backdrop.rgb,
          informational: Boolean(backdrop.informational),
        }),
        createContext({
          label: `${theme.key} · glass · reduced-transparency over ${backdrop.label}`,
          theme: theme.block,
          material: glassMaterial,
          override: reducedTransparency,
          backdrop: backdrop.rgb,
          informational: Boolean(backdrop.informational),
        }),
      );
    }
  }
  return contexts;
}

/* ----------------------------------------------------------------- grade */

const knownIndex = new Map();
for (const entry of KNOWN_SUB_AA) {
  for (const [id, ratio] of Object.entries(entry.ratios)) {
    knownIndex.set(`${entry.context} | ${id}`, ratio);
  }
}

function grade(context, check) {
  const layers =
    check.stack === true
      ? check.bg
      : check.bg.includes("--bg")
        ? check.bg
        : [...check.bg, "--bg"];
  const foreground = context.surface([check.fg, ...layers]);
  const background = context.surface(layers);
  const ratio = contrastRatio(foreground, background);
  const measured = round(ratio);
  const knownRatio = knownIndex.get(`${context.label} | ${check.id}`) ?? null;
  let status = ratio >= check.min ? "pass" : "fail";
  if (status === "fail" && knownRatio !== null) {
    status = "regressed";
  } else if (status === "pass" && knownRatio !== null) {
    status = "resolved";
  }
  return {
    context: context.label,
    id: check.id,
    fg: check.fg,
    bg: layers.join(" + "),
    min: check.min,
    ratio: measured,
    status,
    informational: context.informational,
    usage: check.usage,
    knownRatio,
  };
}

/* --------------------------------------------------------- theme presets */

/**
 * The presets of `src/settings/themes.ts`.
 *
 * The file is the single source of truth for the palettes, so the script
 * reads it instead of keeping a second copy of the colours. A preset that
 * only overrides some tokens inherits the rest from the base theme.
 */
function parseThemePresets(source) {
  const groups = { light: [], dark: [] };
  let group = null;
  let preset = null;
  // A checkout on Windows carries CRLF line endings, and the patterns below
  // anchor at the end of a line.
  for (const line of source.replace(/\r\n/g, "\n").split("\n")) {
    let match = line.match(/^export const (LIGHT_THEME_MAP|DARK_THEME_MAP)/);
    if (match) {
      group = match[1] === "LIGHT_THEME_MAP" ? "light" : "dark";
      continue;
    }
    match = line.match(/^ {2}([A-Za-z0-9_]+): \{$/);
    if (match && group) {
      preset = { id: match[1], tokens: new Map() };
      groups[group].push(preset);
      continue;
    }
    match = line.match(/^ {6}"(--c-[a-z-]+)": "(#[0-9a-fA-F]{6})"/);
    if (match && preset) {
      preset.tokens.set(match[1], match[2]);
    }
  }
  if (groups.light.length === 0 || groups.dark.length === 0) {
    throw new Error("themes.ts: no light or dark theme preset could be read");
  }
  return groups;
}

/**
 * The colour discipline of the palettes.
 *
 * The secondary text carries no hue of its own, so a preset only shows its
 * colour in the places that are allowed to use the accent.
 */
const CHROMA_RULES = [
  { token: "--c-text", max: 0.015 },
  { token: "--c-text-dim", max: 0.03 },
  { token: "--c-text-faint", max: 0.03 },
  { token: "--c-accent", min: 0.1 },
  { token: "--c-selected", max: 0.08 },
];

/**
 * The three tiers of a graded pair.
 *
 * `text` is a pair a reader has to read, `control` is a stroke that marks a
 * control or a focus ring, and `hairline` is a separator that only has to be
 * a little bit visible.
 */
const TIERS = { text: 4.5, control: 3, hairline: 1.3 };

const PRESET_TEXT_CHECKS = [
  { id: "body-text", fg: "--text", usage: "row title, input value" },
  { id: "secondary-text", fg: "--text-dim", usage: "row subtitle, footer" },
  { id: "faint-text", fg: "--text-faint", usage: "hint, badge" },
  { id: "accent-text", fg: "--accent", usage: "link, match highlight" },
  { id: "danger-text", fg: "--danger", usage: "error label" },
  { id: "success-text", fg: "--success", usage: "success badge" },
  { id: "placeholder-text", fg: "--c-placeholder", usage: "input placeholder" },
];

const PRESET_CONTROL_CHECKS = [
  { id: "focus-ring/panel", fg: "--accent", bg: ["--bg"], usage: "focus ring on the panel" },
  {
    id: "focus-ring/elevated",
    fg: "--accent",
    bg: ["--bg-elevated"],
    usage: "focus ring on a raised surface",
  },
  {
    id: "control-stroke/panel",
    fg: "--border-strong",
    bg: ["--bg"],
    usage: "the stroke of a control (key cap, action panel)",
  },
  {
    id: "control-stroke/elevated",
    fg: "--border-strong",
    bg: ["--bg-elevated"],
    usage: "the stroke of a control on a raised surface",
  },
];

const PRESET_HAIRLINE_CHECKS = [
  { id: "hairline/panel", fg: "--border", bg: ["--bg"], usage: "a separator on the panel" },
  {
    id: "hairline/elevated",
    fg: "--border",
    bg: ["--bg-elevated"],
    usage: "a separator on a raised surface",
  },
];

const presetSource = readFileSync(resolve(repoRoot, "src/settings/themes.ts"), "utf8");
const presetGroups = parseThemePresets(presetSource);

/** The base palette of a mode, with the tokens of one preset merged in. */
function presetTheme(mode, preset) {
  const base = mode === "dark" ? darkTheme : lightTheme;
  const merged = new Map(base);
  for (const [name, value] of preset.tokens) merged.set(name, value);
  return merged;
}

const presetContexts = [];
for (const mode of ["light", "dark"]) {
  for (const preset of presetGroups[mode]) {
    const theme = presetTheme(mode, preset);
    const base = resolveColor(theme.get("--c-bg"), (name) => theme.get(name) ?? null);
    if (!base) throw new Error(`${mode}/${preset.id}: cannot resolve --c-bg`);
    for (const [materialName, material] of [
      ["solid", solidMaterial],
      ["glass", glassMaterial],
    ]) {
      presetContexts.push(
        createContext({
          label: `${mode}/${preset.id} · ${materialName}`,
          theme,
          material,
          backdrop: base.rgb,
        }),
      );
    }
  }
}

const presetResults = [];
for (const context of presetContexts) {
  for (const check of PRESET_TEXT_CHECKS) {
    for (const surface of ["panel", "elevated", "sunken", "selected"]) {
      presetResults.push(
        grade(context, {
          id: `${check.id}/${surface}`,
          fg: check.fg,
          bg: SURFACES[surface].layers,
          min: TIERS.text,
          usage: `${check.usage} on ${SURFACES[surface].usage}`,
        }),
      );
    }
  }
  presetResults.push(
    grade(context, {
      id: "primary-button-label/accent",
      fg: "--c-on-accent",
      bg: ["--accent"],
      min: TIERS.text,
      usage: "the label of a primary button",
    }),
  );
  for (const check of PRESET_CONTROL_CHECKS) {
    presetResults.push(
      grade(context, {
        id: check.id,
        fg: check.fg,
        bg: check.bg,
        min: TIERS.control,
        usage: check.usage,
      }),
    );
  }
  for (const check of PRESET_HAIRLINE_CHECKS) {
    presetResults.push(
      grade(context, {
        id: check.id,
        fg: check.fg,
        bg: check.bg,
        min: TIERS.hairline,
        usage: check.usage,
      }),
    );
  }
}

/** The chroma discipline of every preset, measured on the raw tokens. */
const chromaResults = [];
for (const mode of ["light", "dark"]) {
  for (const preset of presetGroups[mode]) {
    const theme = presetTheme(mode, preset);
    for (const rule of CHROMA_RULES) {
      const value = theme.get(rule.token);
      if (!value) {
        chromaResults.push({
          context: `${mode}/${preset.id}`,
          id: `chroma:${rule.token}`,
          ratio: 0,
          status: "fail",
          usage: `${rule.token} is missing`,
        });
        continue;
      }
      const measured = oklchFromHex(value);
      if (!measured) continue;
      const ok = rule.max === undefined ? measured.C >= rule.min : measured.C <= rule.max;
      chromaResults.push({
        context: `${mode}/${preset.id}`,
        id: `chroma:${rule.token}`,
        ratio: round(measured.C, 4),
        status: ok ? "pass" : "fail",
        usage:
          rule.max === undefined
            ? `${rule.token} chroma >= ${rule.min}`
            : `${rule.token} chroma <= ${rule.max}`,
      });
    }
  }
}

const contexts = buildContexts();
const results = contexts.flatMap((context) => CHECKS.map((check) => grade(context, check)));
const graded = results.filter((entry) => !entry.informational);
const informational = results.filter((entry) => entry.informational);

const tailwindResults = [];
for (const context of contexts.filter((entry) => !entry.informational)) {
  const isDark = context.label.startsWith("dark ");
  for (const item of TAILWIND_KIND_CHECKS) {
    const fg = isDark ? item.darkToken : item.lightToken;
    const utility = isDark ? item.darkUtility : item.lightUtility;
    if (!fg) continue;
    for (const surface of Object.values(SURFACES)) {
      tailwindResults.push(
        grade(context, {
          id: `tailwind:${item.selector}/${surface.id}`,
          fg,
          bg: surface.layers,
          stack: surface.stack === true,
          min: TEXT,
          usage: `${item.selector} (${utility}) on ${surface.usage}`,
        }),
      );
    }
  }
}
const tailwindBelow = tailwindResults.filter((entry) => entry.status === "fail");

const failures = graded.filter((entry) => entry.status === "fail" || entry.status === "regressed");
const resolved = graded.filter((entry) => entry.status === "resolved");
const infoBelow = informational.filter((entry) => entry.status === "fail");
const presetFailures = presetResults.filter((entry) => entry.status === "fail");
const chromaFailures = chromaResults.filter((entry) => entry.status === "fail");

if (flag("--json")) {
  writeSync(
    1,
    `${JSON.stringify(
      {
        graded,
        informational,
        tailwind: tailwindResults,
        presets: presetResults,
        chroma: chromaResults,
        failures,
        presetFailures,
        chromaFailures,
        tailwindFailures: tailwindBelow,
        known: [],
      },
      null,
      2,
    )}\n`,
  );
  process.exit(
    failures.length === 0 &&
      tailwindBelow.length === 0 &&
      presetFailures.length === 0 &&
      chromaFailures.length === 0
      ? 0
      : 1,
  );
}

const label = (entry) =>
  `${entry.status.toUpperCase().padEnd(8)} ${String(entry.ratio).padStart(6)} / ${entry.min}  ${entry.id}  [${entry.bg}]`;

console.log(`contrast check · ${cssPath}`);
console.log(`${graded.length} graded pairs · ${informational.length} informational pairs\n`);

// `--all` prints every pair, otherwise only the ones worth reading about.
const visible = flag("--all")
  ? graded
  : failures;
let current = null;
for (const entry of visible) {
  if (entry.context !== current) {
    current = entry.context;
    console.log(`${current}`);
  }
  console.log(`  ${label(entry)}  ${entry.usage}`);
}
if (visible.length === 0) console.log("every graded pair passes");

console.log(`Neutral desktop · ${infoBelow.length} informational pairs below AA`);
console.log(
  `Tailwind utilities · ${tailwindResults.length} pairs audited · ${tailwindBelow.length} below AA (graded)`,
);
console.log(
  `Theme presets · ${presetResults.length} pairs audited · ${presetFailures.length} below the tier`,
);
console.log(
  `Colour discipline · ${chromaResults.length} tokens audited · ${chromaFailures.length} out of range`,
);

if (resolved.length > 0) {
  console.log(`D4 · ${resolved.length}/${knownIndex.size} historical pairs resolved`);
}

if (infoBelow.length > 0 && (flag("--all") || flag("--informational"))) {
  console.log(`\ninformational (composited over a neutral grey desktop, not graded):`);
  for (const entry of infoBelow) {
    console.log(`  ${entry.ratio.toFixed(2)} / ${entry.min}  ${entry.context} | ${entry.id}`);
  }
}

if (tailwindBelow.length > 0) {
  console.log(`\ntailwind utilities below AA (graded, src/styles.css @apply):`);
  for (const entry of tailwindBelow) {
    console.log(`  ${entry.ratio.toFixed(2)} / ${entry.min}  ${entry.context} | ${entry.id}  ${entry.usage}`);
  }
}

if (presetFailures.length > 0) {
  console.log(`\ntheme presets below the tier (graded):`);
  for (const entry of presetFailures) {
    console.log(
      `  ${entry.ratio.toFixed(2)} / ${entry.min}  ${entry.context} | ${entry.id}  ${entry.usage}`,
    );
  }
}

if (chromaFailures.length > 0) {
  console.log(`\ncolour discipline out of range:`);
  for (const entry of chromaFailures) {
    console.log(`  ${entry.ratio}  ${entry.context} | ${entry.id}  ${entry.usage}`);
  }
}

if (flag("--print-known")) {
  console.log(`\nconst KNOWN_SUB_AA = [`);
  for (const entry of failures) {
    console.log(`  { context: ${JSON.stringify(entry.context)}, id: ${JSON.stringify(entry.id)}, ratio: ${entry.ratio} },`);
  }
  console.log(`];`);
}

console.log("");
if (
  failures.length > 0 ||
  tailwindBelow.length > 0 ||
  presetFailures.length > 0 ||
  chromaFailures.length > 0
) {
  if (failures.length > 0) {
    console.log(`FAIL · ${failures.length} pair(s) below AA:`);
  }
  for (const entry of failures) {
    console.log(
      `  ${entry.status === "regressed" ? "regressed" : "new"}  ${entry.context} | ${entry.id} = ${entry.ratio} (min ${entry.min})`,
    );
  }
  if (tailwindBelow.length > 0) {
    console.log(`FAIL · ${tailwindBelow.length} tailwind utility pair(s) below AA:`);
    for (const entry of tailwindBelow) {
      console.log(`  ${entry.context} | ${entry.id} = ${entry.ratio} (min ${entry.min})  ${entry.usage}`);
    }
  }
  if (presetFailures.length > 0) {
    console.log(`FAIL · ${presetFailures.length} theme preset pair(s) below the tier:`);
    for (const entry of presetFailures) {
      console.log(
        `  ${entry.context} | ${entry.id} = ${entry.ratio} (min ${entry.min})  ${entry.usage}`,
      );
    }
  }
  if (chromaFailures.length > 0) {
    console.log(`FAIL · ${chromaFailures.length} colour token(s) out of range:`);
    for (const entry of chromaFailures) {
      console.log(`  ${entry.context} | ${entry.id} = ${entry.ratio}  ${entry.usage}`);
    }
  }
  process.exit(1);
}

console.log("OK · every graded pair meets WCAG AA.");
process.exit(0);
