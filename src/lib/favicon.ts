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

/** How long a host without a usable icon waits before another attempt. */
const FAILURE_RETRY_MS = 5 * 60 * 1000;

interface CachedIcon {
  icon: string | null;
  expiresAt: number;
}

/** The icons that are already known, by host. */
const cache = new Map<string, CachedIcon>();

/** The requests that are still running, by host. */
const pending = new Map<string, Promise<string | null>>();

function remember(host: string, icon: string | null) {
  if (cache.size >= 256) {
    const oldest = cache.keys().next().value;
    if (oldest !== undefined) cache.delete(oldest);
  }
  cache.set(host, {
    icon,
    expiresAt: icon === null ? Date.now() + FAILURE_RETRY_MS : Number.POSITIVE_INFINITY,
  });
  pending.delete(host);
}

/**
 * The icon of a host as a data URL.
 *
 * The backend owns the disk cache, so the icon is downloaded once and every
 * later request is answered from that cache. This map only avoids sending
 * the same request twice while it is running.
 */
export function faviconDataUrl(host: string): Promise<string | null> {
  const cached = cache.get(host);
  if (cached) {
    if (cached.icon !== null || cached.expiresAt > Date.now()) {
      return Promise.resolve(cached.icon);
    }
    cache.delete(host);
  }
  const running = pending.get(host);
  if (running) return running;
  const request = faviconFetch(host)
    .then((url) => {
      remember(host, url ?? null);
      return url ?? null;
    })
    .catch(() => {
      remember(host, null);
      return null;
    });
  pending.set(host, request);
  return request;
}
