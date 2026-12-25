import type { SearchResult } from "../types";

export interface CalcHistoryEntry {
  expression: string;
  answer: string;
  timestamp: number;
}

export const CALC_HISTORY_ID_PREFIX = "calc-history:";
const STORAGE_KEY = "flickdash.calcHistory.v1";
const MAX_ENTRIES = 15;

export function loadCalcHistory(): CalcHistoryEntry[] {
  if (typeof window === "undefined" || !window.localStorage) return [];
  try {
    const raw = window.localStorage.getItem(STORAGE_KEY);
    if (!raw) return [];
    const parsed = JSON.parse(raw);
    if (!Array.isArray(parsed)) return [];
    return parsed
      .filter(
        (item): item is CalcHistoryEntry =>
          Boolean(item) &&
          typeof item === "object" &&
          typeof item.expression === "string" &&
          typeof item.answer === "string" &&
          typeof item.timestamp === "number",
      )
      .slice(0, MAX_ENTRIES);
  } catch {
    return [];
  }
}

function saveCalcHistory(entries: CalcHistoryEntry[]): void {
  if (typeof window === "undefined" || !window.localStorage) return;
  try {
    window.localStorage.setItem(STORAGE_KEY, JSON.stringify(entries.slice(0, MAX_ENTRIES)));
  } catch {
    // Ignore storage quota or privacy-mode failures.
  }
}

export function recordCalcHistory(
  expression: string,
  answer: string,
  existing: CalcHistoryEntry[] = loadCalcHistory(),
): CalcHistoryEntry[] {
  const cleanExpr = expression.trim();
  const cleanAnswer = answer.trim();
  if (!cleanExpr || !cleanAnswer) return existing;
  const next: CalcHistoryEntry[] = [
    { expression: cleanExpr, answer: cleanAnswer, timestamp: Date.now() },
    ...existing.filter((item) => item.expression !== cleanExpr),
  ].slice(0, MAX_ENTRIES);
  saveCalcHistory(next);
  return next;
}

export function removeCalcHistory(
  expression: string,
  existing: CalcHistoryEntry[] = loadCalcHistory(),
): CalcHistoryEntry[] {
  const next = existing.filter((item) => item.expression !== expression);
  saveCalcHistory(next);
  return next;
}

export function clearCalcHistory(): CalcHistoryEntry[] {
  saveCalcHistory([]);
  return [];
}

export function mergeCalcHistoryResults(
  items: SearchResult[],
  history: CalcHistoryEntry[] = loadCalcHistory(),
): SearchResult[] {
  if (items.length === 0 || items[0]?.kind !== "calculator") return items;
  const currentExpr = items[0]?.subtitle?.trim() ?? "";
  const extra: SearchResult[] = history
    .filter((entry) => entry.expression !== currentExpr)
    .slice(0, 5)
    .map((entry) => ({
      id: `${CALC_HISTORY_ID_PREFIX}${entry.expression}`,
      kind: "calculator",
      title: `= ${entry.answer}`,
      subtitle: entry.expression,
      positions: [],
    }));
  if (extra.length === 0) return items;
  return [...items, ...extra];
}
