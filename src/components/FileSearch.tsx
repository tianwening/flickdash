import { Fragment, useEffect, useState } from "react";
import { FileText, Folder } from "lucide-react";
import { t } from "../i18n/i18n";
import { filePreviewImage } from "../ipc";
import { dateGroupKey } from "../lib/dateGroup";
import { EmptyState } from "./ui/EmptyState";
import { LoadingState } from "./ui/LoadingState";
//! The file search page of the launcher.
//!
//! The page is presentational: it never touches the file system, never builds
//! a shell string and never opens a file. The rows arrive from the controller,
//! which maps the `files::FileEntry` values of the Rust core into `FileRow`.
//! What the page adds is the display rules — the kind of an entry, the path
//! that tells two files of the same name apart, the shortened path of a deep
//! tree — and the guards that keep a hostile row from being shown as
//! runnable and a late answer from replacing a newer one.

/** One row of the file search, the camelCase view of `files::FileEntry`. */
export interface FileRow {
  name: string;
  path: string;
  isDir: boolean;
  /** The shortened parent path the core produced. May be empty. */
  subtitle: string;
  size: number | null;
  modified: number | null;
  /** How deep below its root the entry sits. Optional: the page only needs it
   * when the controller wants to order by depth, and a row without it is still
   * a valid row. */
  depth?: number;
}

export interface FileSearchProps {
  rows: FileRow[];
  query: string;
  selected: number;
  /** The entries the file index (or injected listing) produced. Zero means empty. */
  indexed: number;
  /** Number of authorized root directories, if reported by the backend. */
  authorizedRoots?: number;
  /** True when the scan hit the entry or depth limit. */
  truncated?: boolean;
  loading: boolean;
  /** Counts the search requests, so a late answer can be dropped. */
  requestId: number;
  error: string | null;
  onSelect: (index: number) => void;
  /** Enter. The controller decides what happens; today it previews the path. */
  onRun: (row: FileRow, index: number) => void;
}

/** The width a parent path is shortened to inside a row. */
export const PATH_WIDTH = 48;
/** The width the preview of the selected row is shortened to. */
export const PREVIEW_WIDTH = 120;

const ELLIPSIS = "…";

/** The kind of an entry, by extension. Kept conservative: an extension that
 * is not listed here is a plain file, never a guess. */
const KIND_BY_EXTENSION: Record<string, string> = {
  txt: t("files.kind.text"),
  md: t("files.kind.text"),
  markdown: t("files.kind.text"),
  log: t("files.kind.text"),
  csv: t("files.kind.text"),
  tsv: t("files.kind.text"),
  rtf: t("files.kind.text"),
  json: t("files.kind.text"),
  jsonc: t("files.kind.text"),
  yaml: t("files.kind.text"),
  yml: t("files.kind.text"),
  toml: t("files.kind.text"),
  ini: t("files.kind.text"),
  conf: t("files.kind.text"),
  cfg: t("files.kind.text"),
  xml: t("files.kind.text"),
  png: t("files.kind.image"),
  jpg: t("files.kind.image"),
  jpeg: t("files.kind.image"),
  gif: t("files.kind.image"),
  webp: t("files.kind.image"),
  heic: t("files.kind.image"),
  heif: t("files.kind.image"),
  avif: t("files.kind.image"),
  bmp: t("files.kind.image"),
  tiff: t("files.kind.image"),
  svg: t("files.kind.image"),
  ico: t("files.kind.image"),
  mp3: t("files.kind.audio"),
  wav: t("files.kind.audio"),
  flac: t("files.kind.audio"),
  aac: t("files.kind.audio"),
  m4a: t("files.kind.audio"),
  ogg: t("files.kind.audio"),
  opus: t("files.kind.audio"),
  aiff: t("files.kind.audio"),
  wma: t("files.kind.audio"),
  mp4: t("files.kind.video"),
  mov: t("files.kind.video"),
  mkv: t("files.kind.video"),
  avi: t("files.kind.video"),
  webm: t("files.kind.video"),
  m4v: t("files.kind.video"),
  wmv: t("files.kind.video"),
  flv: t("files.kind.video"),
  zip: t("files.kind.archive"),
  tar: t("files.kind.archive"),
  gz: t("files.kind.archive"),
  tgz: t("files.kind.archive"),
  bz2: t("files.kind.archive"),
  xz: t("files.kind.archive"),
  zst: t("files.kind.archive"),
  "7z": t("files.kind.archive"),
  rar: t("files.kind.archive"),
  dmg: t("files.kind.diskImage"),
  iso: t("files.kind.diskImage"),
  img: t("files.kind.diskImage"),
  pdf: t("files.kind.document"),
  doc: t("files.kind.document"),
  docx: t("files.kind.document"),
  xls: t("files.kind.document"),
  xlsx: t("files.kind.document"),
  ppt: t("files.kind.document"),
  pptx: t("files.kind.document"),
  pages: t("files.kind.document"),
  numbers: t("files.kind.document"),
  key: t("files.kind.document"),
  epub: t("files.kind.document"),
  rs: t("files.kind.code"),
  ts: t("files.kind.code"),
  tsx: t("files.kind.code"),
  js: t("files.kind.code"),
  jsx: t("files.kind.code"),
  mjs: t("files.kind.code"),
  cjs: t("files.kind.code"),
  py: t("files.kind.code"),
  rb: t("files.kind.code"),
  go: t("files.kind.code"),
  java: t("files.kind.code"),
  kt: t("files.kind.code"),
  kts: t("files.kind.code"),
  c: t("files.kind.code"),
  h: t("files.kind.code"),
  cc: t("files.kind.code"),
  cpp: t("files.kind.code"),
  hpp: t("files.kind.code"),
  cs: t("files.kind.code"),
  swift: t("files.kind.code"),
  m: t("files.kind.code"),
  mm: t("files.kind.code"),
  sh: t("files.kind.code"),
  bash: t("files.kind.code"),
  zsh: t("files.kind.code"),
  fish: t("files.kind.code"),
  ps1: t("files.kind.code"),
  bat: t("files.kind.code"),
  cmd: t("files.kind.code"),
  lua: t("files.kind.code"),
  php: t("files.kind.code"),
  sql: t("files.kind.code"),
  vue: t("files.kind.code"),
  svelte: t("files.kind.code"),
  html: t("files.kind.code"),
  css: t("files.kind.code"),
  scss: t("files.kind.code"),
  ttf: t("files.kind.font"),
  otf: t("files.kind.font"),
  woff: t("files.kind.font"),
  woff2: t("files.kind.font"),
  exe: t("files.kind.executable"),
  msi: t("files.kind.executable"),
  apk: t("files.kind.executable"),
  deb: t("files.kind.executable"),
  rpm: t("files.kind.executable"),
};

/** The separator a path uses. Windows style wins when the path has no forward
 * slash, so a UNC path is not mixed with `/`. */
function separatorOf(path: string): string {
  return path.includes("\\") && !path.includes("/") ? "\\" : "/";
}

/** The parent of a path, without the trailing separator. Empty when the path
 * has no separator at all. */
export function parentPath(path: string): string {
  const text = typeof path === "string" ? path : "";
  const cut = Math.max(text.lastIndexOf("/"), text.lastIndexOf("\\"));
  if (cut <= 0) return "";
  return text.slice(0, cut);
}

//! Shortens a value to `maxWidth` characters by dropping characters from the
//! middle, keeping the head and the tail.
//!
//! The head is what identifies the folder, the tail is what identifies the
//! file. This mirrors `files::elide_middle` of the core, written again here so
//! the page never depends on a Rust binding to draw a string.
export function previewPath(path: string, maxWidth: number): string {
  const text = typeof path === "string" ? path : "";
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

/** The text of a row: the name, or the last path segment when the name is
 * missing. */
export function nameOf(row: FileRow): string {
  const name = typeof row?.name === "string" ? row.name.trim() : "";
  if (name !== "") return row.name;
  const path = typeof row?.path === "string" ? row.path : "";
  const separator = separatorOf(path);
  const segments = path.split(separator).filter((value) => value !== "");
  return segments.length > 0 ? segments[segments.length - 1] : "";
}

/** The lowercased extension of a name. A leading dot is part of the name, not
 * an extension, so `.zshrc` has none. */
export function extensionOf(name: string): string {
  const text = typeof name === "string" ? name.toLowerCase() : "";
  const dot = text.lastIndexOf(".");
  if (dot <= 0 || dot === text.length - 1) return "";
  return text.slice(dot + 1);
}

//! The kind of an entry, for the label on the right of a row.
//!
//! A directory is a directory whatever its name looks like — `notes.app` is a
//! bundle on macOS and `src.old` is still a folder. Everything else is decided
//! by the extension alone, and an extension that is not known says "file"
//! rather than guessing.
export function kindLabel(row: FileRow): string {
  if (!row) return t("files.kind.file");
  if (row.isDir) return t("files.kind.dir");
  return KIND_BY_EXTENSION[extensionOf(nameOf(row))] ?? t("files.kind.file");
}

//! The paths of the rows whose name is not unique in the list.
//!
//! Only those rows need their parent path on screen: two files called
//! `report.md` are only tell apart by the folder they sit in, while a name
//! that appears once is already unambiguous. The comparison is case folded, so
//! `Notes.txt` and `notes.txt` count as the same name.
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

//! The subtitle of a row.
//!
//! A name that appears more than once always shows the parent path the page
//! shortened itself, because the shortened form from the core can collapse two
//! different folders into the same tail. Every other row keeps the subtitle it
//! was given and only falls back to the parent path when that is empty.
export function rowSubtitle(
  row: FileRow,
  ambiguous: boolean,
  maxWidth: number = PATH_WIDTH,
): string {
  const parent = parentPath(row?.path ?? "");
  if (ambiguous) {
    return parent === "" ? (row?.subtitle ?? "") : previewPath(parent, maxWidth);
  }
  const given = typeof row?.subtitle === "string" ? row.subtitle : "";
  if (given !== "") return given;
  return parent === "" ? "" : previewPath(parent, maxWidth);
}

/** Whether a path may be shown at all: no traversal, no empty value. One pass
 * over the characters rather than a split per row, because this runs for every
 * entry of a long list. */
export function isSafePath(path: string): boolean {
  if (typeof path !== "string") return false;
  const text = path.trim();
  if (text === "" || text.includes("\u0000")) return false;
  const length = text.length;
  // A UNC path starts with two separators and an absolute one with a single
  // separator; both are roots, not an empty segment.
  const unc = text[0] === "\\" && text[1] === "\\";
  let segmentStart = unc ? 2 : text[0] === "/" || text[0] === "\\" ? 1 : 0;
  for (let index = segmentStart; index <= length; index += 1) {
    const atEnd = index === length;
    const character = atEnd ? "/" : text[index];
    if (character !== "/" && character !== "\\") continue;
    // A "." or ".." segment climbs out of the injected listing, and a segment
    // of separators is not a path either.
    const size = index - segmentStart;
    if (size === 0 ? segmentStart > 0 : size <= 2 && isDots(text, segmentStart, index)) {
      return false;
    }
    segmentStart = index + 1;
  }
  return true;
}

/** Whether `text[from..to)` is one or two dots and nothing else. */
function isDots(text: string, from: number, to: number): boolean {
  for (let index = from; index < to; index += 1) {
    if (text[index] !== ".") return false;
  }
  return true;
}

/** Whether a name is a name: the core already refuses a child whose name
 * carries a separator, and the page refuses it once more. */
export function isSafeName(name: string): boolean {
  if (typeof name !== "string") return false;
  const text = name.trim();
  if (text === "" || text === "." || text === "..") return false;
  return !text.includes("/") && !text.includes("\\");
}

//! Whether a row may be shown and selected.
//!
//! The core drops a hostile listing child (`../escape`, a name with a
//! separator) before it ever reaches the front end. A row that still carries
//! one is refused here as well, so a bad mapping in the controller cannot put
//! a traversal path on screen or hand it to `onRun`.
export function isDisplayable(row: FileRow): boolean {
  if (!row) return false;
  return isSafePath(row.path) && isSafeName(nameOf(row));
}

/** Splits the rows into the ones that may be shown and the count of the ones
 * that were refused. Duplicates are not refusals, they are just dropped. */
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

/** The characters the fuzzy matcher of the core treats as separators. */
const SEPARATORS = " \t\n\r-_.\\/()[],";

const SEPARATOR_TABLE = new Uint8Array(128);
for (let index = 0; index < SEPARATORS.length; index += 1) {
  const code = SEPARATORS.charCodeAt(index);
  if (code < 128) SEPARATOR_TABLE[code] = 1;
}

/** The text in lowercase, without allocating when it already is. On a long
 * list the fold is the dominant cost, and most paths are already lowercase. */
function fold(text: string): string {
  for (let index = 0; index < text.length; index += 1) {
    const code = text.charCodeAt(index);
    if (code > 127 || (code >= 65 && code <= 90)) return text.toLowerCase();
  }
  return text;
}

/** Whether the needle appears in the text, as a substring or — with the
 * separators ignored — as a subsequence. A text shorter than the needle can
 * hold no subsequence of it, which is the common case on a long list and is
 * decided without walking the characters. */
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

//! The rows the page shows, in the order the controller sent them.
//!
//! This pass refuses the rows that may not be shown, drops a repeated path and
//! keeps the ones the query still matches. It never reorders and never scores:
//! the ranking is the core's, and a front end that sorted again would show a
//! different order than the one that was searched. An empty query keeps
//! everything that may be shown.
export function fileRows(rows: FileRow[], query: string): FileRow[] {
  return visibleRows(rows, query, false).visible;
}

/** The rows to draw plus how many were refused, in one pass over the list. */
function visibleRows(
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

/** Keeps the selection inside the list. An empty list has nothing to select. */
export function clampSelection(index: number, count: number): number {
  if (!Number.isFinite(index) || !Number.isFinite(count)) return 0;
  const size = Math.floor(count);
  if (size <= 0) return 0;
  const wanted = Math.floor(index);
  if (wanted <= 0) return 0;
  return wanted > size - 1 ? size - 1 : wanted;
}

//! Whether the rows of an incoming answer may replace the ones on screen.
//!
//! Fast typing sends a search per keystroke and the answers come back in any
//! order. An answer of an older request never lands; the answer of the request
//! that is current does, and so does a newer one. The controller drops the
//! in-flight call itself — this is the second guard, at the place where the
//! rows are put on screen.
export function acceptRows(current: number, incoming: number): boolean {
  if (!Number.isFinite(current) || !Number.isFinite(incoming)) return false;
  return incoming >= current;
}

//! The row a click or an Enter may act on, or null.
//!
//! The index is read against the list that is on screen right now, so a row
//! that was replaced by a late answer is not run: the index would point at
//! something else.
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

/** The glyph of the icon box: a folder marker, or the first character. */
function glyphOf(row: FileRow, size = 13) {
  if (row.isDir) {
    return <Folder size={size} strokeWidth={1.9} className="text-sky-600 dark:text-sky-400" />;
  }
  return <FileText size={size} strokeWidth={1.9} className="text-muted-foreground" />;
}

function formatFileSize(size: number | null): string | null {
  if (typeof size !== "number" || !Number.isFinite(size) || size < 0) return null;
  if (size < 1024) return `${size} B`;
  if (size < 1024 * 1024) return `${(size / 1024).toFixed(1)} KB`;
  if (size < 1024 * 1024 * 1024) return `${(size / (1024 * 1024)).toFixed(1)} MB`;
  return `${(size / (1024 * 1024 * 1024)).toFixed(2)} GB`;
}

function formatModified(modified: number | null): string | null {
  if (typeof modified !== "number" || !Number.isFinite(modified) || modified <= 0) return null;
  const ms = modified < 1e12 ? modified * 1000 : modified;
  const date = new Date(ms);
  if (Number.isNaN(date.getTime())) return null;
  return date.toLocaleString();
}

/** Returns true when a query looks like an explicit filesystem path. */
export function isDirectPathQuery(query: string): boolean {
  const trimmed = (typeof query === "string" ? query : "").trim();
  if (trimmed === "") return false;
  if (trimmed === "~" || trimmed.startsWith("~/") || trimmed.startsWith("~\\")) return true;
  if (trimmed.startsWith("/") || trimmed.startsWith("\\\\")) return true;
  return /^[a-zA-Z]:[\\/]/.test(trimmed);
}

const IMAGE_EXTENSIONS = new Set([
  "png",
  "jpg",
  "jpeg",
  "gif",
  "webp",
  "svg",
  "bmp",
  "ico",
]);

function isImageRow(row: FileRow | null): boolean {
  if (!row || row.isDir) return false;
  const name = nameOf(row);
  const dot = name.lastIndexOf(".");
  if (dot <= 0 || dot === name.length - 1) return false;
  return IMAGE_EXTENSIONS.has(name.slice(dot + 1).toLowerCase());
}

function parentDirOf(path: string): string {
  const lastSlash = Math.max(path.lastIndexOf("/"), path.lastIndexOf("\\"));
  if (lastSlash <= 0) return path;
  return path.slice(0, lastSlash);
}

function extensionLabel(row: FileRow): string {
  if (row.isDir) return kindLabel(row);
  const name = nameOf(row);
  const dot = name.lastIndexOf(".");
  if (dot > 0 && dot < name.length - 1) {
    return name.slice(dot + 1).toUpperCase();
  }
  return kindLabel(row);
}

export function FileSearch({
  rows,
  query,
  selected,
  indexed,
  authorizedRoots,
  truncated = false,
  loading,
  requestId,
  error,
  onSelect,
  onRun,
}: FileSearchProps) {
  const { visible, refused } = visibleRows(rows, query);
  const ambiguous = needsDisambiguation(visible);
  const active = clampSelection(selected, visible.length);
  const directPath = isDirectPathQuery(query);
  // The preview belongs to the list on screen: a failure or a missing listing
  // shows its notice and nothing else, so no stale row may be previewed.
  const listed = indexed > 0 && !error && visible.length > 0;
  const current = listed ? visible[active] ?? null : null;
  const [previewState, setPreviewState] = useState<{ path: string; url: string | null }>({
    path: "",
    url: null,
  });
  const currentPath = current && isImageRow(current) ? current.path : "";
  useEffect(() => {
    if (!currentPath) return;
    let cancelled = false;
    void filePreviewImage(currentPath)
      .then((url) => {
        if (!cancelled) setPreviewState({ path: currentPath, url });
      })
      .catch(() => {
        if (!cancelled) setPreviewState({ path: currentPath, url: null });
      });
    return () => {
      cancelled = true;
    };
  }, [currentPath]);
  const previewUrl =
    currentPath && previewState.path === currentPath ? previewState.url : null;
  const emptyTitle =
    authorizedRoots === 0
      ? t("files.empty.noAuthorizedRootsTitle")
      : authorizedRoots !== undefined && authorizedRoots > 0
        ? t("files.empty.emptyIndexTitle")
        : t("files.empty.notIndexedTitle");
  const emptyHint =
    authorizedRoots === 0
      ? t("files.empty.noAuthorizedRootsHint")
      : authorizedRoots !== undefined && authorizedRoots > 0
        ? t("files.empty.emptyIndexHint")
        : t("files.empty.notIndexedHint");

  return (
    <section className="file-search">
      {indexed <= 0 ? (
        <EmptyState artwork="files" title={emptyTitle} hint={emptyHint} />
      ) : error ? (
        <EmptyState
          artwork="files"
          title={t("files.error.title")}
          hint={error}
          hintRole="alert"
        />
      ) : visible.length === 0 ? (
        loading ? (
          <LoadingState
            label={t("files.empty.searching")}
            hint={t("files.empty.searchingHint")}
          />
        ) : (
          <EmptyState
            artwork="files"
            title={t("files.empty.noResults")}
            hint={t("files.empty.noResultsHint")}
          />
        )
      ) : (
        <div className="grid min-h-[280px] flex-1 grid-cols-1 gap-3 py-1 sm:grid-cols-[minmax(0,0.95fr)_minmax(0,1.05fr)]">
          <div className="min-w-0 overflow-y-auto pr-1">
            <ul
              className={loading ? "results stale" : "results"}
              data-request-id={requestId}
              aria-label={t("files.listAria")}
            >
            {visible.map((row, index) => {
              const subtitle = rowSubtitle(row, ambiguous.has(row.path));
              const groupKey = dateGroupKey(row.modified) ?? (row.isDir ? "directories" : "files");
              const prevRow = index > 0 ? visible[index - 1] : null;
              const prevGroupKey = prevRow
                ? dateGroupKey(prevRow.modified) ?? (prevRow.isDir ? "directories" : "files")
                : null;
              const showGroupHeader = groupKey !== prevGroupKey;
              const groupLabel =
                groupKey === "today"
                  ? t("group.today")
                  : groupKey === "yesterday"
                    ? t("group.yesterday")
                    : groupKey === "earlier"
                      ? t("group.earlier")
                      : groupKey === "directories"
                        ? t("group.directories")
                        : t("group.files");
              return (
                <Fragment key={row.path}>
                  {showGroupHeader ? (
                    <li
                      role="presentation"
                      className="px-2.5 pt-2 pb-0.5 text-[10.5px] font-semibold uppercase tracking-[0.04em] text-faint-foreground first:pt-0.5"
                    >
                      {groupLabel}
                    </li>
                  ) : null}
                <li
                  className={index === active ? "row selected" : "row"}
                  data-index={index}
                  data-kind={kindLabel(row)}
                  onMouseEnter={() => {
                    const chosen = activation(visible, index);
                    if (chosen) onSelect(chosen.index);
                  }}
                  onClick={() => {
                    const chosen = activation(visible, index);
                    if (chosen) onRun(chosen.row, chosen.index);
                  }}
                >
                  <span className="row-icon" aria-hidden="true">
                    {glyphOf(row)}
                  </span>
                  <div className="row-main">
                    <span className="row-title">{nameOf(row)}</span>
                    {subtitle ? <span className="row-subtitle">{subtitle}</span> : null}
                  </div>
                  {index === active ? (
                    <kbd className="fd-kbd shrink-0" aria-hidden="true">
                      ↵
                    </kbd>
                  ) : (
                    <span className="row-kind">{kindLabel(row)}</span>
                  )}
                </li>
                </Fragment>
              );
            })}
            </ul>
            {truncated && !directPath ? (
              <div className="mt-1.5 px-2.5 py-1 text-[11px] text-muted-foreground">
                {t("files.notice.truncated")}
              </div>
            ) : null}
          </div>

          {current ? (
            <aside
              className="flex min-w-0 flex-col justify-between gap-3 overflow-y-auto border-l border-border/60 pl-4 pr-1"
              aria-label={t("files.preview.aria")}
            >
              <div className="space-y-3.5">
                {previewUrl ? (
                  <div className="flex max-h-[210px] items-center justify-center overflow-hidden rounded-[10px] bg-sunken/70">
                    <img
                      src={previewUrl}
                      alt={nameOf(current)}
                      className="max-h-[210px] w-full object-contain"
                    />
                  </div>
                ) : (
                  <div className="flex h-[132px] items-center justify-center rounded-[10px] bg-sunken/50">
                    <span className="row-icon h-14 w-14 rounded-[14px]" aria-hidden="true">
                      {glyphOf(current, 28)}
                    </span>
                  </div>
                )}

                <div>
                  <div className="mb-1 text-[11.5px] font-medium text-muted-foreground">
                    {t("files.preview.metadata")}
                  </div>
                  <dl className="divide-y divide-border/50 text-[12px]">
                    <div className="flex items-center justify-between gap-3 py-1.5">
                      <dt className="shrink-0 text-faint-foreground">
                        {t("files.preview.name")}
                      </dt>
                      <dd className="truncate text-right font-medium text-foreground">
                        {nameOf(current)}
                      </dd>
                    </div>
                    <div className="flex items-center justify-between gap-3 py-1.5">
                      <dt className="shrink-0 text-faint-foreground">
                        {t("files.preview.where")}
                      </dt>
                      <dd
                        className="truncate text-right text-muted-foreground"
                        title={current.path}
                      >
                        {previewPath(parentDirOf(current.path), PREVIEW_WIDTH)}
                      </dd>
                    </div>
                    <div className="flex items-center justify-between gap-3 py-1.5">
                      <dt className="shrink-0 text-faint-foreground">
                        {t("files.preview.kind")}
                      </dt>
                      <dd className="text-right font-medium text-foreground">
                        {extensionLabel(current)}
                      </dd>
                    </div>
                    {formatFileSize(current.size) ? (
                      <div className="flex items-center justify-between gap-3 py-1.5">
                        <dt className="shrink-0 text-faint-foreground">
                          {t("files.preview.size")}
                        </dt>
                        <dd className="text-right tabular-nums text-foreground">
                          {formatFileSize(current.size)}
                        </dd>
                      </div>
                    ) : null}
                    {formatModified(current.modified) ? (
                      <div className="flex items-center justify-between gap-3 py-1.5">
                        <dt className="shrink-0 text-faint-foreground">
                          {t("files.preview.modified")}
                        </dt>
                        <dd className="text-right tabular-nums text-muted-foreground">
                          {formatModified(current.modified)}
                        </dd>
                      </div>
                    ) : null}
                  </dl>
                </div>
              </div>

              <div className="border-t border-border/50 pt-2 text-[11px] text-faint-foreground">
                {t("files.preview.openHint")}
              </div>
            </aside>
          ) : null}
        </div>
      )}

      {refused > 0 ? (
        <div className="empty-hint">{t("files.refusedCount", { count: refused })}</div>
      ) : null}
    </section>
  );
}
