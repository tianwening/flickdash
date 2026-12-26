import { Fragment, useEffect, useState } from "react";
import { FileText, Folder } from "lucide-react";
import { t } from "../i18n/i18n";
import { filePreviewImage } from "../ipc";
import { dateGroupKey } from "../lib/dateGroup";
import {
  PATH_WIDTH,
  PREVIEW_WIDTH,
  acceptRows,
  activation,
  clampSelection,
  extensionOf,
  fileRows,
  isDirectPathQuery,
  isDisplayable,
  isSafeName,
  isSafePath,
  kindLabel,
  nameOf,
  needsDisambiguation,
  parentPath,
  partitionRows,
  previewPath,
  rowSubtitle,
  visibleRows,
  type FileRow,
} from "../lib/fileSearchLogic";
import { EmptyState } from "./ui/EmptyState";
import { LoadingState } from "./ui/LoadingState";

export {
  PATH_WIDTH,
  PREVIEW_WIDTH,
  acceptRows,
  activation,
  clampSelection,
  extensionOf,
  fileRows,
  isDirectPathQuery,
  isDisplayable,
  isSafeName,
  isSafePath,
  kindLabel,
  nameOf,
  needsDisambiguation,
  parentPath,
  partitionRows,
  previewPath,
  rowSubtitle,
  type FileRow,
};

export interface FileSearchProps {
  rows: FileRow[];
  query: string;
  selected: number;
  /** The entries the file index (or injected listing) produced. Zero means empty. */
  indexed: number;
  /** Number of authorized root directories, if reported by the backend. */
  authorizedRoots?: number;
  loading: boolean;
  /** Counts the search requests, so a late answer can be dropped. */
  requestId: number;
  error: string | null;
  onSelect: (index: number) => void;
  /** Enter. The controller decides what happens; today it previews the path. */
  onRun: (row: FileRow, index: number) => void;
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
  loading,
  requestId,
  error,
  onSelect,
  onRun,
}: FileSearchProps) {
  const { visible, refused } = visibleRows(rows, query);
  const ambiguous = needsDisambiguation(visible);
  const active = clampSelection(selected, visible.length);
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
        <div className="grid min-h-0 flex-1 grid-cols-[minmax(0,1.02fr)_minmax(0,0.98fr)] grid-rows-[minmax(0,1fr)] gap-0 pt-1.5">
          <div
            data-scrollbar-inset-top="4"
            data-scrollbar-inset-bottom="52"
            className="flex min-h-0 min-w-0 flex-1 flex-col overflow-y-auto pr-3.5 pb-[52px] [mask-image:linear-gradient(to_bottom,black_0%,black_calc(100%-48px),rgba(0,0,0,0.45)_calc(100%-20px),transparent_100%)]"
          >
            <div className="shrink-0">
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
                </Fragment>
              );
            })}
            </ul>
            </div>
          </div>

          {current ? (
            <aside
              data-scrollbar-inset-top="4"
              data-scrollbar-inset-bottom="52"
              className="flex min-h-0 min-w-0 flex-col justify-between gap-2 overflow-y-auto border-l border-border/60 pl-4 pr-3.5 pb-[54px]"
              aria-label={t("files.preview.aria")}
            >
              <div className="space-y-3">
                {previewUrl ? (
                  <div className="flex max-h-[180px] items-center justify-center overflow-hidden rounded-[10px] bg-sunken/60">
                    <img
                      src={previewUrl}
                      alt={nameOf(current)}
                      className="max-h-[180px] w-full object-contain"
                    />
                  </div>
                ) : (
                  <div className="flex h-[108px] items-center justify-center rounded-[10px] bg-sunken/40">
                    <span className="row-icon h-12 w-12 rounded-[12px]" aria-hidden="true">
                      {glyphOf(current, 24)}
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
