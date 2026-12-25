import type { SearchResult } from "../types";

const PLACEHOLDER_PATTERN = /\{(query|argument(?:\s+[^}]*)?)\}/gi;
const ARG_NAME_PATTERN = /\bname\s*=\s*(?:"([^"]+)"|'([^']+)'|([^\s}]+))/i;
const PERCENT_ENCODED_FALSE_PATTERN = /\bpercent-encoded\s*=\s*(?:"false"|'false'|false(?=\s|$))/i;

/**
 * Returns true when a URL template contains `{Query}`, `{argument}`, or
 * `{argument name="..."}` (case-insensitive).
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
 * Returns the display label of the first `{Query}` / `{argument}` placeholder
 * (using `name="..."` when provided, otherwise preserving the keyword casing),
 * or `null` when none is present.
 */
export function getQuickLinkPlaceholderLabel(url: string): string | null {
  const match = /\{(query|argument(?:\s+[^}]*)?)\}/i.exec(url);
  if (!match) return null;
  const inner = match[1];
  const named = ARG_NAME_PATTERN.exec(inner);
  if (named) {
    const label = (named[1] ?? named[2] ?? named[3] ?? "").trim();
    if (label) return label;
  }
  return inner.split(/\s+/)[0] ?? null;
}

/**
 * Replaces all `{Query}` / `{argument}` placeholders (case-insensitive)
 * with the query value (URL-encoded unless `percent-encoded="false"`).
 */
export function applyQuickLinkPlaceholder(url: string, value: string): string {
  const trimmed = value.trim();
  const encoded = encodeURIComponent(trimmed);
  PLACEHOLDER_PATTERN.lastIndex = 0;
  return url.replace(PLACEHOLDER_PATTERN, (_full, inner: string) =>
    PERCENT_ENCODED_FALSE_PATTERN.test(inner) ? trimmed : encoded,
  );
}
