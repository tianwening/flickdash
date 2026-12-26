import { Fragment, useCallback, useEffect, useMemo, useRef, useState, type DragEvent } from "react";
import { Calculator, CornerDownLeft, History, X } from "lucide-react";
import { useI18n } from "../i18n/i18n";

import { CalculatorCard } from "./CalculatorCard";
import { ResultRow } from "./ResultRow";
import {
  formatCalculatorNumber,
  parseCalculatorAnswer,
  tokenizeExpression,
} from "../lib/calculatorDisplay";
import { CALC_HISTORY_ID_PREFIX } from "../lib/calculatorHistory";
import { isFallbackResult } from "../lib/fallbackCommands";
import type { SearchResult } from "../types";

interface ResultListProps {
  results: SearchResult[];
  selected: number;
  icons: Record<string, string>;
  stale: boolean;
  query?: string;
  isEmptyQuery?: boolean;
  aliasesById?: Record<string, string[]>;
  onSelect: (index: number) => void;
  onRun: (result: SearchResult) => void;
  /** Called when a row comes into view, so its icon can be loaded. */
  onVisible: (result: SearchResult) => void;
  onReorderFavorites?: (orderedIds: string[]) => void;
  onCopyCalcInsight?: (value: string) => void;
  onFillCalcExpression?: (expression: string) => void;
  onRemoveCalcHistory?: (expression: string) => void;
  onClearCalcHistory?: () => void;
}

/**
 * The list of results.
 *
 * The icons are only loaded for the rows that are near the visible area. A
 * long list therefore does not start dozens of icon extractions at once.
 */
export function ResultList({
  results,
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
}: ResultListProps) {
  const { t } = useI18n();
  const listRef = useRef<HTMLUListElement | null>(null);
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

  useEffect(() => {
    const list = listRef.current;
    if (!list) return;
    if (typeof IntersectionObserver === "undefined") {
      // Without an observer every icon is loaded. The backend keeps the
      // concurrency low, so this stays within the budget.
      for (const result of results) onVisible(result);
      return;
    }
    const observer = new IntersectionObserver(
      (entries) => {
        for (const entry of entries) {
          if (!entry.isIntersecting) continue;
          const index = Number((entry.target as HTMLElement).dataset.index);
          const result = results[index];
          if (result) onVisible(result);
        }
      },
      { root: list.parentElement, rootMargin: "120px 0px" },
    );
    for (const row of Array.from(list.querySelectorAll("[data-index]"))) {
      observer.observe(row);
    }
    return () => observer.disconnect();
  }, [results, onVisible]);

  const listMeta = useMemo(() => {
    const favoriteIds = isEmptyQuery
      ? results.filter((item) => item.favorite === true).map((item) => item.id)
      : [];
    const favoriteCount = favoriteIds.length;
    const firstSuggestionIndex = favoriteCount;
    const firstOtherIndex = isEmptyQuery
      ? results.findIndex(
          (item, index) => index >= firstSuggestionIndex && item.suggested !== true,
        )
      : -1;
    const suggestionCount = isEmptyQuery
      ? (firstOtherIndex === -1 ? results.length : firstOtherIndex) - firstSuggestionIndex
      : 0;
    const showCalculatorBestMatch = !isEmptyQuery && results[0]?.kind === "calculator";
    const isFallbackList =
      !isEmptyQuery &&
      results.length > 0 &&
      results.every((item) => isFallbackResult(item));
    const hasFileResults = !isEmptyQuery && results.some((item) => item.kind === "file");
    return {
      favoriteIds,
      favoriteCount,
      firstSuggestionIndex,
      firstOtherIndex,
      suggestionCount,
      showCalculatorBestMatch,
      isFallbackList,
      hasFileResults,
    };
  }, [results, isEmptyQuery]);

  const {
    favoriteIds,
    favoriteCount,
    firstSuggestionIndex,
    firstOtherIndex,
    suggestionCount,
    showCalculatorBestMatch,
    isFallbackList,
    hasFileResults,
  } = listMeta;

  const canDragFavorites = Boolean(isEmptyQuery && onReorderFavorites && favoriteCount > 1);

  const handleDragStartFavorite = useCallback((event: DragEvent<HTMLLIElement>, id: string) => {
    dragIdRef.current = id;
    dropTargetRef.current = null;
    setDragId(id);
    setDropTarget(null);
    event.dataTransfer.effectAllowed = "move";
    event.dataTransfer.setData("text/plain", id);
  }, []);

  const handleDragOverFavorite = useCallback((event: DragEvent<HTMLLIElement>, targetId: string) => {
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
  }, []);

  const handleDropFavorite = useCallback(
    (event: DragEvent<HTMLLIElement>, targetId: string) => {
      event.preventDefault();
      const sourceId = dragIdRef.current || event.dataTransfer.getData("text/plain");
      const currentTarget = dropTargetRef.current;
      const edge = currentTarget?.id === targetId ? currentTarget.edge : "top";
      dragIdRef.current = null;
      dropTargetRef.current = null;
      setDragId(null);
      setDropTarget(null);
      if (!sourceId || sourceId === targetId || !onReorderFavorites) return;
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

  return (
    <ul
      role="listbox"
      className={`m-0 flex animate-[panel-enter_120ms_ease-out] scroll-py-1 list-none flex-col gap-px p-0 motion-reduce:animate-none${stale ? " opacity-60 transition-opacity" : ""}`}
      ref={listRef}
    >
      {results.map((result, index) => {
        const isCalcHistoryRow =
          showCalculatorBestMatch && result.id.startsWith(CALC_HISTORY_ID_PREFIX);
        let heading: string | null = null;
        if (isEmptyQuery) {
          if (favoriteCount > 0 && index === 0) {
            heading = t("result.section.favorites");
          } else if (suggestionCount > 0 && index === firstSuggestionIndex) {
            heading = t("result.section.suggestions");
          } else if (
            firstOtherIndex !== -1 &&
            index === firstOtherIndex &&
            (favoriteCount > 0 || suggestionCount > 0)
          ) {
            heading = t("result.section.results");
          }
        } else if (isFallbackList) {
          if (index === 0) {
            heading = t("result.section.fallback", { query: query.trim() });
          }
        } else if (showCalculatorBestMatch) {
          if (index === 0) heading = t("calculator.sectionTitle");
          else if (index === 1 && !isCalcHistoryRow) heading = t("result.section.results");
        } else if (
          result.kind === "file" &&
          (index === 0 || results[index - 1]?.kind !== "file")
        ) {
          heading = t("result.section.files");
        } else if (result.kind !== "file" && index === 0 && hasFileResults) {
          heading = t("result.section.results");
        } else if (
          result.kind !== "file" &&
          index > 0 &&
          results[index - 1]?.kind === "file"
        ) {
          heading = t("result.section.results");
        }
        const isFavoriteRow = isEmptyQuery && result.favorite === true;
        const showCalcHistoryHeader = showCalculatorBestMatch && index === 1 && isCalcHistoryRow;
        return (
          <Fragment key={result.id}>
            {heading ? sectionHeading(heading, index === 0, isFallbackList) : null}
            {showCalcHistoryHeader ? (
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
            ) : null}
            {showCalculatorBestMatch && index === 0 ? (
              <CalculatorCard
                result={result}
                index={index}
                selected={index === selected}
                onPointerMove={handlePointerMove}
                onRun={onRun}
                onCopyInsight={onCopyCalcInsight}
              />
            ) : isCalcHistoryRow ? (
              <li
                role="option"
                aria-selected={index === selected}
                data-index={index}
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
              selected={index === selected}
              icon={icons[result.id]}
              aliases={aliasesById?.[result.id]}
              onPointerMove={handlePointerMove}
              onRun={onRun}
              draggableFavorite={canDragFavorites && isFavoriteRow}
              isDragging={dragId === result.id}
              dropEdge={dropTarget?.id === result.id ? dropTarget.edge : null}
              onDragStartFavorite={handleDragStartFavorite}
              onDragOverFavorite={handleDragOverFavorite}
              onDropFavorite={handleDropFavorite}
              onDragEndFavorite={handleDragEndFavorite}
            />
            )}
          </Fragment>
        );
      })}
    </ul>
  );
}
