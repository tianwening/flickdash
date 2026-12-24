import { useEffect, useRef, useState, type ReactNode } from "react";
import { commandIcon } from "../../ipc";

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
}

export function CommandIcon({ id, fallback }: CommandIconProps) {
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
        className="h-[30px] w-[30px] rounded-[8px] object-contain"
      />
    );
  }

  return (
    <span ref={hostRef} className="inline-flex h-[30px] w-[30px] items-center justify-center">
      {fallback}
    </span>
  );
}
