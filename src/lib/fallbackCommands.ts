import type { Subview } from "../launcher/subviews";
import type { SearchResult } from "../types";
import { looksLikeMathExpression } from "./calculatorDisplay";

export const FALLBACK_ID_PREFIX = "fallback:";
export const OPEN_URL_FALLBACK_ID = "fallback:open-url";

/**
 * Parses a launcher query into a normalized `http://` or `https://` URL when
 * the user types a web address, bare domain, or `localhost` target.
 */
export function parseDirectUrl(query: string): string | null {
  const trimmed = query.trim();
  if (!trimmed || /\s/.test(trimmed) || trimmed.includes("\\")) return null;
  if (/^(?:https?:\/\/)/i.test(trimmed)) {
    const rest = trimmed.replace(/^https?:\/\//i, "");
    const host = rest.split(/[/?#]/, 1)[0] ?? "";
    return host.length > 0 ? trimmed : null;
  }
  if (/^(?:localhost|127\.0\.0\.1)(?::\d{1,5})?(?:[/?#].*)?$/i.test(trimmed)) {
    return `http://${trimmed}`;
  }
  if (/^(?:\.\/|\/|~)/.test(trimmed)) return null;
  const match = /^([a-z0-9](?:[a-z0-9-]*[a-z0-9])?(?:\.[a-z0-9](?:[a-z0-9-]*[a-z0-9])?)+)(?::\d{1,5})?(?:[/?#].*)?$/i.exec(
    trimmed,
  );
  if (!match) return null;
  const host = match[1] ?? "";
  const tld = host.split(".").pop() ?? "";
  if (!/^[a-z]{2,24}$/i.test(tld)) return null;
  return `https://${trimmed}`;
}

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

export function directUrlForResult(result: SearchResult | null): string | null {
  return result?.id === OPEN_URL_FALLBACK_ID ? result.subtitle || null : null;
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
  const trimmed = query.trim();
  if (!trimmed || looksLikeMathExpression(trimmed)) return items;
  const directUrl = parseDirectUrl(trimmed);
  const urlItem: SearchResult | null = directUrl
    ? {
        id: OPEN_URL_FALLBACK_ID,
        kind: "builtin",
        title: "fallback.openUrl.title",
        subtitle: directUrl,
        positions: [],
      }
    : null;
  if (items.length > 0) {
    if (!urlItem || items.some((item) => item.id === OPEN_URL_FALLBACK_ID)) return items;
    return [urlItem, ...items];
  }
  const fallbacks = buildFallbackResults(trimmed);
  return urlItem ? [urlItem, ...fallbacks] : fallbacks;
}
