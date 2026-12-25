import type { Subview } from "../launcher/subviews";
import type { SearchResult } from "../types";
import { looksLikeMathExpression } from "./calculatorDisplay";

export const FALLBACK_ID_PREFIX = "fallback:";

const FALLBACK_SUBVIEWS: Record<string, Subview> = {
  "fallback:files": "files",
  "fallback:snippets": "snippets",
  "fallback:bookmarks": "bookmarks",
  "fallback:notes": "notes",
  "fallback:store": "store",
};

export function isFallbackResult(result: { id: string }): boolean {
  return result.id.startsWith(FALLBACK_ID_PREFIX);
}

export function fallbackSubviewForId(id: string): Subview | null {
  return FALLBACK_SUBVIEWS[id] ?? null;
}

export function buildFallbackResults(query: string): SearchResult[] {
  if (!query.trim()) return [];
  return [
    {
      id: "fallback:files",
      kind: "builtin",
      title: "fallback.searchFiles.title",
      subtitle: "fallback.searchFiles.subtitle",
      positions: [],
    },
    {
      id: "fallback:snippets",
      kind: "builtin",
      title: "fallback.searchSnippets.title",
      subtitle: "fallback.searchSnippets.subtitle",
      positions: [],
    },
    {
      id: "fallback:bookmarks",
      kind: "builtin",
      title: "fallback.searchBookmarks.title",
      subtitle: "fallback.searchBookmarks.subtitle",
      positions: [],
    },
    {
      id: "fallback:notes",
      kind: "builtin",
      title: "fallback.searchNotes.title",
      subtitle: "fallback.searchNotes.subtitle",
      positions: [],
    },
    {
      id: "fallback:store",
      kind: "builtin",
      title: "fallback.store.title",
      subtitle: "fallback.store.subtitle",
      positions: [],
    },
  ];
}

export function withFallbackResults(items: SearchResult[], query: string): SearchResult[] {
  if (items.length > 0) return items;
  const trimmed = query.trim();
  if (!trimmed || looksLikeMathExpression(trimmed)) return items;
  return buildFallbackResults(trimmed);
}
