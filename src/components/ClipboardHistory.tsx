import { Fragment, useEffect, useMemo, useRef, useState } from "react";
import { AppWindow, Code2, File, FileText, Image as ImageIcon, Link2, Mail } from "lucide-react";
import { t } from "../i18n/i18n";
import * as ipc from "../ipc";
import { dateGroupKey } from "../lib/dateGroup";
import type { Clip } from "../types";
import { ActionPanel, type ActionItem } from "./ActionPanel";
import { OverlayScrollbar } from "./OverlayScrollbar";
import { EmptyState } from "./ui/EmptyState";
import { LoadingState } from "./ui/LoadingState";

/**
 * The clipboard history view of the launcher.
 *
 * The component is a pure function of its props: the query lives in the
 * launcher input, the entries come from the `clip_history` command and the
 * keyboard is handled by `useLauncher`. Nothing here touches the system
 * clipboard, writes a log line or puts clipboard content into an attribute, a
 * URL or a search history entry — content is only ever rendered as text.
 */

/** How many code points a row preview keeps before it is cut with "…". */
export const PREVIEW_MAX_CHARS = 64;

/** The badge a pinned row carries. `null` for a row that is not pinned. */
export const PINNED_BADGE = t("clipboard.pinnedBadge");

export type ClipboardContentType = "text" | "link" | "email" | "code" | "color" | "file" | "image";
export type ClipboardTypeFilter = "all" | ClipboardContentType;

export const CONTENT_TYPE_LABELS: Record<ClipboardTypeFilter, string> = {
  all: t("clipboard.filter.all"),
  text: t("clipboard.filter.text"),
  link: t("clipboard.filter.link"),
  email: t("clipboard.filter.email"),
  code: t("clipboard.filter.code"),
  color: t("clipboard.filter.color"),
  file: t("clipboard.filter.file"),
  image: t("clipboard.filter.image"),
};

export interface ClipRow {
  clip: Clip;
  preview: string;
  pinned: boolean;
  contentType: ClipboardContentType;
  badge: string | null;
}

/**
 * One row of the action panel of the clipboard view.
 *
 * The rows are described without their callbacks, so the rule that says
 * which actions the view offers — and which of them are refused right now —
 * can be read and tested without a window.
 */
export interface ClipActionDescriptor {
  id: string;
  title: string;
  icon: string;
  section: string;
  shortcut?: string[];
  disabled: boolean;
  destructive: boolean;
}

/**
 * The actions the clipboard view offers.
 *
 * The rows of the selected entry come first: restoring it, pinning it and
 * removing it. The actions that touch every entry come after, and the ones
 * that would change nothing are refused.
 */
export function clipboardActionPlan(input: {
  /** The entry that is highlighted, if there is one. */
  active: ClipRow | null;
  /** How many entries are not pinned. */
  unpinned: number;
  /** How many entries there are. */
  total: number;
  /** True while the view is busy. */
  running: boolean;
  /** True when the view may clear every entry, pinned ones included. */
  hasClearAll: boolean;
}): ClipActionDescriptor[] {
  const { active, unpinned, total, running, hasClearAll } = input;
  const rows: ClipActionDescriptor[] = [];
  if (active) {
    rows.push({
      id: "restore",
      title: t("clipboard.restore"),
      icon: "↩",
      section: "item",
      shortcut: ["↩"],
      disabled: running,
      destructive: false,
    });
    rows.push({
      id: "toggle-pin",
      title: active.pinned ? t("clipboard.unpin") : t("clipboard.pin"),
      icon: "📌",
      section: "item",
      disabled: running,
      destructive: false,
    });
    rows.push({
      id: "remove",
      title: t("clipboard.remove"),
      icon: "⌫",
      section: "danger",
      shortcut: ["⌘", "⌫"],
      disabled: running,
      destructive: true,
    });
  }
  rows.push({
    id: "clear-unpinned",
    title: t("clipboard.clearUnpinned"),
    icon: "🧹",
    section: "danger",
    disabled: running || unpinned === 0,
    destructive: false,
  });
  if (hasClearAll) {
    rows.push({
      id: "clear-all",
      title: t("clipboard.clearAll"),
      icon: "🗑",
      section: "danger",
      disabled: running || total === 0,
      destructive: true,
    });
  }
  return rows;
}
export interface ClipboardHistoryProps {
  /** The entries the launcher fetched with `clip_history({ op: "list" })`. */
  clips: Clip[];
  /** Driven by the launcher input; the component keeps no query of its own. */
  query: string;
  selected: number;
  /** `state.simulated_clipboard`. Without it only the disabled notice shows. */
  memoryOnly: boolean;
  busy: boolean;
  error: string | null;
  onSelect: (index: number) => void;
  /** Enter: restore the entry to the in-memory clipboard. */
  onRun: (clip: Clip, index: number) => void;
  /** ⌘P or the row button. */
  onTogglePin: (clip: Clip) => void;
  /** ⌘⌫ or the row button. */
  onRemove: (clip: Clip) => void;
  onClearUnpinned: () => void;
  /** Optional active type filter tab. Defaults to `"all"`. */
  typeFilter?: ClipboardTypeFilter;
  /** Optional callback to switch type filter tabs. */
  onTypeFilterChange?: (filter: ClipboardTypeFilter) => void;
  /** Optional callback to clear all entries, including pinned ones. */
  onClearAll?: () => void;
  /** When true, the caller owns the ⌘K panel and renders it at root. */
  externalActions?: boolean;
  /** Reports the current action panel title and items to the root host. */
  onActionStateChange?: (title: string | undefined, actions: ActionItem[]) => void;
}

/** Entries can arrive without text (an image placeholder in core). */
function textOf(clip: Clip | null | undefined): string {
  if (!clip || typeof clip !== "object") return "";
  return typeof clip.text === "string" ? clip.text : "";
}

function idOf(clip: Clip | null | undefined): string {
  if (!clip || typeof clip !== "object") return "";
  return typeof clip.id === "string" ? clip.id : "";
}

function isPinned(clip: Clip): boolean {
  return clip?.pinned === true;
}

const HEX_COLOR = /^#(?:[0-9a-f]{3}|[0-9a-f]{4}|[0-9a-f]{6}|[0-9a-f]{8})$/i;
const FUNC_COLOR = /^(?:rgb|rgba|hsl|hsla)\(.+\)$/i;
const EMAIL_RE = /^[^\s@]+@[^\s@]+\.[^\s@]+$/;
const WORD_TOKEN_RE =
  /[\p{Script=Han}\p{Script=Hiragana}\p{Script=Katakana}\p{Script=Hangul}]|[^\s\p{Script=Han}\p{Script=Hiragana}\p{Script=Katakana}\p{Script=Hangul}]+/gu;

export function countClipWords(text: string): number {
  const trimmed = (typeof text === "string" ? text : "").trim();
  if (trimmed === "") return 0;
  return trimmed.match(WORD_TOKEN_RE)?.length ?? 0;
}

export function countClipLines(text: string): number {
  if (typeof text !== "string" || text === "") return 0;
  return text.split(/\r?\n/).length;
}

function formatCopiedTime(epochSeconds: number): string | null {
  if (!Number.isFinite(epochSeconds) || epochSeconds < 1_000_000_000) return null;
  const date = new Date(epochSeconds * 1000);
  if (Number.isNaN(date.getTime())) return null;
  const hh = String(date.getHours()).padStart(2, "0");
  const mm = String(date.getMinutes()).padStart(2, "0");
  const time = `${hh}:${mm}`;
  const now = new Date();
  const startOfToday = new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime();
  const startOfDate = new Date(date.getFullYear(), date.getMonth(), date.getDate()).getTime();
  const dayDiff = Math.round((startOfToday - startOfDate) / 86_400_000);
  if (dayDiff === 0) return t("clipboard.preview.today", { time });
  if (dayDiff === 1) return t("clipboard.preview.yesterday", { time });
  const yyyy = date.getFullYear();
  const mon = String(date.getMonth() + 1).padStart(2, "0");
  const dd = String(date.getDate()).padStart(2, "0");
  return `${yyyy}/${mon}/${dd} ${time}`;
}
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

/**
 * The label of an entry that carries no text.
 *
 * Core stores an image as a placeholder: a size and a fingerprint, no bytes.
 * The extra fields are read through a widening cast, so the view works with
 * both the three-field shape it was specified with and the full backend
 * entry. Without a kind the entry is simply reported as text-less.
 */
function placeholderLabel(clip: Clip): string {
  const extra = clip as { kind?: unknown; byteSize?: unknown; byte_size?: unknown };
  const size = Number(extra.byteSize ?? extra.byte_size ?? NaN);
  if (extra.kind !== "image") return t("clipboard.noText");
  return Number.isFinite(size) && size > 0
    ? t("clipboard.imageSize", { size })
    : t("clipboard.imagePlaceholder");
}

/** Characters that would break the single-line row or stay invisible. */
const FLATTEN = /[\p{Cc}\p{Cf}\p{Zl}\p{Zp}]/gu;

/**
 * One single-line preview of a clipboard entry.
 *
 * Newlines, tabs and other control or format characters become spaces so a row
 * can never grow taller or hide content, and the result is cut to `maxChars`
 * code points with a trailing ellipsis. A `maxChars` of zero (or anything that
 * is not a usable number) means "do not cut", which keeps the helper available
 * for a full-text view later on. Surrogate pairs are never split.
 */
export function previewOf(text: string, maxChars: number): string {
  const source = typeof text === "string" ? text : "";
  const flat = source.replace(FLATTEN, " ").trim();
  const chars = Array.from(flat);
  const limit = Number.isFinite(maxChars) ? Math.trunc(maxChars as number) : 0;
  if (limit <= 0 || chars.length <= limit) return flat;
  return `${chars.slice(0, limit - 1).join("")}…`;
}

/**
 * The identity used to drop a duplicate row.
 *
 * Core derives the id from the content hash, so equal content already shares
 * one id and repeated copies move to the top instead of being stored twice.
 * The text is used as the key as well: two rows that show the same content are
 * one row for the user, even if a caller ever handed over two ids. Entries
 * without text fall back to the id, so two different images are never merged.
 */
function contentKey(clip: Clip): string {
  const text = textOf(clip);
  return text === "" ? `id:${idOf(clip)}` : `text:${text}`;
}

/**
 * The entries with duplicates removed, keeping the position of the first one.
 *
 * Should a caller ever hand over the same content twice, the pinned copy is
 * the one that stays: the user's explicit "keep this" must not be hidden by an
 * unpinned twin of the same text.
 */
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

/**
 * The entries that match a query, in display order.
 *
 * Matching is a case-insensitive substring test against both the full text and
 * the preview, so a hit behind the cut is still found. An empty query returns
 * everything; a non-empty one is used exactly as typed, because a space can be
 * part of the content the user is looking for.
 *
 * Pinned entries come first, and inside both groups the order core sent is
 * kept: core already sorts by pinned and last use, so re-sorting here would
 * only fight the backend. The partition is stable, never a re-order.
 */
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
      badge: pinned ? PINNED_BADGE : null,
    };
  });
}

/**
 * The row index that is safe to highlight.
 *
 * Removing an entry shrinks the list under the launcher's selection, so an
 * index that points past the end is pulled back to the last row instead of
 * leaving nothing selected. A negative or unusable index selects the first
 * row, and an empty list always selects row zero.
 */
export function clampSelection(index: number, count: number): number {
  const total = Number.isFinite(count) ? Math.trunc(count as number) : 0;
  if (total <= 0) return 0;
  const raw = Number(index);
  if (Number.isNaN(raw) || raw <= 0) return 0;
  // Covers Infinity as well as any index past the end of the list.
  if (raw >= total) return total - 1;
  return Math.trunc(raw);
}

/** One row of the list, with the pointer actions next to it. */
function ClipHistoryRow(props: {
  row: ClipRow;
  index: number;
  selected: boolean;
  previewUrl?: string | null;
  dimensions?: { width: number; height: number } | null;
  onImageDimensions?: (id: string, width: number, height: number) => void;
  onSelect: (index: number) => void;
  onRun: (clip: Clip, index: number) => void;
}) {
  const { row, index, selected, previewUrl, dimensions, onImageDimensions, onSelect, onRun } = props;
  const isImage = row.contentType === "image";
  const rowTitle =
    row.preview !== ""
      ? row.preview
      : isImage && dimensions
        ? t("clipboard.imageDimensions", { width: dimensions.width, height: dimensions.height })
        : placeholderLabel(row.clip);
  return (
    <li
      className={selected ? "row selected" : "row"}
      data-index={index}
      role="option"
      aria-selected={selected}
      onMouseEnter={() => onSelect(index)}
      onClick={() => onRun(row.clip, index)}
    >
      <span className="row-icon" aria-hidden="true">
        {isImage && previewUrl ? (
          <img
            src={previewUrl}
            alt=""
            className="h-6 w-6 shrink-0 rounded-[5px] border border-border object-cover"
            onLoad={(event) => {
              const { naturalWidth, naturalHeight } = event.currentTarget;
              if (naturalWidth > 0 && naturalHeight > 0 && onImageDimensions) {
                onImageDimensions(row.clip.id, naturalWidth, naturalHeight);
              }
            }}
          />
        ) : row.pinned ? (
          "📌"
        ) : (
          typeIcon(row.contentType, textOf(row.clip))
        )}
      </span>
      <div className="row-main">
        <span className="row-title">{rowTitle}</span>
      </div>
      {row.badge ? <span className="row-kind">{row.badge}</span> : null}
    </li>
  );
}

/**
 * The clipboard history panel.
 *
 * Rows carry `data-index` so the launcher can scroll the selected one into
 * view, exactly like `ResultList`. Keyboard handling stays in `useLauncher`;
 * the buttons here are the pointer path to the same callbacks.
 */
export function ClipboardHistory(props: ClipboardHistoryProps) {
  const {
    clips,
    query,
    selected,
    memoryOnly,
    busy,
    error,
    onSelect,
    onRun,
    onTogglePin,
    onRemove,
    onClearUnpinned,
    typeFilter,
    onClearAll,
    externalActions = false,
    onActionStateChange,
  } = props;
  const [localFilter] = useState<ClipboardTypeFilter>("all");
  const [actionsOpen, setActionsOpen] = useState(false);
  const [imagePreviews, setImagePreviews] = useState<Record<string, string | null>>({});
  const [imageDimensions, setImageDimensions] = useState<
    Record<string, { width: number; height: number }>
  >({});
  const [previewHasMoreBelow, setPreviewHasMoreBelow] = useState(false);
  const listScrollRef = useRef<HTMLUListElement | null>(null);
  const textPreviewRef = useRef<HTMLDivElement | null>(null);
  const infoScrollRef = useRef<HTMLDivElement | null>(null);
  const activeFilter = typeFilter ?? localFilter;
  const running = busy === true;
  const enabled = memoryOnly === true;

  useEffect(() => {
    if (!enabled || externalActions) return;
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.isComposing) return;
      if (!(event.metaKey || event.ctrlKey)) return;
      const key = event.key.toLowerCase();
      if (key === "k") {
        event.preventDefault();
        event.stopPropagation();
        setActionsOpen((prev) => !prev);
      }
    };
    window.addEventListener("keydown", onKeyDown, true);
    return () => window.removeEventListener("keydown", onKeyDown, true);
  }, [enabled, externalActions]);

  const rows = useMemo(
    () => (enabled ? clipRows(clips, query, activeFilter) : []),
    [enabled, clips, query, activeFilter],
  );
  const active = clampSelection(selected, rows.length);
  const filtered = (typeof query === "string" && query !== "") || activeFilter !== "all";
  const unpinned = enabled
    ? (Array.isArray(clips) ? clips : []).filter((clip) => !isPinned(clip)).length
    : 0;
  const totalCount = enabled && Array.isArray(clips) ? clips.length : 0;
  const activeRow = rows[active] ?? null;

  useEffect(() => {
    if (!enabled) return;
    const pendingIds = rows
      .filter(
        (row) =>
          row.contentType === "image" &&
          !row.clip.previewDataUrl &&
          row.clip.id !== "" &&
          !(row.clip.id in imagePreviews),
      )
      .map((row) => row.clip.id);
    if (pendingIds.length === 0) return;
    let cancelled = false;
    for (const id of pendingIds) {
      ipc
        .clipImagePreview(id)
        .then((dataUrl) => {
          if (!cancelled) {
            setImagePreviews((prev) => (id in prev ? prev : { ...prev, [id]: dataUrl }));
          }
        })
        .catch(() => {
          if (!cancelled) {
            setImagePreviews((prev) => (id in prev ? prev : { ...prev, [id]: null }));
          }
        });
    }
    return () => {
      cancelled = true;
    };
  }, [enabled, rows, imagePreviews]);

  const handleImageDimensions = (id: string, width: number, height: number) => {
    setImageDimensions((prev) => {
      const existing = prev[id];
      if (existing && existing.width === width && existing.height === height) return prev;
      return { ...prev, [id]: { width, height } };
    });
  };

  const activePreviewUrl =
    activeRow?.contentType === "image"
      ? activeRow.clip.previewDataUrl ?? imagePreviews[activeRow.clip.id] ?? null
      : null;
  const activeDimensions =
    activeRow?.contentType === "image" ? imageDimensions[activeRow.clip.id] ?? null : null;
  const activeByteSize = (() => {
    if (!activeRow || activeRow.contentType !== "image") return null;
    const extra = activeRow.clip as { byteSize?: unknown; byte_size?: unknown; size?: unknown };
    const raw = extra.byteSize ?? extra.byte_size ?? extra.size;
    return typeof raw === "number" && Number.isFinite(raw) ? raw : null;
  })();
  const activeText = activeRow ? textOf(activeRow.clip) : "";
  const activeIsImage = activeRow?.contentType === "image";
  const activeClipId = activeRow?.clip.id ?? "";

  useEffect(() => {
    if (infoScrollRef.current) {
      infoScrollRef.current.scrollTop = 0;
    }
    const el = textPreviewRef.current;
    if (!el || activeIsImage) {
      setPreviewHasMoreBelow(false);
      return;
    }
    el.scrollTop = 0;
    const update = () => {
      const remaining = el.scrollHeight - el.clientHeight - el.scrollTop;
      setPreviewHasMoreBelow(remaining > 6);
    };
    update();
    el.addEventListener("scroll", update, { passive: true });
    const observer =
      typeof ResizeObserver !== "undefined" ? new ResizeObserver(update) : null;
    observer?.observe(el);
    return () => {
      el.removeEventListener("scroll", update);
      observer?.disconnect();
    };
  }, [activeClipId, activeIsImage, activeText]);
  const activeInfoRows = useMemo(() => {
    if (!activeRow) return [];
    const sourceName = activeRow.clip.source?.process_name?.trim() || "";
    const items: Array<{ key: string; label: string; value: string; hasSourceIcon?: boolean }> = [
      {
        key: "source",
        label: t("clipboard.preview.source"),
        value: sourceName || t("clipboard.preview.sourceUnknown"),
        hasSourceIcon: sourceName.length > 0,
      },
      {
        key: "type",
        label: t("clipboard.preview.type"),
        value: CONTENT_TYPE_LABELS[activeRow.contentType],
      },
    ];
    if (activeRow.contentType === "image") {
      if (activeDimensions) {
        items.push({
          key: "dimensions",
          label: t("clipboard.preview.dimensions"),
          value: `${activeDimensions.width} × ${activeDimensions.height}`,
        });
      }
      if (activeByteSize !== null) {
        items.push({
          key: "size",
          label: t("clipboard.preview.size"),
          value: formatBytes(activeByteSize),
        });
      }
    } else if (activeRow.contentType === "file") {
      const fileCount = activeText
        .split(/\r?\n/)
        .map((line) => line.trim())
        .filter(Boolean).length;
      items.push({
        key: "files",
        label: t("clipboard.preview.files"),
        value: String(fileCount),
      });
      items.push({
        key: "chars",
        label: t("clipboard.preview.chars"),
        value: String(Array.from(activeText).length),
      });
    } else {
      const charCount = Array.from(activeText).length;
      const wordCount = countClipWords(activeText);
      const lineCount = countClipLines(activeText);
      items.push({
        key: "chars",
        label: t("clipboard.preview.chars"),
        value: String(charCount),
      });
      items.push({
        key: "words",
        label: t("clipboard.preview.words"),
        value: String(wordCount),
      });
      if (lineCount > 1) {
        items.push({
          key: "lines",
          label: t("clipboard.preview.lines"),
          value: String(lineCount),
        });
      }
    }
    const copiedTimestamp = activeRow.clip.lastUsed || activeRow.clip.createdAt;
    const copiedLabel = formatCopiedTime(copiedTimestamp);
    if (copiedLabel) {
      items.push({
        key: "copied",
        label: t("clipboard.preview.copied"),
        value: copiedLabel,
      });
    }
    return items;
  }, [activeByteSize, activeDimensions, activeRow, activeText]);

  // The rows of the panel are described by a pure function, so the rule that
// says which actions are offered can be read without a window; only the
// callbacks are added here.
  const panelActions: ActionItem[] = clipboardActionPlan({
    active: activeRow,
    unpinned,
    total: totalCount,
    running,
    hasClearAll: typeof onClearAll === "function",
  }).map((action) => ({
    ...action,
    onSelect: () => {
      if (!activeRow) return;
      if (action.id === "restore") onRun(activeRow.clip, active);
      else if (action.id === "toggle-pin") onTogglePin(activeRow.clip);
      else if (action.id === "remove") onRemove(activeRow.clip);
      else if (action.id === "clear-unpinned") onClearUnpinned();
      else if (action.id === "clear-all") onClearAll?.();
    },
  }));

  const panelTitle = activeRow
    ? activeRow.preview === ""
      ? placeholderLabel(activeRow.clip)
      : activeRow.preview
    : undefined;

  useEffect(() => {
    if (!externalActions || !onActionStateChange) return;
    if (!enabled) {
      onActionStateChange(undefined, []);
      return;
    }
    onActionStateChange(panelTitle, panelActions);
  });

  if (!enabled) {
    return (
      <section className="clip-history" aria-busy={false}>
        <EmptyState
          artwork="clipboard"
          title={t("clipboard.disabledTitle")}
          hint={t("clipboard.disabledHint")}
        />
      </section>
    );
  }

  return (
    <section className="clip-history" aria-busy={running}>
      {error ? (
        <p className="rounded-control border border-destructive/30 bg-destructive/10 px-3 py-2 text-[12px] text-destructive" role="alert">
          {error}
        </p>
      ) : null}

      {rows.length === 0 ? (
        running ? (
          <LoadingState label={t("clipboard.loading")} />
        ) : (
          <EmptyState
            artwork="clipboard"
            title={filtered ? t("clipboard.emptyFiltered") : t("clipboard.empty")}
            hint={filtered ? t("clipboard.emptyFilteredHint") : t("clipboard.emptyHint")}
          />
        )
      ) : (
        <div className="grid min-h-0 flex-1 grid-cols-[minmax(0,1.02fr)_minmax(0,0.98fr)] grid-rows-[minmax(0,1fr)] gap-3 pt-1.5">
          <div className="relative flex min-h-0 min-w-0 flex-col">
            <ul
              ref={listScrollRef}
              className={
                running
                  ? "results stale flex min-h-0 flex-1 flex-col gap-0.5 overflow-y-auto pr-1 pb-[52px] [scrollbar-width:none] [&::-webkit-scrollbar]:hidden [mask-image:linear-gradient(to_bottom,black_0%,black_calc(100%-48px),rgba(0,0,0,0.45)_calc(100%-20px),transparent_100%)]"
                  : "results flex min-h-0 flex-1 flex-col gap-0.5 overflow-y-auto pr-1 pb-[52px] [scrollbar-width:none] [&::-webkit-scrollbar]:hidden [mask-image:linear-gradient(to_bottom,black_0%,black_calc(100%-48px),rgba(0,0,0,0.45)_calc(100%-20px),transparent_100%)]"
              }
              role="listbox"
              aria-label={t("clipboard.listAria")}
            >
              {rows.map((row, index) => {
                const groupKey = row.clip.pinned
                  ? "pinned"
                  : dateGroupKey(row.clip.lastUsed || row.clip.createdAt);
                const prevRow = index > 0 ? rows[index - 1] : null;
                const prevGroupKey = prevRow
                  ? prevRow.clip.pinned
                    ? "pinned"
                    : dateGroupKey(prevRow.clip.lastUsed || prevRow.clip.createdAt)
                  : null;
                const showGroupHeader = groupKey !== null && groupKey !== prevGroupKey;
                const groupLabel =
                  groupKey === "pinned"
                    ? t("group.pinned")
                    : groupKey === "today"
                      ? t("group.today")
                      : groupKey === "yesterday"
                        ? t("group.yesterday")
                        : groupKey === "earlier"
                          ? t("group.earlier")
                          : null;
                const rowKey =
                  idOf(row.clip) ||
                  `${row.clip.createdAt}-${row.clip.byteSize}-${textOf(row.clip).slice(0, 32)}`;
                return (
                  <Fragment key={rowKey}>
                    {showGroupHeader && groupLabel ? (
                      <li
                        role="presentation"
                        className="px-2.5 pt-2 pb-0.5 text-[10.5px] font-semibold uppercase tracking-[0.04em] text-faint-foreground first:pt-0.5"
                      >
                        {groupLabel}
                      </li>
                    ) : null}
                    <ClipHistoryRow
                      row={row}
                      index={index}
                      selected={index === active}
                      previewUrl={
                        row.contentType === "image"
                          ? row.clip.previewDataUrl ?? imagePreviews[row.clip.id] ?? null
                          : null
                      }
                      dimensions={
                        row.contentType === "image" ? imageDimensions[row.clip.id] ?? null : null
                      }
                      onImageDimensions={handleImageDimensions}
                      onSelect={onSelect}
                      onRun={onRun}
                    />
                  </Fragment>
                );
              })}
            </ul>
            <OverlayScrollbar scrollRef={listScrollRef} resetKey={activeFilter} bottomInset={52} topInset={4} />
          </div>
          {activeRow ? (
            <aside
              className="flex min-h-0 min-w-0 flex-col overflow-hidden border-l border-border/70 pl-3.5 pr-1.5 pb-[46px]"
              aria-label={t("clipboard.preview.title")}
            >
              {activeIsImage ? (
                <div className="relative min-h-0 flex-1 overflow-hidden">
                  <div className="absolute inset-0 flex items-center justify-center px-1 pt-1 pb-2">
                    {activePreviewUrl ? (
                      <img
                        src={activePreviewUrl}
                        alt={t("clipboard.preview.imageAlt")}
                        className="max-h-full max-w-full rounded-lg border border-border bg-sunken/40 object-contain"
                      />
                    ) : (
                      <div className="text-center text-[12.5px] leading-relaxed text-muted-foreground">
                        {t("clipboard.preview.imageNote")}
                      </div>
                    )}
                  </div>
                </div>
              ) : (
                <div className="relative flex min-h-0 flex-1 flex-col">
                  <div
                    ref={textPreviewRef}
                    className={`min-h-0 flex-1 overflow-y-auto px-1 pt-1.5 pb-3 [scrollbar-width:none] [&::-webkit-scrollbar]:hidden ${
                      previewHasMoreBelow
                        ? "[mask-image:linear-gradient(to_bottom,black_0%,black_calc(100%-34px),transparent_100%)]"
                        : ""
                    }`}
                  >
                    {activeRow.contentType === "color" ? (
                      <div
                        className="mb-2.5 h-[72px] rounded-lg border border-border"
                        style={{ backgroundColor: activeText.trim() }}
                      />
                    ) : null}
                    <div
                      className={
                        activeRow.contentType === "code" || activeRow.contentType === "color"
                          ? "whitespace-pre-wrap break-words font-mono text-[12px] leading-relaxed text-foreground"
                          : "whitespace-pre-wrap break-words text-[13px] leading-relaxed text-foreground"
                      }
                    >
                      {activeText || placeholderLabel(activeRow.clip)}
                    </div>
                  </div>
                  <OverlayScrollbar
                    scrollRef={textPreviewRef}
                    resetKey={activeClipId}
                    bottomInset={8}
                    topInset={4}
                  />
                </div>
              )}
              <div className="flex max-h-[46%] shrink-0 flex-col pt-1.5">
                <div className="mb-1 px-2 text-[11px] font-medium text-faint-foreground">
                  {t("clipboard.preview.info")}
                </div>
                <div className="relative flex min-h-0 flex-1 flex-col">
                  <div
                    ref={infoScrollRef}
                    className="flex min-h-0 flex-col gap-0.5 overflow-y-auto text-[12px] tabular-nums [scrollbar-width:none] [&::-webkit-scrollbar]:hidden"
                  >
                    {activeInfoRows.map((item, rowIndex) => (
                      <div
                        key={item.key}
                        className={`flex shrink-0 items-center justify-between gap-3 rounded-md px-2 py-[3.5px] ${
                          rowIndex % 2 === 0 ? "bg-sunken/75" : ""
                        }`}
                      >
                        <span className="shrink-0 text-muted-foreground">{item.label}</span>
                        <span className="inline-flex min-w-0 items-center gap-1.5 truncate font-medium text-foreground">
                          {item.hasSourceIcon ? (
                            <AppWindow
                              size={12.5}
                              strokeWidth={1.9}
                              className="shrink-0 text-faint-foreground"
                              aria-hidden="true"
                            />
                          ) : null}
                          <span className="truncate">{item.value}</span>
                        </span>
                      </div>
                    ))}
                  </div>
                  <OverlayScrollbar
                    scrollRef={infoScrollRef}
                    resetKey={activeClipId}
                    bottomInset={2}
                    topInset={2}
                  />
                </div>
              </div>
            </aside>
          ) : null}
        </div>
      )}
      {!externalActions ? (
        <ActionPanel
          open={actionsOpen}
          title={panelTitle}
          actions={panelActions}
          onClose={() => setActionsOpen(false)}
        />
      ) : null}
    </section>
  );
}
function typeIcon(type: ClipboardContentType, text: string) {
  if (type === "color") {
    return (
      <span
        className="inline-block h-[22px] w-[22px] shrink-0 rounded-md border border-border"
        style={{ backgroundColor: text.trim() }}
        aria-hidden="true"
      />
    );
  }
  const tone: Record<Exclude<ClipboardContentType, "color">, string> = {
    text: "bg-slate-500/10 text-slate-600 dark:text-slate-300",
    link: "bg-blue-500/12 text-blue-600 dark:text-blue-400",
    email: "bg-violet-500/12 text-violet-600 dark:text-violet-400",
    code: "bg-emerald-500/12 text-emerald-700 dark:text-emerald-400",
    file: "bg-sky-500/12 text-sky-700 dark:text-sky-400",
    image: "bg-amber-500/12 text-amber-700 dark:text-amber-400",
  };
  const icon = (() => {
    switch (type) {
      case "text":
        return <FileText size={13} strokeWidth={1.9} />;
      case "link":
        return <Link2 size={13} strokeWidth={1.9} />;
      case "email":
        return <Mail size={13} strokeWidth={1.9} />;
      case "code":
        return <Code2 size={13} strokeWidth={1.9} />;
      case "file":
        return <File size={13} strokeWidth={1.9} />;
      case "image":
        return <ImageIcon size={13} strokeWidth={1.9} />;
    }
  })();
  return (
    <span
      className={`inline-flex h-[22px] w-[22px] shrink-0 items-center justify-center rounded-[6px] ${tone[type]}`}
      aria-hidden="true"
    >
      {icon}
    </span>
  );
}

function formatBytes(size: number): string {
  if (!Number.isFinite(size) || size < 0) return "—";
  if (size < 1000) return `${Math.trunc(size)} B`;
  if (size < 1000 * 1000) return `${Math.trunc(size / 1000)} kB`;
  return `${(size / (1000 * 1000)).toFixed(2)} MB`;
}
