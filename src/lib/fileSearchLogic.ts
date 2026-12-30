import { t } from "../i18n/i18n";
import type { MessageKey } from "../locales";

/** One row of the file search, the camelCase view of `files::FileEntry`. */
export interface FileRow {
  name: string;
  path: string;
  isDir: boolean;
  subtitle: string;
  size: number | null;
  modified: number | null;
  depth?: number;
}

/** The width a parent path is shortened to inside a row. */
export const PATH_WIDTH = 48;
/** The width the preview of the selected row is shortened to. */
export const PREVIEW_WIDTH = 120;

const ELLIPSIS = "…";

const KIND_BY_EXTENSION: Record<string, MessageKey> = {
  txt: "files.kind.text",
  md: "files.kind.text",
  markdown: "files.kind.text",
  log: "files.kind.text",
  csv: "files.kind.text",
  tsv: "files.kind.text",
  rtf: "files.kind.text",
  json: "files.kind.text",
  jsonc: "files.kind.text",
  yaml: "files.kind.text",
  yml: "files.kind.text",
  toml: "files.kind.text",
  ini: "files.kind.text",
  conf: "files.kind.text",
  cfg: "files.kind.text",
  xml: "files.kind.text",
  png: "files.kind.image",
  jpg: "files.kind.image",
  jpeg: "files.kind.image",
  gif: "files.kind.image",
  webp: "files.kind.image",
  heic: "files.kind.image",
  heif: "files.kind.image",
  avif: "files.kind.image",
  bmp: "files.kind.image",
  tiff: "files.kind.image",
  svg: "files.kind.image",
  ico: "files.kind.image",
  mp3: "files.kind.audio",
  wav: "files.kind.audio",
  flac: "files.kind.audio",
  aac: "files.kind.audio",
  m4a: "files.kind.audio",
  ogg: "files.kind.audio",
  opus: "files.kind.audio",
  aiff: "files.kind.audio",
  wma: "files.kind.audio",
  mp4: "files.kind.video",
  mov: "files.kind.video",
  mkv: "files.kind.video",
  avi: "files.kind.video",
  webm: "files.kind.video",
  m4v: "files.kind.video",
  wmv: "files.kind.video",
  flv: "files.kind.video",
  zip: "files.kind.archive",
  tar: "files.kind.archive",
  gz: "files.kind.archive",
  tgz: "files.kind.archive",
  bz2: "files.kind.archive",
  xz: "files.kind.archive",
  zst: "files.kind.archive",
  "7z": "files.kind.archive",
  rar: "files.kind.archive",
  dmg: "files.kind.diskImage",
  iso: "files.kind.diskImage",
  img: "files.kind.diskImage",
  pdf: "files.kind.document",
  doc: "files.kind.document",
  docx: "files.kind.document",
  xls: "files.kind.document",
  xlsx: "files.kind.document",
  ppt: "files.kind.document",
  pptx: "files.kind.document",
  pages: "files.kind.document",
  numbers: "files.kind.document",
  key: "files.kind.document",
  epub: "files.kind.document",
  rs: "files.kind.code",
  ts: "files.kind.code",
  tsx: "files.kind.code",
  js: "files.kind.code",
  jsx: "files.kind.code",
  mjs: "files.kind.code",
  cjs: "files.kind.code",
  py: "files.kind.code",
  rb: "files.kind.code",
  go: "files.kind.code",
  java: "files.kind.code",
  kt: "files.kind.code",
  kts: "files.kind.code",
  c: "files.kind.code",
  h: "files.kind.code",
  cc: "files.kind.code",
  cpp: "files.kind.code",
  hpp: "files.kind.code",
  cs: "files.kind.code",
  swift: "files.kind.code",
  m: "files.kind.code",
  mm: "files.kind.code",
  sh: "files.kind.code",
  bash: "files.kind.code",
  zsh: "files.kind.code",
  fish: "files.kind.code",
  ps1: "files.kind.code",
  bat: "files.kind.code",
  cmd: "files.kind.code",
  lua: "files.kind.code",
  php: "files.kind.code",
  sql: "files.kind.code",
  vue: "files.kind.code",
  svelte: "files.kind.code",
  html: "files.kind.code",
  css: "files.kind.code",
  scss: "files.kind.code",
  ttf: "files.kind.font",
  otf: "files.kind.font",
  woff: "files.kind.font",
  woff2: "files.kind.font",
  exe: "files.kind.executable",
  msi: "files.kind.executable",
  apk: "files.kind.executable",
  deb: "files.kind.executable",
  rpm: "files.kind.executable",
};

function separatorOf(path: string): string {
  return path.includes("\\") && !path.includes("/") ? "\\" : "/";
}

export function formatDisplayPath(path: string): string {
  const text = typeof path === "string" ? path : "";
  if (text.startsWith("\\\\?\\UNC\\") || text.startsWith("\\\\?\\unc\\")) {
    return `\\\\${text.slice(8)}`;
  }
  if (text.startsWith("\\\\?\\")) {
    return text.slice(4);
  }
  return text;
}

export function parentPath(path: string): string {
  const text = typeof path === "string" ? path : "";
  const cut = Math.max(text.lastIndexOf("/"), text.lastIndexOf("\\"));
  if (cut <= 0) return "";
  return text.slice(0, cut);
}

export function previewPath(path: string, maxWidth: number): string {
  const text = formatDisplayPath(path);
  if (!Number.isFinite(maxWidth)) return "";
  const width = Math.floor(maxWidth);
  if (width <= 0) return "";
  const characters = Array.from(text);
  if (characters.length <= width) return text;
  if (width === 1) return ELLIPSIS;
  const head = Math.floor((width - 1) / 2);
  const tail = width - 1 - head;
  return (
    characters.slice(0, head).join("") +
    ELLIPSIS +
    characters.slice(characters.length - tail).join("")
  );
}

export function nameOf(row: FileRow): string {
  const name = typeof row?.name === "string" ? row.name.trim() : "";
  if (name !== "") return row.name;
  const path = typeof row?.path === "string" ? row.path : "";
  const separator = separatorOf(path);
  const segments = path.split(separator).filter((value) => value !== "");
  return segments.length > 0 ? segments[segments.length - 1] : "";
}

export function extensionOf(name: string): string {
  const text = typeof name === "string" ? name.toLowerCase() : "";
  const dot = text.lastIndexOf(".");
  if (dot <= 0 || dot === text.length - 1) return "";
  return text.slice(dot + 1);
}

export type FileKindFilter =
  | "all"
  | "dir"
  | "code"
  | "text"
  | "document"
  | "image"
  | "video"
  | "audio"
  | "archive"
  | "file";

/** The concrete kind of one row, including kinds the filter menu folds into `file`. */
export type FileKindId =
  | "dir"
  | "code"
  | "text"
  | "document"
  | "image"
  | "video"
  | "audio"
  | "archive"
  | "diskImage"
  | "font"
  | "executable"
  | "file";

export type RecentFileFilter =
  | { kind: "directories" }
  | { kind: "extensions"; extensions: string[] }
  | { kind: "other"; excluded: string[] };

export function recentFileFilter(kind: FileKindFilter): RecentFileFilter | undefined {
  if (kind === "all") return undefined;
  if (kind === "dir") return { kind: "directories" };
  const extensions = Object.keys(KIND_BY_EXTENSION);
  if (kind === "file") {
    return {
      kind: "other",
      excluded: extensions.filter((extension) => filterKindForExtension(extension) !== "file"),
    };
  }
  return {
    kind: "extensions",
    extensions: extensions.filter((extension) => filterKindForExtension(extension) === kind),
  };
}

export function kindKeyOf(row: FileRow): Exclude<FileKindFilter, "all"> {
  if (!row) return "file";
  if (row.isDir) return "dir";
  return filterKindForExtension(extensionOf(nameOf(row)));
}

function filterKindForExtension(extension: string): Exclude<FileKindFilter, "all" | "dir"> {
  switch (KIND_BY_EXTENSION[extension]) {
    case "files.kind.code":
      return "code";
    case "files.kind.text":
      return "text";
    case "files.kind.document":
      return "document";
    case "files.kind.image":
      return "image";
    case "files.kind.video":
      return "video";
    case "files.kind.audio":
      return "audio";
    case "files.kind.archive":
      return "archive";
    default:
      return "file";
  }
}

function kindIdForMessageKey(key: MessageKey | undefined): FileKindId {
  switch (key) {
    case "files.kind.code":
      return "code";
    case "files.kind.text":
      return "text";
    case "files.kind.document":
      return "document";
    case "files.kind.image":
      return "image";
    case "files.kind.video":
      return "video";
    case "files.kind.audio":
      return "audio";
    case "files.kind.archive":
      return "archive";
    case "files.kind.diskImage":
      return "diskImage";
    case "files.kind.font":
      return "font";
    case "files.kind.executable":
      return "executable";
    default:
      return "file";
  }
}

export function kindIdOf(row: FileRow | null): FileKindId {
  if (!row) return "file";
  if (row.isDir) return "dir";
  return kindIdForMessageKey(KIND_BY_EXTENSION[extensionOf(nameOf(row))]);
}

/** Maps a concrete kind onto the categories offered by the filter menu. */
export function filterKindOf(kind: FileKindId): Exclude<FileKindFilter, "all"> {
  if (kind === "font" || kind === "diskImage" || kind === "executable") return "file";
  return kind;
}

export type FilePreviewKind =
  | "none"
  | "directory"
  | "unsupported"
  | "image"
  | "text"
  | "document"
  | "pdf"
  | "video"
  | "audio";

export const PREVIEW_IMAGE_EXTENSIONS: ReadonlySet<string> = new Set([
  "png",
  "jpg",
  "jpeg",
  "gif",
  "webp",
  "svg",
  "bmp",
  "ico",
]);

export const PREVIEW_VIDEO_EXTENSIONS: ReadonlySet<string> = new Set([
  "mp4",
  "mov",
  "mkv",
  "avi",
  "webm",
  "m4v",
  "wmv",
  "flv",
]);

export const PREVIEW_AUDIO_EXTENSIONS: ReadonlySet<string> = new Set([
  "mp3",
  "wav",
  "flac",
  "aac",
  "m4a",
  "ogg",
  "opus",
  "aiff",
  "wma",
]);

export const PREVIEW_DOCUMENT_EXTENSIONS: ReadonlySet<string> = new Set([
  "docx",
  "xlsx",
  "pptx",
  "epub",
]);

export function previewKindOf(row: FileRow | null): FilePreviewKind {
  if (!row) return "none";
  if (row.isDir) return "directory";
  const kind = kindIdOf(row);
  const extension = extensionOf(nameOf(row));
  switch (kind) {
    case "image":
      return PREVIEW_IMAGE_EXTENSIONS.has(extension) ? "image" : "unsupported";
    case "video":
      return PREVIEW_VIDEO_EXTENSIONS.has(extension) ? "video" : "unsupported";
    case "audio":
      return PREVIEW_AUDIO_EXTENSIONS.has(extension) ? "audio" : "unsupported";
    case "text":
    case "code":
      return "text";
    case "document":
      if (extension === "pdf") return "pdf";
      return PREVIEW_DOCUMENT_EXTENSIONS.has(extension) ? "document" : "unsupported";
    default:
      return "unsupported";
  }
}

/** One virtualized row window as reported by the list virtualizer. */
export interface VirtualWindowItem {
  index: number;
  start: number;
  end: number;
}

/**
 * Paths of the video rows actually inside the viewport, in display order.
 * Header rows, off-screen buffers and non-video files are skipped so cover
 * pre-generation only touches files the user can already see.
 */
export function onScreenVideoPaths(
  rows: readonly ({ kind: "header" } | { kind: "file"; row: FileRow })[],
  items: readonly VirtualWindowItem[],
  scrollTop: number,
  viewportHeight: number,
  limit: number,
): string[] {
  if (limit <= 0 || viewportHeight <= 0) return [];
  const bottom = scrollTop + viewportHeight;
  const ordered = [...items].sort((a, b) => a.start - b.start);
  const paths: string[] = [];
  for (const item of ordered) {
    if (item.end <= scrollTop) continue;
    if (item.start >= bottom) break;
    const entry = rows[item.index];
    if (!entry || entry.kind !== "file") continue;
    if (previewKindOf(entry.row) !== "video") continue;
    paths.push(entry.row.path);
    if (paths.length >= limit) break;
  }
  return paths;
}

export function kindLabel(row: FileRow): string {
  if (!row) return t("files.kind.file");
  if (row.isDir) return t("files.kind.dir");
  const key = KIND_BY_EXTENSION[extensionOf(nameOf(row))];
  return key ? t(key) : t("files.kind.file");
}

export function needsDisambiguation(rows: FileRow[]): Set<string> {
  const counts = new Map<string, number>();
  const list = Array.isArray(rows) ? rows : [];
  for (const row of list) {
    if (!row) continue;
    const key = fold(nameOf(row));
    counts.set(key, (counts.get(key) ?? 0) + 1);
  }
  const ambiguous = new Set<string>();
  for (const row of list) {
    if (!row) continue;
    if ((counts.get(fold(nameOf(row))) ?? 0) > 1 && typeof row.path === "string") {
      ambiguous.add(row.path);
    }
  }
  return ambiguous;
}

export function rowSubtitle(
  row: FileRow,
  ambiguous: boolean,
  maxWidth: number = PATH_WIDTH,
): string {
  const parent = parentPath(row?.path ?? "");
  if (ambiguous) {
    return parent === ""
      ? formatDisplayPath(row?.subtitle ?? "")
      : previewPath(parent, maxWidth);
  }
  const given = formatDisplayPath(typeof row?.subtitle === "string" ? row.subtitle : "");
  if (given !== "") return given;
  return parent === "" ? "" : previewPath(parent, maxWidth);
}

function isDots(text: string, from: number, to: number): boolean {
  for (let index = from; index < to; index += 1) {
    if (text[index] !== ".") return false;
  }
  return true;
}

export function isSafePath(path: string): boolean {
  if (typeof path !== "string") return false;
  const text = path.trim();
  if (text === "" || text.includes("\u0000")) return false;
  const length = text.length;
  const unc = text[0] === "\\" && text[1] === "\\";
  let segmentStart = unc ? 2 : text[0] === "/" || text[0] === "\\" ? 1 : 0;
  for (let index = segmentStart; index <= length; index += 1) {
    const atEnd = index === length;
    const character = atEnd ? "/" : text[index];
    if (character !== "/" && character !== "\\") continue;
    const size = index - segmentStart;
    if (size === 0 ? segmentStart > 0 : size <= 2 && isDots(text, segmentStart, index)) {
      return false;
    }
    segmentStart = index + 1;
  }
  return true;
}

export function isSafeName(name: string): boolean {
  if (typeof name !== "string") return false;
  const text = name.trim();
  if (text === "" || text === "." || text === "..") return false;
  return !text.includes("/") && !text.includes("\\");
}

export function isDisplayable(row: FileRow): boolean {
  if (!row) return false;
  return isSafePath(row.path) && isSafeName(nameOf(row));
}

export function partitionRows(rows: FileRow[]): {
  displayable: FileRow[];
  refused: number;
} {
  const list = Array.isArray(rows) ? rows : [];
  const displayable: FileRow[] = [];
  const seen = new Set<string>();
  let refused = 0;
  for (const row of list) {
    if (!isDisplayable(row)) {
      refused += 1;
      continue;
    }
    if (seen.has(row.path)) continue;
    seen.add(row.path);
    displayable.push(row);
  }
  return { displayable, refused };
}

const SEPARATORS = " \t\n\r-_.\\/()[],";

const SEPARATOR_TABLE = new Uint8Array(128);
for (let index = 0; index < SEPARATORS.length; index += 1) {
  const code = SEPARATORS.charCodeAt(index);
  if (code < 128) SEPARATOR_TABLE[code] = 1;
}

function fold(text: string): string {
  for (let index = 0; index < text.length; index += 1) {
    const code = text.charCodeAt(index);
    if (code > 127 || (code >= 65 && code <= 90)) return text.toLowerCase();
  }
  return text;
}

function isAscii(text: string): boolean {
  for (let index = 0; index < text.length; index += 1) {
    if (text.charCodeAt(index) > 127) return false;
  }
  return true;
}

function hasSeparator(text: string): boolean {
  for (let index = 0; index < text.length; index += 1) {
    const code = text.charCodeAt(index);
    if (code < 128 && SEPARATOR_TABLE[code] === 1) return true;
  }
  return false;
}

function matchesAscii(text: string, needle: string): boolean {
  const length = text.length;
  const last = needle.length - 1;
  let next = 0;
  let wanted = needle.charCodeAt(0);
  for (let index = 0; index < length; index += 1) {
    let code = text.charCodeAt(index);
    if (code >= 65 && code <= 90) code |= 32;
    if (SEPARATOR_TABLE[code] === 1) continue;
    if (code === wanted) {
      if (next === last) return true;
      next += 1;
      wanted = needle.charCodeAt(next);
    }
  }
  return false;
}

function matches(
  text: string,
  needle: string,
  needleIsAscii: boolean,
  needleHasSep: boolean,
): boolean {
  if (needle === "") return true;
  const length = text.length;
  if (length < needle.length) return false;
  if (needleIsAscii && !needleHasSep && isAscii(text)) {
    return matchesAscii(text, needle);
  }
  const folded = fold(text);
  if (folded.includes(needle)) return true;
  if (needleHasSep) return false;
  let next = 0;
  const last = needle.length - 1;
  let wanted = needle.charCodeAt(0);
  for (let index = 0; index < length; index += 1) {
    const code = folded.charCodeAt(index);
    if (code < 128 && SEPARATOR_TABLE[code] === 1) continue;
    if (code === wanted) {
      if (next === last) return true;
      next += 1;
      wanted = needle.charCodeAt(next);
    }
  }
  return false;
}

export function visibleRows(
  rows: FileRow[],
  query: string,
  needRefused: boolean = true,
): { visible: FileRow[]; refused: number } {
  const needle = (typeof query === "string" ? query : "").trim().toLowerCase();
  if (needle === "") {
    const { displayable, refused } = partitionRows(rows);
    return { visible: displayable, refused };
  }
  const needleIsAscii = isAscii(needle);
  const needleHasSep = hasSeparator(needle);
  const isTildePathQuery =
    needle === "~" || needle.startsWith("~/") || needle.startsWith("~\\");
  const list = Array.isArray(rows) ? rows : [];
  const visible: FileRow[] = [];
  const seen = new Set<string>();
  let refused = 0;
  for (let index = 0; index < list.length; index += 1) {
    const row = list[index];
    if (!row) {
      if (needRefused) refused += 1;
      continue;
    }
    const name = nameOf(row);
    if (!needRefused) {
      if (
        !isTildePathQuery &&
        !matches(name, needle, needleIsAscii, needleHasSep) &&
        !matches(row.path, needle, needleIsAscii, needleHasSep)
      ) {
        continue;
      }
      if (!isSafePath(row.path) || !isSafeName(name)) continue;
      if (seen.has(row.path)) continue;
      seen.add(row.path);
      visible.push(row);
      continue;
    }
    if (!isSafePath(row.path) || !isSafeName(name)) {
      refused += 1;
      continue;
    }
    if (seen.has(row.path)) continue;
    seen.add(row.path);
    if (
      isTildePathQuery ||
      matches(name, needle, needleIsAscii, needleHasSep) ||
      matches(row.path, needle, needleIsAscii, needleHasSep)
    ) {
      visible.push(row);
    }
  }
  return { visible, refused };
}

export function fileRows(rows: FileRow[], query: string): FileRow[] {
  return visibleRows(rows, query, false).visible;
}

export function clampSelection(index: number, count: number): number {
  if (!Number.isFinite(index) || !Number.isFinite(count)) return 0;
  const size = Math.floor(count);
  if (size <= 0) return 0;
  const wanted = Math.floor(index);
  if (wanted <= 0) return 0;
  return wanted > size - 1 ? size - 1 : wanted;
}

export function acceptRows(current: number, incoming: number): boolean {
  if (!Number.isFinite(current) || !Number.isFinite(incoming)) return false;
  return incoming >= current;
}

export function activation(
  visible: readonly FileRow[],
  index: number,
): { row: FileRow; index: number } | null {
  const list = Array.isArray(visible) ? visible : [];
  const at = clampSelection(index, list.length);
  if (at !== index) return null;
  const row = list[at];
  return row ? { row, index: at } : null;
}

export function isDirectPathQuery(query: string): boolean {
  const trimmed = (typeof query === "string" ? query : "").trim();
  if (trimmed === "") return false;
  if (trimmed === "~" || trimmed.startsWith("~/") || trimmed.startsWith("~\\")) return true;
  if (trimmed.startsWith("/") || trimmed.startsWith("\\\\")) return true;
  return /^[a-zA-Z]:[\\/]/.test(trimmed);
}
