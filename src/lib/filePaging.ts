import type { FileSearchPage } from "../ipc";
import { isDisplayable, type FileRow } from "./fileSearchLogic";

/** Rows requested per page by the file page and the expanded home listing. */
export const FILE_PAGE_SIZE = 100;
/** Prefetch the next page once the keyboard is this many rows from the end. */
export const FILE_PREFETCH_ROWS = 40;
/** Prefetch the next page once the viewport is this many pixels from the end. */
export const FILE_PREFETCH_PX = 480;

/**
 * Adds only displayable, not-yet-seen rows so appended pages stay stable and
 * never repeat a path. `seen` is owned by the active paging session.
 */
export function acceptFileRows(
  seen: Set<string>,
  rows: readonly FileRow[],
): FileRow[] {
  const fresh: FileRow[] = [];
  for (const row of rows) {
    if (!isDisplayable(row) || seen.has(row.path)) continue;
    seen.add(row.path);
    fresh.push(row);
  }
  return fresh;
}

/** True when a page no longer belongs to the snapshot session. */
export function isStalePage(
  page: Pick<FileSearchPage, "stale" | "revision">,
  expectedRevision: number | null,
): boolean {
  return page.stale || (expectedRevision !== null && page.revision !== expectedRevision);
}

/** Distance between the viewport bottom and the virtual list height. */
export function viewportBottomGap(
  scroller: Pick<HTMLElement, "scrollTop" | "clientHeight"> | null,
  contentHeight: number,
): number | null {
  if (!scroller) return null;
  return Math.max(0, contentHeight - (scroller.scrollTop + scroller.clientHeight));
}

/** True when the next page should be requested for a paged list. */
export function shouldPrefetchFilePage(input: {
  hasMore: boolean;
  loadingMore: boolean;
  error: string | null;
  selected: number;
  visibleCount: number;
  bottomGap: number | null;
}): boolean {
  if (!input.hasMore || input.loadingMore || input.error) return false;
  if (input.visibleCount <= 0) return false;
  if (input.selected >= Math.max(0, input.visibleCount - FILE_PREFETCH_ROWS)) {
    return true;
  }
  return input.bottomGap !== null && input.bottomGap <= FILE_PREFETCH_PX;
}
