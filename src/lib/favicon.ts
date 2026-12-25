import { faviconFetch } from "../ipc";

/**
 * Extracts a normalized lowercase hostname (without leading `www.`) from a URL string.
 */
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

/** The icons that are already known, by host. */
const cache = new Map<string, string | null>();

/** The requests that are still running, by host. */
const pending = new Map<string, Promise<string | null>>();

/**
 * The icon of a host as a data URL.
 *
 * The backend owns the disk cache, so the icon is downloaded once and every
 * later request is answered from that cache. This map only avoids sending
 * the same request twice while it is running.
 */
export function faviconDataUrl(host: string): Promise<string | null> {
  const cached = cache.get(host);
  if (cached !== undefined) return Promise.resolve(cached);
  const running = pending.get(host);
  if (running) return running;
  const request = faviconFetch(host)
    .then((url) => {
      cache.set(host, url ?? null);
      pending.delete(host);
      return url ?? null;
    })
    .catch(() => {
      cache.set(host, null);
      pending.delete(host);
      return null;
    });
  pending.set(host, request);
  return request;
}
