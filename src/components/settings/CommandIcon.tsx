import { useEffect, useRef, useState, type ReactNode } from "react";
import { commandIcon } from "../../ipc";
import type { IconColorClass } from "./Controls";

const PLUGIN_TILE_COLORS: readonly IconColorClass[] = [
  "sc-c-blue",
  "sc-c-cyan",
  "sc-c-green",
  "sc-c-indigo",
  "sc-c-orange",
  "sc-c-pink",
  "sc-c-purple",
  "sc-c-teal",
  "sc-c-yellow",
];

/** Deterministic accent tile color derived from a plugin identifier. */
export function pluginIconColor(pluginId: string): IconColorClass {
  let hash = 0;
  for (let i = 0; i < pluginId.length; i += 1) {
    hash = (hash * 31 + pluginId.charCodeAt(i)) >>> 0;
  }
  return PLUGIN_TILE_COLORS[hash % PLUGIN_TILE_COLORS.length];
}

const iconCache = new Map<string, string | null>();
const pendingRequests = new Map<string, Promise<string | null>>();

function fetchIcon(id: string): Promise<string | null> {
  if (iconCache.has(id)) {
    return Promise.resolve(iconCache.get(id) ?? null);
  }
  const existing = pendingRequests.get(id);
  if (existing) return existing;
  const promise = commandIcon(id)
    .then((result) => {
      iconCache.set(id, result);
      pendingRequests.delete(id);
      return result;
    })
    .catch(() => {
      iconCache.set(id, null);
      pendingRequests.delete(id);
      return null;
    });
  pendingRequests.set(id, promise);
  return promise;
}

export function clearCommandIconCache(): void {
  iconCache.clear();
}

interface CommandIconProps {
  id: string;
  fallback: ReactNode;
  size?: number;
}

export function CommandIcon({ id, fallback, size = 30 }: CommandIconProps) {
  const cached = iconCache.has(id) ? iconCache.get(id) ?? null : undefined;
  const [src, setSrc] = useState<string | null>(cached ?? null);
  const [visible, setVisible] = useState(cached !== undefined);
  const hostRef = useRef<HTMLSpanElement>(null);

  useEffect(() => {
    if (iconCache.has(id)) {
      setSrc(iconCache.get(id) ?? null);
      setVisible(true);
      return;
    }
    setSrc(null);
    setVisible(false);
  }, [id]);

  useEffect(() => {
    if (visible) return;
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
      { rootMargin: "120px" },
    );
    observer.observe(node);
    return () => observer.disconnect();
  }, [visible, id]);

  useEffect(() => {
    if (!visible || iconCache.has(id)) return;
    let active = true;
    void fetchIcon(id).then((loaded) => {
      if (active) setSrc(loaded);
    });
    return () => {
      active = false;
    };
  }, [id, visible]);

  if (src) {
    return (
      <img
        src={src}
        alt=""
        aria-hidden="true"
        style={{ width: size, height: size, borderRadius: size <= 24 ? 6 : 8 }}
        className="shrink-0 object-contain"
      />
    );
  }

  return (
    <span
      ref={hostRef}
      style={{ width: size, height: size }}
      className="inline-flex shrink-0 items-center justify-center"
    >
      {fallback}
    </span>
  );
}
