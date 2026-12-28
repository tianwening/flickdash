import { useEffect, useState } from "react";

import { faviconDataUrl } from "../lib/favicon";

/**
 * The icon of a web host as a data URL, or null while it is still loading or
 * when the host has no icon.
 */
export function useFavicon(host: string | null): string | null {
  const [icon, setIcon] = useState<string | null>(null);

  useEffect(() => {
    if (!host) {
      setIcon(null);
      return;
    }
    let alive = true;
    setIcon(null);
    const timer = window.setTimeout(() => {
      void faviconDataUrl(host).then((url) => {
        if (alive) setIcon(url);
      });
    }, 32);
    return () => {
      window.clearTimeout(timer);
      alive = false;
    };
  }, [host]);

  return icon;
}
