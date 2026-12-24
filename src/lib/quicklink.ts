import type { SearchResult } from "../types";

const PLACEHOLDER_PATTERN = /\{(query|argument)\}/gi;

/**
 * Returns true when a URL template contains `{Query}` or `{argument}`
 * (case-insensitive).
 */
export function hasQuickLinkPlaceholder(url: string): boolean {
  PLACEHOLDER_PATTERN.lastIndex = 0;
  return PLACEHOLDER_PATTERN.test(url);
}

/**
 * Returns true when a search result is a quick link whose target URL
 * requires a user-supplied query argument.
 */
export function isParameterizedQuickLink(
  result: SearchResult | null | undefined,
): boolean {
  return (
    result?.kind === "link" &&
    typeof result.subtitle === "string" &&
    hasQuickLinkPlaceholder(result.subtitle)
  );
}

/**
 * Returns the first `{Query}` / `{argument}` placeholder name (preserving
 * its original casing), or `null` when none is present.
 */
export function getQuickLinkPlaceholderLabel(url: string): string | null {
  const match = /\{(query|argument)\}/i.exec(url);
  return match ? match[1] : null;
}

/**
 * Replaces all `{Query}` / `{argument}` placeholders (case-insensitive)
 * with the URL-encoded query value.
 */
export function applyQuickLinkPlaceholder(url: string, value: string): string {
  const encoded = encodeURIComponent(value.trim());
  return url.replace(PLACEHOLDER_PATTERN, encoded);
}
