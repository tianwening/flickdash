import { useEffect, useRef } from "react";
import { Fragment } from "react";
import { useI18n } from "../i18n/i18n";

import { ResultRow } from "./ResultRow";
import type { SearchResult } from "../types";

interface ResultListProps {
  results: SearchResult[];
  selected: number;
  icons: Record<string, string>;
  stale: boolean;
  onSelect: (index: number) => void;
  onRun: (result: SearchResult) => void;
  /** Called when a row comes into view, so its icon can be loaded. */
  onVisible: (result: SearchResult) => void;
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
  onSelect,
  onRun,
  onVisible,
}: ResultListProps) {
  const { t } = useI18n();
  const listRef = useRef<HTMLUListElement | null>(null);
  const lastPointerRef = useRef<{ x: number; y: number } | null>(null);

  useEffect(() => {
    lastPointerRef.current = null;
  }, [results]);

  const handlePointerMove = (index: number, clientX: number, clientY: number) => {
    const last = lastPointerRef.current;
    if (!last) {
      lastPointerRef.current = { x: clientX, y: clientY };
      return;
    }
    if (last.x === clientX && last.y === clientY) return;
    lastPointerRef.current = { x: clientX, y: clientY };
    onSelect(index);
  };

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

  const showSections = results.length > 1;

  return (
    <ul
      role="listbox"
      className={`m-0 flex scroll-py-1.5 list-none flex-col gap-0.5 p-0${stale ? " opacity-60 transition-opacity" : ""}`}
      ref={listRef}
    >
      {results.map((result, index) => (
        <Fragment key={result.id}>
          {showSections && index === 0 ? (
            <li
              role="presentation"
              className="px-2.5 pt-1.5 pb-1 text-[10.5px] font-semibold tracking-[0.06em] uppercase text-faint-foreground"
            >
              {t("result.section.bestMatch")}
            </li>
          ) : null}
          {showSections && index === 1 ? (
            <li
              role="presentation"
              className="px-2.5 pt-2.5 pb-1 text-[10.5px] font-semibold tracking-[0.06em] uppercase text-faint-foreground"
            >
              {t("result.section.results")}
            </li>
          ) : null}
          <ResultRow
            result={result}
            index={index}
            selected={index === selected}
            icon={icons[result.id]}
            onPointerMove={handlePointerMove}
            onRun={onRun}
          />
        </Fragment>
      ))}
    </ul>
  );
}
