import {
  type RefObject,
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  type DragEvent,
} from "react";
import { Calculator, CornerDownLeft, History, X } from "lucide-react";
import { useI18n } from "../i18n/i18n";

import { CalculatorCard } from "./CalculatorCard";
import { ResultRow } from "./ResultRow";
import {
  formatCalculatorNumber,
  parseCalculatorAnswer,
  tokenizeExpression,
} from "../lib/calculatorDisplay";
import { homeRows } from "../launcher/home";
import { useVirtualRows } from "../hooks/useVirtualRows";
import {
  shouldPrefetchFilePage,
  viewportBottomGap,
} from "../lib/filePaging";
import type { SearchResult } from "../types";

interface ResultListProps {
  results: SearchResult[];
  viewport: RefObject<HTMLDivElement | null>;
  navigation: number;
  resetKey: string;
  frozen: boolean;
  selected: number;
  icons: Record<string, string>;
  stale: boolean;
  query?: string;
  isEmptyQuery?: boolean;
  aliasesById?: Record<string, string[]>;
  onSelect: (index: number) => void;
  onRun: (result: SearchResult) => void;
  /** Called when a row comes into view, so its icon can be loaded. */
  onVisible: (results: SearchResult[]) => void;
  onReorderFavorites?: (orderedIds: string[]) => void;
  onCopyCalcInsight?: (value: string) => void;
  onFillCalcExpression?: (expression: string) => void;
  onRemoveCalcHistory?: (expression: string) => void;
  onClearCalcHistory?: () => void;
  hasMore?: boolean;
  loadingMore?: boolean;
  loadMoreError?: string | null;
  onLoadMore?: () => void;
  onRetryLoadMore?: () => void;
}

/**
 * The list of results.
 *
 * The icons are only loaded for the rows that are near the visible area. A
 * long list therefore does not start dozens of icon extractions at once.
 */
export function ResultList({
  results,
  viewport,
  navigation,
  resetKey,
  frozen,
  selected,
  icons,
  stale,
  query = "",
  isEmptyQuery = false,
  aliasesById,
  onSelect,
  onRun,
  onVisible,
  onReorderFavorites,
  onCopyCalcInsight,
  onFillCalcExpression,
  onRemoveCalcHistory,
  onClearCalcHistory,
  hasMore = false,
  loadingMore = false,
  loadMoreError = null,
  onLoadMore,
  onRetryLoadMore,
}: ResultListProps) {
  const { t, locale } = useI18n();
  const lastPointerRef = useRef<{ x: number; y: number } | null>(null);
  const [dragId, setDragId] = useState<string | null>(null);
  const [dropTarget, setDropTarget] = useState<{ id: string; edge: "top" | "bottom" } | null>(null);
  const dragIdRef = useRef<string | null>(null);
  const dropTargetRef = useRef<{ id: string; edge: "top" | "bottom" } | null>(null);

  useEffect(() => {
    lastPointerRef.current = null;
  }, [results]);

  const handlePointerMove = useCallback(
    (index: number, clientX: number, clientY: number) => {
      const last = lastPointerRef.current;
      if (!last) {
        lastPointerRef.current = { x: clientX, y: clientY };
        return;
      }
      if (last.x === clientX && last.y === clientY) return;
      lastPointerRef.current = { x: clientX, y: clientY };
      onSelect(index);
    },
    [onSelect],
  );

  const { rows, byId, favoriteIds } = useMemo(
    () => homeRows(results, isEmptyQuery),
    [results, isEmptyQuery],
  );
  const active = byId.get(results[selected]?.id) ?? -1;
  const retain = useMemo(
    () => [active, byId.get(dragId ?? "") ?? -1, byId.get(dropTarget?.id ?? "") ?? -1],
    [active, byId, dragId, dropTarget],
  );
  const { visible, height, measure, start } = useVirtualRows({
    rows,
    viewport,
    active: selected === 0 ? 0 : active,
    navigation,
    resetKey,
    locale,
    retain,
    footer: 56,
    gap: 1,
    start: 4,
  });
  const virtualEnd = visible.length > 0 ? visible[visible.length - 1].end : 0;
  const maybePrefetch = useCallback(() => {
    if (results.length === 0) return;
    if (
      !shouldPrefetchFilePage({
        hasMore,
        loadingMore,
        error: loadMoreError,
        selected,
        visibleCount: results.length,
        bottomGap: viewportBottomGap(viewport.current, height),
      })
    ) {
      return;
    }
    onLoadMore?.();
  }, [
    hasMore,
    height,
    loadMoreError,
    loadingMore,
    onLoadMore,
    results.length,
    selected,
    viewport,
  ]);
  useEffect(() => {
    if (virtualEnd === 0) return;
    maybePrefetch();
  }, [maybePrefetch, virtualEnd]);
  useEffect(() => {
    const scroller = viewport.current;
    if (!scroller || !hasMore) return;
    scroller.addEventListener("scroll", maybePrefetch, { passive: true });
    return () => scroller.removeEventListener("scroll", maybePrefetch);
  }, [hasMore, maybePrefetch, viewport]);
  const entered = useRef(new Map<string, number>());
  useEffect(() => {
    const near: SearchResult[] = [];
    for (const item of visible) {
      const row = rows[item.index];
      if ("index" in row) near.push(results[row.index]);
    }
    // Skip transient rows on a fast fling without starving a slow continuous scroll.
    const now = performance.now();
    const times = new Map<string, number>();
    const stable = near.filter((row) => {
      const since = entered.current.get(row.id) ?? now;
      times.set(row.id, since);
      return now - since >= 32;
    });
    entered.current = times;
    onVisible(stable);
    if (stable.length === near.length) return;
    const timer = window.setTimeout(() => onVisible(near), 32);
    return () => window.clearTimeout(timer);
  }, [visible, rows, results, onVisible]);
  useEffect(() => () => onVisible([]), [onVisible]);
  const canDragFavorites = Boolean(
    !frozen && isEmptyQuery && onReorderFavorites && favoriteIds.length > 1,
  );

  const handleDragStartFavorite = useCallback((event: DragEvent<HTMLLIElement>, id: string) => {
    dragIdRef.current = id;
    dropTargetRef.current = null;
    setDragId(id);
    setDropTarget(null);
    event.dataTransfer.effectAllowed = "move";
    event.dataTransfer.setData("text/plain", id);
  }, []);

  const handleDragOverFavorite = useCallback(
    (event: DragEvent<HTMLLIElement>, targetId: string) => {
      const currentDragId = dragIdRef.current;
      if (!currentDragId || currentDragId === targetId) return;
      event.preventDefault();
      event.dataTransfer.dropEffect = "move";
      const rect = event.currentTarget.getBoundingClientRect();
      const edge = event.clientY < rect.top + rect.height / 2 ? "top" : "bottom";
      const currentTarget = dropTargetRef.current;
      if (currentTarget?.id !== targetId || currentTarget.edge !== edge) {
        const nextTarget = { id: targetId, edge } as const;
        dropTargetRef.current = nextTarget;
        setDropTarget(nextTarget);
      }
    },
    [],
  );

  const handleDropFavorite = useCallback(
    (event: DragEvent<HTMLLIElement>, targetId: string) => {
      event.preventDefault();
      const sourceId = dragIdRef.current;
      const currentTarget = dropTargetRef.current;
      const edge = currentTarget?.id === targetId ? currentTarget.edge : "top";
      dragIdRef.current = null;
      dropTargetRef.current = null;
      setDragId(null);
      setDropTarget(null);
      if (
        !sourceId ||
        !favoriteIds.includes(sourceId) ||
        sourceId === targetId ||
        !onReorderFavorites
      )
        return;
      const next = favoriteIds.filter((id) => id !== sourceId);
      const targetIdx = next.indexOf(targetId);
      if (targetIdx === -1) return;
      const insertIdx = edge === "bottom" ? targetIdx + 1 : targetIdx;
      next.splice(insertIdx, 0, sourceId);
      onReorderFavorites(next);
    },
    [favoriteIds, onReorderFavorites],
  );

  const handleDragEndFavorite = useCallback(() => {
    dragIdRef.current = null;
    dropTargetRef.current = null;
    setDragId(null);
    setDropTarget(null);
  }, []);

  const sectionHeading = (label: string, first: boolean, preserveCase = false) => (
    <li
      role="presentation"
      className={`px-2.5 ${first ? "pt-1" : "pt-2"} pb-0.5 text-[10.5px] font-semibold ${preserveCase ? "tracking-[0.01em]" : "tracking-[0.06em] uppercase"} text-faint-foreground`}
    >
      {label}
    </li>
  );

  const labels = {
    favorites: t("result.section.favorites"),
    suggestions: t("result.section.suggestions"),
    results: t("result.section.results"),
    files: t("result.section.files"),
    fallback: t("result.section.fallback", { query: query.trim() }),
    calculator: t("calculator.sectionTitle"),
  };
  return (
    <>
      <div
        id="home-results"
        role="listbox"
        aria-busy={stale}
        className={`relative m-0 shrink-0 animate-[panel-enter_120ms_ease-out] [overflow-anchor:none] motion-reduce:animate-none${stale ? " opacity-60 transition-opacity" : ""}${frozen ? " pointer-events-none" : ""}`}
        style={{ height }}
      >
        {visible.map((item) => {
        const row = rows[item.index];
        const geometry = {
          "data-virtual-index": item.index,
          role: "presentation",
          className: "absolute top-0 left-0 m-0 w-full list-none p-0",
          style: { transform: `translateY(${item.start - start}px)` },
        };
        if ("group" in row) {
          return (
            <ul key={row.key} {...geometry} ref={measure}>
              {row.group === "history" ? (
                <li
                  role="presentation"
                  className="flex items-center justify-between px-2.5 pt-3 pb-1"
                >
                  <span className="inline-flex items-center gap-1.5 text-[10.5px] font-semibold tracking-[0.06em] uppercase text-faint-foreground">
                    <History size={11} aria-hidden="true" />
                    <span>{t("calculator.history.title")}</span>
                  </span>
                  {onClearCalcHistory ? (
                    <button
                      type="button"
                      className="cursor-pointer rounded px-1.5 py-0.5 text-[10.5px] text-faint-foreground transition-colors hover:bg-accent hover:text-foreground"
                      onClick={onClearCalcHistory}
                    >
                      {t("calculator.history.clear")}
                    </button>
                  ) : null}
                </li>
              ) : (
                sectionHeading(labels[row.group], item.index === 0, row.group === "fallback")
              )}
            </ul>
          );
        }
        const { index, history } = row;
        const result = results[index];
        const card = index === 0 && result.kind === "calculator";
        return (
          <ul key={row.key} {...geometry} ref={card || history ? measure : undefined}>
            {card ? (
              <CalculatorCard
                result={result}
                index={index}
                total={results.length}
                selected={index === selected}
                onPointerMove={handlePointerMove}
                onRun={onRun}
                onCopyInsight={onCopyCalcInsight}
              />
            ) : history ? (
              <li
                role="option"
                aria-selected={index === selected}
                data-index={index}
                id={`home-row-${index}`}
                aria-posinset={index + 1}
                aria-setsize={results.length}
                onMouseMove={(event) => handlePointerMove(index, event.clientX, event.clientY)}
                onClick={() => onRun(result)}
                className={
                  index === selected
                    ? "group flex min-h-[36px] cursor-pointer items-center gap-2.5 rounded-[9px] bg-accent px-2.5 py-[5px] transition-colors"
                    : "group flex min-h-[36px] cursor-pointer items-center gap-2.5 rounded-[9px] px-2.5 py-[5px] transition-colors hover:bg-accent/60"
                }
              >
                <span
                  aria-hidden="true"
                  className="inline-flex h-5 w-5 shrink-0 items-center justify-center rounded-[5px] bg-elevated/80 text-faint-foreground"
                >
                  <Calculator size={11} />
                </span>
                <span className="min-w-0 flex-1 truncate text-[12.5px] tabular-nums text-muted-foreground">
                  {tokenizeExpression(result.subtitle ?? "")
                    .map((token) => (token.isOperator ? ` ${token.text} ` : token.text))
                    .join("")
                    .replace(/\s+/g, " ")
                    .trim()}
                </span>
                <span className="shrink-0 text-[13px] font-semibold tabular-nums text-foreground">
                  = {formatCalculatorNumber(parseCalculatorAnswer(result.title))}
                </span>
                {onFillCalcExpression || onRemoveCalcHistory ? (
                  <span className="hidden shrink-0 items-center gap-0.5 group-hover:inline-flex group-focus-within:inline-flex">
                    {onFillCalcExpression && result.subtitle ? (
                      <button
                        type="button"
                        title={t("calculator.history.reuse")}
                        aria-label={t("calculator.history.reuse")}
                        className="inline-flex h-6 w-6 cursor-pointer items-center justify-center rounded-[6px] text-faint-foreground transition-colors hover:bg-elevated hover:text-foreground"
                        onClick={(event) => {
                          event.stopPropagation();
                          onFillCalcExpression(result.subtitle ?? "");
                        }}
                      >
                        <CornerDownLeft size={12} aria-hidden="true" />
                      </button>
                    ) : null}
                    {onRemoveCalcHistory && result.subtitle ? (
                      <button
                        type="button"
                        title={t("calculator.history.remove")}
                        aria-label={t("calculator.history.remove")}
                        className="inline-flex h-6 w-6 cursor-pointer items-center justify-center rounded-[6px] text-faint-foreground transition-colors hover:bg-elevated hover:text-destructive"
                        onClick={(event) => {
                          event.stopPropagation();
                          onRemoveCalcHistory(result.subtitle ?? "");
                        }}
                      >
                        <X size={12} aria-hidden="true" />
                      </button>
                    ) : null}
                  </span>
                ) : null}
              </li>
            ) : (
              <ResultRow
                result={result}
                index={index}
                total={results.length}
                selected={index === selected}
                icon={icons[result.id]}
                aliases={aliasesById?.[result.id]}
                onPointerMove={handlePointerMove}
                onRun={onRun}
                draggableFavorite={canDragFavorites && result.favorite}
                isDragging={dragId === result.id}
                dropEdge={dropTarget?.id === result.id ? dropTarget.edge : null}
                onDragStartFavorite={handleDragStartFavorite}
                onDragOverFavorite={handleDragOverFavorite}
                onDropFavorite={handleDropFavorite}
                onDragEndFavorite={handleDragEndFavorite}
              />
            )}
          </ul>
        );
        })}
      </div>
      {(hasMore || loadingMore) && (loadingMore || loadMoreError) ? (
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
    </>
  );
}
