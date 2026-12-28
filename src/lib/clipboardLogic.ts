import { t } from "../i18n/i18n";
import type { Clip } from "../types";

/** How many code points a row preview keeps before it is cut with "…". */
export const PREVIEW_MAX_CHARS = 64;

/** The badge a pinned row carries. `null` for a row that is not pinned. */
export function pinnedBadge(): string {
  return t("clipboard.pinnedBadge");
}

export type ClipboardContentType = "text" | "link" | "email" | "code" | "color" | "file" | "image";
export type ClipboardTypeFilter = "all" | ClipboardContentType;

export const CONTENT_TYPE_LABELS: Record<ClipboardTypeFilter, string> = {
  get all() {
    return t("clipboard.filter.all");
  },
  get text() {
    return t("clipboard.filter.text");
  },
  get link() {
    return t("clipboard.filter.link");
  },
  get email() {
    return t("clipboard.filter.email");
  },
  get code() {
    return t("clipboard.filter.code");
  },
  get color() {
    return t("clipboard.filter.color");
  },
  get file() {
    return t("clipboard.filter.file");
  },
  get image() {
    return t("clipboard.filter.image");
  },
};

export interface ClipRow {
  clip: Clip;
  preview: string;
  pinned: boolean;
  contentType: ClipboardContentType;
  badge: string | null;
}

function textOf(clip: Clip | null | undefined): string {
  if (!clip || typeof clip !== "object") return "";
  return typeof clip.text === "string" ? clip.text : "";
}

export function idOf(clip: Clip | null | undefined): string {
  if (!clip || typeof clip !== "object") return "";
  return typeof clip.id === "string" ? clip.id : "";
}

export function isPinned(clip: Clip): boolean {
  return clip?.pinned === true;
}

const HEX_COLOR = /^#(?:[0-9a-f]{3}|[0-9a-f]{4}|[0-9a-f]{6}|[0-9a-f]{8})$/i;
const FUNC_COLOR = /^(?:rgb|rgba|hsl|hsla)\(.+\)$/i;
const EMAIL_RE = /^[^\s@]+@[^\s@]+\.[^\s@]+$/;
const CODE_MARKERS = [
  "fn ",
  "pub fn ",
  "let ",
  "const ",
  "function ",
  "class ",
  "import ",
  "export ",
  "def ",
  "return ",
  "SELECT ",
  "FROM ",
  "=>",
  "::",
  "->",
];
const FLATTEN = /[\p{Cc}\p{Cf}\p{Zl}\p{Zp}]/gu;

/** Classifies clipboard text into link, color, code, or plain text. */
export function classifyClipText(text: string): Exclude<ClipboardContentType, "image"> {
  const trimmed = (typeof text === "string" ? text : "").trim();
  if (trimmed === "") return "text";
  if (!/\s/.test(trimmed) && /^https?:\/\//i.test(trimmed)) return "link";
  if (!/\s/.test(trimmed) && EMAIL_RE.test(trimmed)) return "email";
  if (HEX_COLOR.test(trimmed) || FUNC_COLOR.test(trimmed)) return "color";
  const lines = trimmed.split("\n").map((line) => line.trim()).filter(Boolean);
  if (lines.length > 0 && lines.every((line) => line.startsWith("/") || line.startsWith("file://"))) {
    return "file";
  }
  const hasMultiline = trimmed.includes("\n");
  const hasMarker = CODE_MARKERS.some((marker) => trimmed.includes(marker));
  const hasBraces = trimmed.includes("{") && trimmed.includes("}");
  const hasSemicolon = hasMultiline && trimmed.split("\n").some((line) => line.trimEnd().endsWith(";"));
  if (hasMarker || (hasMultiline && hasBraces) || hasSemicolon) return "code";
  return "text";
}

/** Returns the logical content category of a clipboard entry. */
export function contentTypeOf(clip: Clip): ClipboardContentType {
  const extra = clip as { kind?: unknown };
  if (extra?.kind === "image") return "image";
  return classifyClipText(textOf(clip));
}

function imageLabel(clip: Clip): string {
  if (clip.imageDimensions) {
    const { width, height } = clip.imageDimensions;
    return t("clipboard.imageDimensions", { width, height });
  }
  return Number.isFinite(clip.byteSize) && clip.byteSize > 0
    ? t("clipboard.imageSize", { size: clip.byteSize })
    : t("clipboard.imagePlaceholder");
}

function normalizeImageQuery(value: string): string {
  return value.toLowerCase().replace(/(\d)\s*[x×]\s*(?=\d)/g, "$1×");
}

/** One single-line preview of a clipboard entry. */
export function previewOf(text: string, maxChars: number): string {
  const source = typeof text === "string" ? text : "";
  const flat = source.replace(FLATTEN, " ").trim();
  const chars = Array.from(flat);
  const limit = Number.isFinite(maxChars) ? Math.trunc(maxChars) : 0;
  if (limit <= 0 || chars.length <= limit) return flat;
  return `${chars.slice(0, limit - 1).join("")}…`;
}

function contentKey(clip: Clip): string {
  const text = textOf(clip);
  return text === "" ? `id:${idOf(clip)}` : `text:${text}`;
}

function withoutDuplicates(clips: Clip[]): Clip[] {
  const positionOf = new Map<string, number>();
  const rows: Clip[] = [];
  for (const clip of clips) {
    const key = contentKey(clip);
    const position = positionOf.get(key);
    if (position === undefined) {
      positionOf.set(key, rows.length);
      rows.push(clip);
      continue;
    }
    if (isPinned(clip) && !isPinned(rows[position])) rows[position] = clip;
  }
  return rows;
}

/** The entries that match a query, in display order. */
export function filterClips(
  clips: Clip[],
  query: string,
  typeFilter: ClipboardTypeFilter = "all",
): Clip[] {
  const all = Array.isArray(clips)
    ? clips.filter((clip) => clip !== null && clip !== undefined)
    : [];
  const unique = withoutDuplicates(all);
  const byType =
    typeFilter === "all" ? unique : unique.filter((clip) => contentTypeOf(clip) === typeFilter);
  const needle = (typeof query === "string" ? query : "").toLowerCase();
  const imageNeedle = normalizeImageQuery(needle);
  const matched =
    needle === ""
      ? byType
      : byType.filter((clip) => {
          if (clip.kind === "image") {
            return normalizeImageQuery(imageLabel(clip)).includes(imageNeedle);
          }
          const text = textOf(clip).toLowerCase();
          if (text.includes(needle)) return true;
          return previewOf(textOf(clip), PREVIEW_MAX_CHARS).toLowerCase().includes(needle);
        });
  const pinned: Clip[] = [];
  const rest: Clip[] = [];
  for (const clip of matched) (isPinned(clip) ? pinned : rest).push(clip);
  return [...pinned, ...rest];
}

/** The rows to render: the filtered entries plus their preview and badge. */
export function clipRows(
  clips: Clip[],
  query: string,
  typeFilter: ClipboardTypeFilter = "all",
): ClipRow[] {
  return filterClips(clips, query, typeFilter).map((clip) => {
    const pinned = isPinned(clip);
    const contentType = contentTypeOf(clip);
    return {
      clip,
      preview: contentType === "image" ? imageLabel(clip) : previewOf(textOf(clip), PREVIEW_MAX_CHARS),
      pinned,
      contentType,
      badge: pinned ? pinnedBadge() : null,
    };
  });
}

/** The row index that is safe to highlight. */
export function clampSelection(index: number, count: number): number {
  const total = Number.isFinite(count) ? Math.trunc(count) : 0;
  if (total <= 0) return 0;
  const raw = Number(index);
  if (Number.isNaN(raw) || raw <= 0) return 0;
  if (raw >= total) return total - 1;
  return Math.trunc(raw);
}

/** A colour parsed from a clipboard entry, each channel 0–255 and alpha 0–1. */
export interface ClipColor {
  r: number;
  g: number;
  b: number;
  a: number;
}

function clampByte(value: number): number {
  return Math.max(0, Math.min(255, Math.round(value)));
}

function colorChannel(token: string): number | null {
  const text = token.trim();
  if (text === "") return null;
  if (text.endsWith("%")) {
    const percent = Number(text.slice(0, -1));
    return Number.isFinite(percent) ? clampByte((percent / 100) * 255) : null;
  }
  const value = Number(text);
  return Number.isFinite(value) ? clampByte(value) : null;
}

function colorAlpha(token: string | undefined): number {
  if (token === undefined) return 1;
  const text = token.trim();
  if (text === "") return 1;
  if (text.endsWith("%")) {
    const percent = Number(text.slice(0, -1));
    return Number.isFinite(percent) ? Math.max(0, Math.min(1, percent / 100)) : 1;
  }
  const value = Number(text);
  return Number.isFinite(value) ? Math.max(0, Math.min(1, value)) : 1;
}

function hueToChannel(p: number, q: number, t: number): number {
  let hue = t;
  if (hue < 0) hue += 1;
  if (hue > 1) hue -= 1;
  if (hue < 1 / 6) return p + (q - p) * 6 * hue;
  if (hue < 1 / 2) return q;
  if (hue < 2 / 3) return p + (q - p) * (2 / 3 - hue) * 6;
  return p;
}

function hslToRgb(hue: number, saturation: number, lightness: number): [number, number, number] {
  const h = ((hue % 360) + 360) % 360 / 360;
  const s = saturation / 100;
  const l = lightness / 100;
  if (s === 0) {
    const grey = clampByte(l * 255);
    return [grey, grey, grey];
  }
  const q = l < 0.5 ? l * (1 + s) : l + s - l * s;
  const p = 2 * l - q;
  return [
    clampByte(hueToChannel(p, q, h + 1 / 3) * 255),
    clampByte(hueToChannel(p, q, h) * 255),
    clampByte(hueToChannel(p, q, h - 1 / 3) * 255),
  ];
}

/** Parses a hex, rgb()/rgba(), or hsl()/hsla() colour, or returns null. */
export function parseClipColor(text: string): ClipColor | null {
  const value = (typeof text === "string" ? text : "").trim();
  if (value === "") return null;
  const hex = /^#([0-9a-f]{3}|[0-9a-f]{4}|[0-9a-f]{6}|[0-9a-f]{8})$/i.exec(value);
  if (hex) {
    const digits = hex[1] ?? "";
    const expand = (part: string) =>
      part.length === 1 ? part + part : part;
    const parts =
      digits.length <= 4
        ? digits.split("").map(expand)
        : (digits.match(/../g) ?? []);
    if (parts.length < 3) return null;
    const byte = (part: string) => parseInt(part, 16);
    return {
      r: byte(parts[0] ?? "00"),
      g: byte(parts[1] ?? "00"),
      b: byte(parts[2] ?? "00"),
      a: parts[3] ? byte(parts[3]) / 255 : 1,
    };
  }
  const fn = /^(rgba?|hsla?)\(([^)]*)\)$/i.exec(value);
  if (!fn) return null;
  const kind = (fn[1] ?? "").toLowerCase();
  const body = (fn[2] ?? "").trim();
  if (body === "") return null;
  const tokens = body
    .replace(/\//g, " ")
    .split(/[\s,]+/)
    .filter((token) => token !== "");
  if (kind === "rgb" || kind === "rgba") {
    if (tokens.length < 3) return null;
    const r = colorChannel(tokens[0] ?? "");
    const g = colorChannel(tokens[1] ?? "");
    const b = colorChannel(tokens[2] ?? "");
    if (r === null || g === null || b === null) return null;
    return { r, g, b, a: colorAlpha(tokens[3]) };
  }
  if (tokens.length < 3) return null;
  const hue = Number((tokens[0] ?? "").replace(/deg$/i, ""));
  const saturation = Number((tokens[1] ?? "").replace(/%$/, ""));
  const lightness = Number((tokens[2] ?? "").replace(/%$/, ""));
  if (!Number.isFinite(hue) || !Number.isFinite(saturation) || !Number.isFinite(lightness)) {
    return null;
  }
  const [r, g, b] = hslToRgb(hue, saturation, lightness);
  return { r, g, b, a: colorAlpha(tokens[3]) };
}

function alphaHex(alpha: number): string {
  return clampByte(alpha * 255).toString(16).padStart(2, "0");
}

/** The colour as `#rrggbb` (or `#rrggbbaa` when it is not opaque). */
export function formatColorHex(text: string): string | null {
  const color = parseClipColor(text);
  if (!color) return null;
  const base =
    "#" +
    [color.r, color.g, color.b].map((channel) => channel.toString(16).padStart(2, "0")).join("");
  return color.a < 1 ? base + alphaHex(color.a) : base;
}

/** The colour as `rgb(r, g, b)` (or `rgba(…)` when it is not opaque). */
export function formatColorRgb(text: string): string | null {
  const color = parseClipColor(text);
  if (!color) return null;
  if (color.a < 1) {
    const alpha = Number(color.a.toFixed(3));
    return `rgba(${color.r}, ${color.g}, ${color.b}, ${alpha})`;
  }
  return `rgb(${color.r}, ${color.g}, ${color.b})`;
}
