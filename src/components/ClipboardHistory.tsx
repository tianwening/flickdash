import { useEffect, useState } from "react";
import { t } from "../i18n/i18n";
import * as ipc from "../ipc";
import type { Clip } from "../types";
import { ActionPanel, type ActionItem } from "./ActionPanel";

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
  const activeFilter = typeFilter ?? localFilter;
  const running = busy === true;

  useEffect(() => {
    if (memoryOnly !== true || externalActions) return;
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
  }, [externalActions, memoryOnly]);

  if (memoryOnly !== true) {
    return (
      <section className="clip-history" aria-busy={false}>
        <div className="empty">
          <div className="empty-title">{t("clipboard.disabledTitle")}</div>
          <div className="empty-hint">{t("clipboard.disabledHint")}</div>
        </div>
      </section>
    );
  }

  const rows = clipRows(clips, query, activeFilter);
  const active = clampSelection(selected, rows.length);
  const filtered = (typeof query === "string" && query !== "") || activeFilter !== "all";
  const unpinned = (Array.isArray(clips) ? clips : []).filter((clip) => !isPinned(clip)).length;
  const totalCount = Array.isArray(clips) ? clips.length : 0;
  const activeRow = rows[active] ?? null;

  useEffect(() => {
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
  }, [rows, imagePreviews]);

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
    onActionStateChange(panelTitle, panelActions);
  });

  return (
    <section className="clip-history" aria-busy={running}>
      {error ? (
        <p className="rounded-control border border-destructive/30 bg-destructive/10 px-3 py-2 text-[12px] text-destructive" role="alert">
          {error}
        </p>
      ) : null}

      {rows.length === 0 ? (
        <div className="empty">
          <div className="empty-title">
            {filtered ? t("clipboard.emptyFiltered") : t("clipboard.empty")}
          </div>
          <div className="empty-hint">
            {filtered
              ? t("clipboard.emptyFilteredHint")
              : t("clipboard.emptyHint")}
          </div>
        </div>
      ) : (
        <div className="grid max-h-[390px] min-h-[280px] grid-cols-[minmax(0,1.02fr)_minmax(0,0.98fr)] gap-3 px-3.5 pt-2.5 pb-3">
          <ul
            className={
              running
                ? "results stale flex min-w-0 flex-col gap-0.5 overflow-y-auto pr-1"
                : "results flex min-w-0 flex-col gap-0.5 overflow-y-auto pr-1"
            }
            role="listbox"
            aria-label={t("clipboard.listAria")}
          >
            {rows.map((row, index) => (
              <ClipHistoryRow
                key={idOf(row.clip) === "" ? `row-${index}` : idOf(row.clip)}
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
            ))}
          </ul>
          {activeRow ? (
            <aside
              className="flex min-w-0 flex-col gap-3 overflow-y-auto rounded-[11px] border border-border bg-elevated p-4"
              aria-label={t("clipboard.preview.title")}
            >
              {activeRow.contentType === "color" ? (
                <div
                  className="h-[76px] rounded-lg border border-border"
                  style={{ backgroundColor: textOf(activeRow.clip).trim() }}
                />
              ) : null}
              {activeRow.contentType === "image" && activePreviewUrl ? (
                <img
                  src={activePreviewUrl}
                  alt={t("clipboard.preview.imageAlt")}
                  className="max-h-[160px] w-full rounded-lg border border-border object-contain bg-sunken/50"
                />
              ) : null}
              <div
                className={
                  activeRow.contentType === "code"
                    ? "flex-1 whitespace-pre-wrap break-words font-mono text-[12px] leading-relaxed"
                    : "flex-1 whitespace-pre-wrap break-words text-[13px] leading-relaxed"
                }
              >
                {activeRow.contentType === "image"
                  ? activePreviewUrl
                    ? null
                    : t("clipboard.preview.imageNote")
                  : textOf(activeRow.clip) || placeholderLabel(activeRow.clip)}
              </div>
              <div className="flex flex-wrap items-center gap-1.5 border-t border-border pt-2">
                <button
                  type="button"
                  disabled={running}
                  onClick={() => {
                    ipc
                      .clipRestoreAndPaste(activeRow.clip.id)
                      .catch(() => onRun(activeRow.clip, active));
                  }}
                  className="rounded-md bg-accent px-2.5 py-1 text-[11px] font-medium text-accent-foreground disabled:opacity-50"
                >
                  {t("clipboard.restoreAndPaste")}
                </button>
                <button
                  type="button"
                  disabled={running}
                  onClick={() => onTogglePin(activeRow.clip)}
                  className="rounded-md border border-border px-2 py-1 text-[11px] text-foreground hover:bg-sunken disabled:opacity-50"
                >
                  {activeRow.pinned ? t("clipboard.unpin") : t("clipboard.pin")}
                </button>
                <button
                  type="button"
                  disabled={running}
                  onClick={() => onRemove(activeRow.clip)}
                  className="rounded-md border border-border px-2 py-1 text-[11px] text-destructive hover:bg-destructive/10 disabled:opacity-50"
                >
                  {t("clipboard.remove")}
                </button>
              </div>
              <div className="flex flex-col gap-1.5 border-t border-border pt-2.5 text-[12px] tabular-nums">
                <div className="flex justify-between gap-2 rounded-md bg-sunken/70 px-1.5 py-0.5">
                  <span className="text-muted-foreground">{t("clipboard.preview.source")}</span>
                  <span className="truncate">
                    {activeRow.clip.source?.process_name || t("clipboard.preview.sourceUnknown")}
                  </span>
                </div>
                <div className="flex justify-between gap-2 rounded-md bg-sunken/70 px-1.5 py-0.5">
                  <span className="text-muted-foreground">{t("clipboard.preview.type")}</span>
                  <span>{CONTENT_TYPE_LABELS[activeRow.contentType]}</span>
                </div>
                {activeRow.contentType === "image" && activeDimensions ? (
                  <div className="flex justify-between gap-2 rounded-md bg-sunken/70 px-1.5 py-0.5">
                    <span className="text-muted-foreground">{t("clipboard.preview.dimensions")}</span>
                    <span>{`${activeDimensions.width}×${activeDimensions.height}`}</span>
                  </div>
                ) : null}
                {activeRow.contentType === "image" && activeByteSize !== null ? (
                  <div className="flex justify-between gap-2 rounded-md bg-sunken/70 px-1.5 py-0.5">
                    <span className="text-muted-foreground">{t("clipboard.preview.size")}</span>
                    <span>{formatBytes(activeByteSize)}</span>
                  </div>
                ) : (
                  <div className="flex justify-between gap-2 rounded-md bg-sunken/70 px-1.5 py-0.5">
                    <span className="text-muted-foreground">{t("clipboard.preview.chars")}</span>
                    <span>{textOf(activeRow.clip).length}</span>
                  </div>
                )}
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
  const glyph: Record<Exclude<ClipboardContentType, "color">, string> = {
    text: "T",
    link: "↗",
    email: "@",
    code: "</>",
    file: "📄",
    image: "▣",
  };
  const tone: Record<Exclude<ClipboardContentType, "color">, string> = {
    text: "text-muted-foreground",
    link: "text-blue-600",
    email: "text-violet-600",
    code: "text-[9px] text-emerald-600",
    file: "text-sky-600",
    image: "text-amber-600",
  };
  return (
    <span
      className={`inline-flex h-[22px] w-[22px] shrink-0 items-center justify-center rounded-md bg-sunken text-[11px] font-semibold ${tone[type]}`}
      aria-hidden="true"
    >
      {glyph[type]}
    </span>
  );
}

function formatBytes(size: number): string {
  if (!Number.isFinite(size) || size < 0) return "—";
  if (size < 1000) return `${Math.trunc(size)} B`;
  if (size < 1000 * 1000) return `${Math.trunc(size / 1000)} kB`;
  return `${(size / (1000 * 1000)).toFixed(2)} MB`;
}
