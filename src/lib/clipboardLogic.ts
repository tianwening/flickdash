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
  const matched =
    needle === ""
      ? byType
      : byType.filter((clip) => {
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
    return {
      clip,
      preview: previewOf(textOf(clip), PREVIEW_MAX_CHARS),
      pinned,
      contentType: contentTypeOf(clip),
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
