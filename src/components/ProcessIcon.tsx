import { useEffect, useRef, useState, type ReactNode } from "react";
import { processIcon } from "../ipc";

const CACHE_LIMIT = 256;
const iconCache = new Map<string, string | null>();
const pendingRequests = new Map<string, Promise<string | null>>();

function remember(path: string, value: string | null): void {
  iconCache.delete(path);
  iconCache.set(path, value);
  while (iconCache.size > CACHE_LIMIT) {
    const oldest = iconCache.keys().next().value;
    if (oldest === undefined) break;
    iconCache.delete(oldest);
  }
}

function fetchIcon(path: string): Promise<string | null> {
  if (iconCache.has(path)) {
    return Promise.resolve(iconCache.get(path) ?? null);
  }
  const existing = pendingRequests.get(path);
  if (existing) return existing;
  const promise = processIcon(path)
    .then((result) => {
      remember(path, result);
      pendingRequests.delete(path);
      return result;
    })
    .catch(() => {
      remember(path, null);
      pendingRequests.delete(path);
      return null;
    });
  pendingRequests.set(path, promise);
  return promise;
}

export function clearProcessIconCache(): void {
  iconCache.clear();
}

interface ProcessIconProps {
  /** Application bundle or executable path reported by the process list. */
  path: string | null | undefined;
  fallback: ReactNode;
  size?: number;
}

/**
 * The icon of the application behind a process. Rows without an application
 * path, and executables whose icon cannot be read, keep the fallback glyph.
 * Icons load only when the row approaches the viewport and are cached by path,
 * so helper processes that share an application ask for it once.
 */
export function ProcessIcon({ path, fallback, size = 24 }: ProcessIconProps) {
  const normalized = path?.trim() || null;
  const cached =
    normalized && iconCache.has(normalized) ? (iconCache.get(normalized) ?? null) : undefined;
  const [src, setSrc] = useState<string | null>(cached ?? null);
  const [visible, setVisible] = useState(!normalized || cached !== undefined);
  const hostRef = useRef<HTMLSpanElement>(null);

  useEffect(() => {
    if (!normalized) {
      setSrc(null);
      setVisible(true);
      return;
    }
    if (iconCache.has(normalized)) {
      setSrc(iconCache.get(normalized) ?? null);
      setVisible(true);
      return;
    }
    setSrc(null);
    setVisible(false);
  }, [normalized]);

  useEffect(() => {
    if (!normalized || visible) return;
    const node = hostRef.current;
    if (!node || typeof IntersectionObserver === "undefined") {
      setVisible(true);
      return;
    }
    const observer = new IntersectionObserver(
      (entries) => {
        if (entries.some((entry) => entry.isIntersecting)) {
          setVisible(true);
          observer.disconnect();
        }
      },
      { rootMargin: "160px" },
    );
    observer.observe(node);
    return () => observer.disconnect();
  }, [normalized, visible]);

  useEffect(() => {
    if (!normalized || !visible || iconCache.has(normalized)) return;
    let active = true;
    void fetchIcon(normalized).then((loaded) => {
      if (active) setSrc(loaded);
    });
    return () => {
      active = false;
    };
  }, [normalized, visible]);

  if (src) {
    return (
      <img
        src={src}
        alt=""
        aria-hidden="true"
        style={{ width: size, height: size }}
        className="shrink-0 rounded-[6px] object-contain"
      />
    );
  }

  return (
    <span ref={hostRef} className="inline-flex items-center justify-center" aria-hidden="true">
      {fallback}
    </span>
  );
}
