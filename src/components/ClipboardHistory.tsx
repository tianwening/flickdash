import { Fragment, useEffect, useMemo, useRef, useState } from "react";
import { AppWindow, Code2, File, FileText, Image as ImageIcon, Link2, Mail } from "lucide-react";
import { t } from "../i18n/i18n";
import { isActionShortcut, platformModifierKeys } from "../interaction/contract";
import * as ipc from "../ipc";
import { dateGroupKey } from "../lib/dateGroup";
import {
  CONTENT_TYPE_LABELS,
  PREVIEW_MAX_CHARS,
  clampSelection,
  classifyClipText,
  clipRows,
  contentTypeOf,
  filterClips,
  idOf,
  isPinned,
  pinnedBadge,
  previewOf,
  type ClipRow,
  type ClipboardContentType,
  type ClipboardTypeFilter,
} from "../lib/clipboardLogic";
import type { Clip } from "../types";
import { ActionPanel, type ActionItem } from "./ActionPanel";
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

export const PINNED_BADGE = pinnedBadge();

export {
  CONTENT_TYPE_LABELS,
  PREVIEW_MAX_CHARS,
  clampSelection,
  classifyClipText,
  clipRows,
  contentTypeOf,
  filterClips,
  pinnedBadge,
  previewOf,
  type ClipRow,
  type ClipboardContentType,
  type ClipboardTypeFilter,
};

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
  icon: ActionItem["icon"];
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
  /** Platform name for shortcut labels (`"macos"` or `"windows"`). */
  platform?: string;
}): ClipActionDescriptor[] {
  const { active, unpinned, total, running, hasClearAll, platform = "macos" } = input;
  const mod = platformModifierKeys(platform);
  const rows: ClipActionDescriptor[] = [];
  if (active) {
    rows.push({
      id: "restore",
      title: t("clipboard.restore"),
      icon: "open",
      section: "primary",
      shortcut: ["↩"],
      disabled: running,
      destructive: false,
    });
    rows.push({
      id: "toggle-pin",
      title: active.pinned ? t("clipboard.unpin") : t("clipboard.pin"),
      icon: active.pinned ? "unpin" : "pin",
      section: "manage",
      shortcut: [...mod, "⇧", "P"],
      disabled: running,
      destructive: false,
    });
    rows.push({
      id: "remove",
      title: t("clipboard.remove"),
      icon: "remove",
      section: "danger",
      shortcut: [...mod, "⌫"],
      disabled: running,
      destructive: true,
    });
  }
  rows.push({
    id: "clear-unpinned",
    title: t("clipboard.clearUnpinned"),
    icon: "clear",
    section: "danger",
    disabled: running || unpinned === 0,
    destructive: false,
  });
  if (hasClearAll) {
    rows.push({
      id: "clear-all",
      title: t("clipboard.clearAll"),
      icon: "remove",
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
  /** Platform name for shortcut labels (`"macos"` or `"windows"`). */
  platform?: string;
}

/** Entries can arrive without text (an image placeholder in core). */
function textOf(clip: Clip | null | undefined): string {
  if (!clip || typeof clip !== "object") return "";
  return typeof clip.text === "string" ? clip.text : "";
}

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
    platform = "macos",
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
      if (isActionShortcut(event)) {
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
    platform,
  }).map((action) => ({
    ...action,
    onSelect: () => {
      if (action.id === "clear-unpinned") onClearUnpinned();
      else if (action.id === "clear-all") onClearAll?.();
      else if (!activeRow) return;
      else if (action.id === "restore") onRun(activeRow.clip, active);
      else if (action.id === "toggle-pin") onTogglePin(activeRow.clip);
      else if (action.id === "remove") onRemove(activeRow.clip);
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
        <div className="grid min-h-0 flex-1 grid-cols-[minmax(0,1.02fr)_minmax(0,0.98fr)] grid-rows-[minmax(0,1fr)] gap-0 pt-1.5">
          <div className="relative flex min-h-0 min-w-0 flex-col">
            <ul
              ref={listScrollRef}
              data-scrollbar-inset-top="4"
              data-scrollbar-inset-bottom="52"
              className={
                running
                  ? "results stale flex min-h-0 flex-1 flex-col gap-0.5 overflow-y-auto pr-3.5 pb-[52px] [mask-image:linear-gradient(to_bottom,black_0%,black_calc(100%-48px),rgba(0,0,0,0.45)_calc(100%-20px),transparent_100%)]"
                  : "results flex min-h-0 flex-1 flex-col gap-0.5 overflow-y-auto pr-3.5 pb-[52px] [mask-image:linear-gradient(to_bottom,black_0%,black_calc(100%-48px),rgba(0,0,0,0.45)_calc(100%-20px),transparent_100%)]"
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
                    data-scrollbar-inset-top="4"
                    data-scrollbar-inset-bottom="8"
                    className={`min-h-0 flex-1 overflow-y-auto pl-1 pr-3.5 pt-1.5 pb-3 ${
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
                </div>
              )}
              <div className="flex max-h-[46%] shrink-0 flex-col pt-1.5">
                <div className="mb-1 px-2 text-[11px] font-medium text-faint-foreground">
                  {t("clipboard.preview.info")}
                </div>
                <div className="relative flex min-h-0 flex-1 flex-col">
                  <div
                    ref={infoScrollRef}
                    data-scrollbar-inset-top="2"
                    data-scrollbar-inset-bottom="2"
                    className="flex min-h-0 flex-col gap-0.5 overflow-y-auto pr-3.5 text-[12px] tabular-nums"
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
