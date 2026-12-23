const failedHosts = new Set<string>();

/** Extracts a normalized lowercase hostname (without leading `www.`) from a URL string. */
export function normalizeHost(rawUrl: string | null | undefined): string | null {
  if (!rawUrl || typeof rawUrl !== "string") return null;
  const trimmed = rawUrl.trim();
  if (!trimmed) return null;
  try {
    const parsed = new URL(trimmed);
    if (parsed.protocol !== "http:" && parsed.protocol !== "https:") return null;
    const host = parsed.hostname.toLowerCase().replace(/^www\./, "");
    return host || null;
  } catch {
    return null;
  }
}

/** Returns a domain-keyed favicon URL unless that host already failed to load. */
export function faviconUrlFor(rawUrl: string | null | undefined): { host: string; url: string } | null {
  const host = normalizeHost(rawUrl);
  if (!host || failedHosts.has(host)) return null;
  return {
    host,
    url: `https://www.google.com/s2/favicons?sz=64&domain=${encodeURIComponent(host)}`,
  };
}

export function markFaviconFailed(host: string): void {
  failedHosts.add(host);
}
