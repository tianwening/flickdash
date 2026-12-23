import { useEffect, useRef } from "react";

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
  const listRef = useRef<HTMLUListElement | null>(null);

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
    for (const row of Array.from(list.children)) {
      observer.observe(row);
    }
    return () => observer.disconnect();
  }, [results, onVisible]);

  return (
    <ul className={`m-0 flex list-none flex-col gap-0.5 p-0${stale ? " opacity-60 transition-opacity" : ""}`} ref={listRef}>
      {results.map((result, index) => (
        <ResultRow
          key={result.id}
          result={result}
          index={index}
          selected={index === selected}
          icon={icons[result.id]}
          onSelect={onSelect}
          onRun={onRun}
        />
      ))}
    </ul>
  );
}
