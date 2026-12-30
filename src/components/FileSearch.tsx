import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useI18n } from "../i18n/i18n";
import { useVirtualRows, type VirtualRow } from "../hooks/useVirtualRows";
import {
  fileMediaUrl,
  filePreviewDocument,
  filePreviewImage,
  filePreviewText,
  fileVideoPoster,
} from "../ipc";
import { dateGroupKey } from "../lib/dateGroup";
import {
  PATH_WIDTH,
  PREVIEW_WIDTH,
  acceptRows,
  activation,
  clampSelection,
  extensionOf,
  fileRows,
  filterKindOf,
  isDirectPathQuery,
  isDisplayable,
  isSafeName,
  isSafePath,
  kindIdOf,
  kindLabel,
  nameOf,
  needsDisambiguation,
  formatDisplayPath,
  onScreenVideoPaths,
  parentPath,
  partitionRows,
  previewKindOf,
  previewPath,
  rowSubtitle,
  visibleRows,
  type FileRow,
  type FileKindId,
  type FilePreviewKind,
} from "../lib/fileSearchLogic";
import {
  shouldPrefetchFilePage,
  viewportBottomGap,
} from "../lib/filePaging";
import { FileKindIcon } from "./icons/FileKindIcon";
import { EmptyState } from "./ui/EmptyState";
import { LoadingState } from "./ui/LoadingState";
import {
  primeVideoCover,
  VIDEO_POSTER_DELAY_MS,
  VIDEO_POSTER_WARM_DELAY_MS,
  VIDEO_POSTER_WARM_LIMIT,
  VIDEO_PRELOAD,
} from "../lib/videoPreview";

/** Let a cover the user is waiting for take the single generation slot. */
const WARM_POLL_MS = 40;
const WARM_GAP_MS = 60;
/** Forget earlier pre-warms once this many paths piled up in one session. */
const WARM_REMEMBER_LIMIT = 400;

export {
  PATH_WIDTH,
  PREVIEW_WIDTH,
  acceptRows,
  activation,
  clampSelection,
  extensionOf,
  fileRows,
  filterKindOf,
  isDirectPathQuery,
  isDisplayable,
  isSafeName,
  isSafePath,
  kindIdOf,
  kindLabel,
  nameOf,
  needsDisambiguation,
  parentPath,
  partitionRows,
  previewKindOf,
  previewPath,
  rowSubtitle,
  type FileRow,
  type FileKindId,
  type FilePreviewKind,
};

export interface FileSearchProps {
  rows: FileRow[];
  query: string;
  selected: number;
  navigation?: number;
  /** Changes only when a new query or filter needs the list to restart at the top. */
  listKey?: string;
  /** The entries the file index (or injected listing) produced. Zero means empty. */
  indexed: number;
  /** Number of authorized root directories, if reported by the backend. */
  authorizedRoots?: number;
  loading: boolean;
  /** True when the backend already filtered, matched and ordered `rows`. */
  paged?: boolean;
  /** True when another backend page can be requested. */
  hasMore?: boolean;
  /** True while a page after the first is in flight. */
  loadingMore?: boolean;
  /** Complete matching row count, when the backend reports it. */
  total?: number | null;
  /** Error of the last page request; loaded rows stay visible. */
  loadMoreError?: string | null;
  /** Counts the search requests, so a late answer can be dropped. */
  requestId: number;
  error: string | null;
  onSelect: (index: number) => void;
  /** Enter. The controller decides what happens; today it previews the path. */
  onRun: (row: FileRow, index: number) => void;
  onLoadMore?: () => void;
  onRetryLoadMore?: () => void;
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

export type FilePreviewData =
  | { kind: "image"; url: string }
  | { kind: "text" | "document"; content: string; truncated: boolean }
  | { kind: "unavailable" };

export interface FilePreviewBodyProps {
  row: FileRow;
  previewKind: FilePreviewKind;
  data: FilePreviewData | null;
  mediaUrl?: string | null;
  videoPosterUrl?: string | null;
  mediaFailed?: boolean;
  onMediaError?: () => void;
}

const PREVIEW_STAGE_CLASS =
  "h-[148px] w-full overflow-hidden rounded-[10px]";

function PreviewPlaceholder({ row, label }: { row: FileRow; label?: string }) {
  return (
    <div
      className={`flex flex-col items-center justify-center gap-1.5 bg-sunken/40 px-3 text-center ${PREVIEW_STAGE_CLASS}`}
    >
      <span className="row-icon h-12 w-12 rounded-[12px]" aria-hidden="true">
        <FileKindIcon kind={kindIdOf(row)} size={24} />
      </span>
      {label ? (
        <span className="text-[11px] leading-snug text-faint-foreground">{label}</span>
      ) : null}
    </div>
  );
}

/**
 * The content part of the file preview. It is presentational so the same
 * markup can be rendered for every preview state, including from tests.
 */
export function FilePreviewBody({
  row,
  previewKind,
  data,
  mediaUrl,
  videoPosterUrl,
  mediaFailed,
  onMediaError,
}: FilePreviewBodyProps) {
  const { t } = useI18n();
  if (previewKind === "none" || previewKind === "unsupported") {
    return <PreviewPlaceholder row={row} label={t("files.preview.unavailable")} />;
  }
  if (previewKind === "directory") {
    return <PreviewPlaceholder row={row} />;
  }
  const unavailable = <PreviewPlaceholder row={row} label={t("files.preview.unavailable")} />;
  if (previewKind === "image") {
    if (data?.kind === "image") {
      return (
        <div
          className={`flex items-center justify-center bg-sunken/60 ${PREVIEW_STAGE_CLASS}`}
        >
          <img
            src={data.url}
            alt={nameOf(row)}
            className="h-full w-full object-contain"
          />
        </div>
      );
    }
    if (data?.kind === "unavailable") return unavailable;
  } else if (previewKind === "text" || previewKind === "document") {
    if (data?.kind === "text" || data?.kind === "document") {
      const isCode = previewKind === "text" && kindIdOf(row) === "code";
      return (
        <div className={`flex flex-col bg-sunken/40 ${PREVIEW_STAGE_CLASS}`}>
          {data.content.trim() === "" ? (
            <div className="flex flex-1 items-center justify-center px-3 text-[11px] text-faint-foreground">
              {t("files.preview.empty")}
            </div>
          ) : (
            <pre
              data-scrollbar-inset-top="4"
              data-scrollbar-inset-bottom="4"
              className={`min-h-0 flex-1 overflow-y-auto px-3 py-2.5 pr-3.5 text-[11.5px] leading-relaxed whitespace-pre-wrap break-words text-foreground ${
                isCode ? "font-mono" : "font-sans"
              }`}
            >
              {data.content}
            </pre>
          )}
          {data.truncated ? (
            <div className="shrink-0 border-t border-border/50 px-3 py-1 text-[10.5px] text-faint-foreground">
              {t(
                previewKind === "document"
                  ? "files.preview.documentTruncated"
                  : "files.preview.truncated",
              )}
            </div>
          ) : null}
        </div>
      );
    }
    if (data?.kind === "unavailable") return unavailable;
  } else if (previewKind === "pdf") {
    if (mediaFailed || !mediaUrl) return unavailable;
    return (
      <iframe
        key={mediaUrl}
        src={mediaUrl}
        title={nameOf(row)}
        className={`border-0 bg-white ${PREVIEW_STAGE_CLASS}`}
      />
    );
  } else if (previewKind === "video") {
    if (mediaFailed || !mediaUrl) return unavailable;
    return (
      <div className={`relative bg-black/85 ${PREVIEW_STAGE_CLASS}`}>
        <video
          key={mediaUrl}
          src={mediaUrl}
          poster={videoPosterUrl ?? undefined}
          controls
          playsInline
          preload={VIDEO_PRELOAD}
          onLoadedMetadata={primeVideoCover}
          className="h-full w-full object-contain"
          onError={onMediaError}
        />
      </div>
    );
  } else if (previewKind === "audio") {
    if (mediaFailed || !mediaUrl) return unavailable;
    return (
      <div
        className={`flex items-center justify-center bg-sunken/40 px-2 ${PREVIEW_STAGE_CLASS}`}
      >
        <audio
          key={mediaUrl}
          src={mediaUrl}
          controls
          preload="metadata"
          className="w-full"
          onError={onMediaError}
        />
      </div>
    );
  }
  return (
    <div
      className={`flex items-center justify-center bg-sunken/40 ${PREVIEW_STAGE_CLASS}`}
    >
      <LoadingState variant="inline" label={t("files.preview.loading")} />
    </div>
  );
}

type FileVirtualRow = VirtualRow &
  (
    | { kind: "header"; groupKey: "today" | "yesterday" | "earlier" | "directories" | "files" }
    | { kind: "file"; row: FileRow; index: number }
  );

export function FileSearch({
  rows,
  query,
  selected,
  navigation = 0,
  listKey,
  indexed,
  authorizedRoots,
  loading,
  paged = false,
  hasMore = false,
  loadingMore = false,
  total = null,
  loadMoreError = null,
  requestId,
  error,
  onSelect,
  onRun,
  onLoadMore,
  onRetryLoadMore,
}: FileSearchProps) {
  const { t, locale } = useI18n();
  const leftScrollRef = useRef<HTMLDivElement | null>(null);
  const { visible, refused } = useMemo(() => {
    if (paged) {
      const { displayable, refused } = partitionRows(rows);
      return { visible: displayable, refused };
    }
    return visibleRows(rows, query);
  }, [paged, rows, query]);
  const ambiguous = useMemo(() => needsDisambiguation(visible), [visible]);
  const active = clampSelection(selected, visible.length);
  const layout = useMemo(() => {
    const list: FileVirtualRow[] = [];
    const rowByFileIndex = new Int32Array(visible.length);
    let prevGroupKey: string | null = null;
    for (let index = 0; index < visible.length; index++) {
      const row = visible[index];
      const groupKey = dateGroupKey(row.modified) ?? (row.isDir ? "directories" : "files");
      if (groupKey !== prevGroupKey) {
        list.push({
          kind: "header",
          key: `h:${groupKey}:${index}`,
          estimate: index === 0 ? 22 : 28,
          groupKey,
        });
        prevGroupKey = groupKey;
      }
      rowByFileIndex[index] = list.length;
      const hasSubtitle = Boolean(rowSubtitle(row, ambiguous.has(row.path)));
      list.push({
        kind: "file",
        key: row.path,
        estimate: hasSubtitle ? 48 : 38,
        row,
        index,
      });
    }
    return { rows: list, rowByFileIndex };
  }, [ambiguous, visible]);
  const activeRow =
    visible.length > 0 && active >= 0 && active < layout.rowByFileIndex.length
      ? layout.rowByFileIndex[active]
      : -1;
  const retain = useMemo(() => (activeRow >= 0 ? [activeRow] : []), [activeRow]);
  const {
    visible: virtualItems,
    height,
    measure,
    start,
  } = useVirtualRows({
    rows: layout.rows,
    viewport: leftScrollRef,
    retain,
    active: active === 0 ? 0 : activeRow,
    navigation,
    resetKey: listKey ?? query,
    locale,
    footer: 56,
    gap: 1,
    start: 2,
    initialHeight: 460,
  });
  const virtualEnd =
    virtualItems.length > 0 ? virtualItems[virtualItems.length - 1].end : 0;
  const maybePrefetch = useCallback(() => {
    if (!paged || visible.length === 0) return;
    if (
      !shouldPrefetchFilePage({
        hasMore,
        loadingMore,
        error: loadMoreError,
        selected: active,
        visibleCount: visible.length,
        bottomGap: viewportBottomGap(leftScrollRef.current, height),
      })
    ) {
      return;
    }
    onLoadMore?.();
  }, [
    active,
    hasMore,
    height,
    loadMoreError,
    loadingMore,
    onLoadMore,
    paged,
    visible.length,
  ]);
  useEffect(() => {
    if (!paged || virtualEnd === 0) return;
    maybePrefetch();
  }, [maybePrefetch, paged, virtualEnd]);
  // The preview belongs to the list on screen: a failure or a missing listing
  // shows its notice and nothing else, so no stale row may be previewed.
  const listed = indexed > 0 && !error && visible.length > 0;
  const current = listed ? visible[active] ?? null : null;
  const currentPath = current?.path ?? "";
  const currentPreviewKind = previewKindOf(current);
  const [previewData, setPreviewData] = useState<{
    path: string;
    data: FilePreviewData;
  } | null>(null);
  const [mediaFailedPath, setMediaFailedPath] = useState("");
  const [videoPoster, setVideoPoster] = useState<{
    path: string;
    url: string | null;
  } | null>(null);
  const warmRequestedRef = useRef<Set<string>>(new Set());
  const posterPendingRef = useRef(0);
  useEffect(() => {
    setMediaFailedPath("");
    if (!currentPath) return;
    if (
      currentPreviewKind !== "image" &&
      currentPreviewKind !== "text" &&
      currentPreviewKind !== "document"
    ) {
      return;
    }
    let cancelled = false;
    const settle = (data: FilePreviewData) => {
      if (!cancelled) setPreviewData({ path: currentPath, data });
    };
    if (currentPreviewKind === "image") {
      void filePreviewImage(currentPath)
        .then((url) => settle(url ? { kind: "image", url } : { kind: "unavailable" }))
        .catch(() => settle({ kind: "unavailable" }));
    } else if (currentPreviewKind === "text") {
      void filePreviewText(currentPath)
        .then((payload) =>
          settle(
            payload
              ? { kind: "text", content: payload.content, truncated: payload.truncated }
              : { kind: "unavailable" },
          ),
        )
        .catch(() => settle({ kind: "unavailable" }));
    } else {
      void filePreviewDocument(currentPath)
        .then((payload) =>
          settle(
            payload
              ? { kind: "document", content: payload.content, truncated: payload.truncated }
              : { kind: "unavailable" },
          ),
        )
        .catch(() => settle({ kind: "unavailable" }));
    }
    return () => {
      cancelled = true;
    };
  }, [currentPath, currentPreviewKind]);
  useEffect(() => {
    setVideoPoster(null);
    if (!currentPath || currentPreviewKind !== "video") return;
    let cancelled = false;
    const timer = window.setTimeout(() => {
      posterPendingRef.current += 1;
      void fileVideoPoster(currentPath)
        .then((url) => {
          if (!cancelled) setVideoPoster({ path: currentPath, url });
        })
        .catch(() => {
          if (!cancelled) setVideoPoster({ path: currentPath, url: null });
        })
        .finally(() => {
          posterPendingRef.current -= 1;
        });
    }, VIDEO_POSTER_DELAY_MS);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [currentPath, currentPreviewKind]);
  // Once a listing and scroll position settle, warm the covers of the videos
  // already on screen one at a time, yielding to whatever the user selects.
  useEffect(() => {
    if (!listed || loading || error) return;
    const scroller = leftScrollRef.current;
    if (!scroller) return;
    const candidates = onScreenVideoPaths(
      layout.rows,
      virtualItems,
      scroller.scrollTop,
      scroller.clientHeight,
      VIDEO_POSTER_WARM_LIMIT,
    ).filter((path) => !warmRequestedRef.current.has(path));
    if (candidates.length === 0) return;
    let cancelled = false;
    const wait = (ms: number) =>
      new Promise((resolve) => window.setTimeout(resolve, ms));
    const timer = window.setTimeout(() => {
      void (async () => {
        for (const path of candidates) {
          while (!cancelled && posterPendingRef.current > 0) await wait(WARM_POLL_MS);
          if (cancelled) return;
          if (warmRequestedRef.current.size >= WARM_REMEMBER_LIMIT) {
            warmRequestedRef.current.clear();
          }
          warmRequestedRef.current.add(path);
          await fileVideoPoster(path).catch(() => null);
          if (!cancelled) await wait(WARM_GAP_MS);
        }
      })();
    }, VIDEO_POSTER_WARM_DELAY_MS);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [error, layout.rows, listed, loading, virtualItems]);
  const currentPreviewData =
    previewData && previewData.path === currentPath ? previewData.data : null;
  const currentPosterUrl =
    videoPoster && videoPoster.path === currentPath ? videoPoster.url : null;
  const currentMediaUrl =
    current &&
    (currentPreviewKind === "pdf" ||
      currentPreviewKind === "video" ||
      currentPreviewKind === "audio")
      ? fileMediaUrl(current.path)
      : null;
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
  const setSize =
    paged && typeof total === "number" ? Math.max(total, visible.length) : visible.length;

  return (
    <section className="file-search flex min-h-0 flex-1 flex-col overflow-hidden">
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
          <LoadingState label={t("files.empty.searching")} reserveFooter />
        ) : (
          <EmptyState
            artwork="files"
            title={t("files.empty.noResults")}
            hint={t("files.empty.noResultsHint")}
          />
        )
      ) : (
        <div className="grid min-h-0 flex-1 grid-cols-[minmax(0,1.02fr)_minmax(0,0.98fr)] grid-rows-[minmax(0,1fr)] gap-0 pt-1.5">
          <div
            ref={leftScrollRef}
            data-scrollbar-inset-top="4"
            data-scrollbar-inset-bottom="52"
            onScroll={paged && hasMore ? maybePrefetch : undefined}
            className="flex min-h-0 min-w-0 flex-1 flex-col overflow-y-auto pr-3.5 pb-[52px] [mask-image:linear-gradient(to_bottom,black_0%,black_calc(100%-48px),rgba(0,0,0,0.45)_calc(100%-20px),transparent_100%)]"
          >
            <div className="shrink-0">
            <div
              role="listbox"
              className={
                loading
                  ? "results stale relative m-0 shrink-0 [contain:layout_style] [overflow-anchor:none]"
                  : "results relative m-0 shrink-0 [contain:layout_style] [overflow-anchor:none]"
              }
              data-request-id={requestId}
              aria-label={t("files.listAria")}
              style={{ height }}
            >
            {virtualItems.map((virtualItem) => {
              const item = layout.rows[virtualItem.index];
              if (item.kind === "header") {
                const groupLabel =
                  item.groupKey === "today"
                    ? t("group.today")
                    : item.groupKey === "yesterday"
                      ? t("group.yesterday")
                      : item.groupKey === "earlier"
                        ? t("group.earlier")
                        : item.groupKey === "directories"
                          ? t("group.directories")
                          : t("group.files");
                return (
                  <ul
                    key={item.key}
                    data-virtual-index={virtualItem.index}
                    role="presentation"
                    ref={measure}
                    className="absolute top-0 left-0 m-0 w-full list-none p-0"
                    style={{ transform: `translate3d(0, ${virtualItem.start - start}px, 0)` }}
                  >
                    <li
                      role="presentation"
                      className={`px-2.5 ${virtualItem.index === 0 ? "pt-0.5" : "pt-2"} pb-0.5 text-[10.5px] font-semibold uppercase tracking-[0.04em] text-faint-foreground`}
                    >
                      {groupLabel}
                    </li>
                  </ul>
                );
              }
              const { row, index } = item;
              const subtitle = rowSubtitle(row, ambiguous.has(row.path));
              return (
                <ul
                  key={item.key}
                  data-virtual-index={virtualItem.index}
                  role="presentation"
                  ref={measure}
                  className="absolute top-0 left-0 m-0 w-full list-none p-0"
                  style={{ transform: `translate3d(0, ${virtualItem.start - start}px, 0)` }}
                >
                <li
                  role="option"
                  aria-selected={index === active}
                  aria-posinset={index + 1}
                  aria-setsize={setSize}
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
                    <FileKindIcon kind={kindIdOf(row)} />
                  </span>
                  <div className="flex min-w-0 flex-1 flex-col">
                    <span className="row-title truncate">{nameOf(row)}</span>
                    {subtitle ? (
                      <span className="row-subtitle">{subtitle}</span>
                    ) : null}
                  </div>
                  {index === active ? (
                    <kbd className="fd-kbd shrink-0" aria-hidden="true">
                      ↵
                    </kbd>
                  ) : (
                    <span className="row-kind">{kindLabel(row)}</span>
                  )}
                </li>
                </ul>
              );
            })}
            </div>
            </div>
            {paged && (loadingMore || loadMoreError) ? (
              <div className="flex min-h-10 shrink-0 items-center justify-center gap-2 px-3 pb-2 text-[11px] text-faint-foreground">
                {loadMoreError ? (
                  <>
                    <span role="alert">{loadMoreError}</span>
                    <button
                      type="button"
                      className="cursor-pointer rounded-md px-2 py-1 text-[11px] text-muted-foreground transition-colors hover:bg-foreground/[0.07] hover:text-foreground"
                      onClick={() => onRetryLoadMore?.()}
                    >
                      {t("files.page.retry")}
                    </button>
                  </>
                ) : (
                  <span role="status">{t("files.page.loading")}</span>
                )}
              </div>
            ) : null}
          </div>

          {current ? (
            <aside
              data-scrollbar-inset-top="4"
              data-scrollbar-inset-bottom="52"
              className="flex min-h-0 min-w-0 flex-col justify-between gap-2 overflow-y-auto border-l border-border/60 pl-4 pr-3.5 pb-[54px]"
              aria-label={t("files.preview.aria")}
            >
              <div className="space-y-2">
                <FilePreviewBody
                  row={current}
                  previewKind={currentPreviewKind}
                  data={currentPreviewData}
                  mediaUrl={currentMediaUrl}
                  videoPosterUrl={currentPosterUrl}
                  mediaFailed={mediaFailedPath === currentPath}
                  onMediaError={() => setMediaFailedPath(currentPath)}
                />

                <div>
                  <div className="mb-1 text-[11.5px] font-medium text-muted-foreground">
                    {t("files.preview.metadata")}
                  </div>
                  <dl className="divide-y divide-border/50 text-[12px]">
                    <div className="flex items-center justify-between gap-3 py-1">
                      <dt className="shrink-0 text-faint-foreground">
                        {t("files.preview.name")}
                      </dt>
                      <dd className="truncate text-right font-medium text-foreground">
                        {nameOf(current)}
                      </dd>
                    </div>
                    <div className="flex items-center justify-between gap-3 py-1">
                      <dt className="shrink-0 text-faint-foreground">
                        {t("files.preview.where")}
                      </dt>
                      <dd
                        className="truncate text-right text-muted-foreground"
                        title={formatDisplayPath(current.path)}
                      >
                        {previewPath(parentDirOf(current.path), PREVIEW_WIDTH)}
                      </dd>
                    </div>
                    <div className="flex items-center justify-between gap-3 py-1">
                      <dt className="shrink-0 text-faint-foreground">
                        {t("files.preview.kind")}
                      </dt>
                      <dd className="text-right font-medium text-foreground">
                        {extensionLabel(current)}
                      </dd>
                    </div>
                    {formatFileSize(current.size) ? (
                      <div className="flex items-center justify-between gap-3 py-1">
                        <dt className="shrink-0 text-faint-foreground">
                          {t("files.preview.size")}
                        </dt>
                        <dd className="text-right tabular-nums text-foreground">
                          {formatFileSize(current.size)}
                        </dd>
                      </div>
                    ) : null}
                    {formatModified(current.modified) ? (
                      <div className="flex items-center justify-between gap-3 py-1">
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
