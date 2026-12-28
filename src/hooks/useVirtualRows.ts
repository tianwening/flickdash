import { useCallback, useLayoutEffect, useMemo, useRef, type RefObject } from "react";
import { defaultRangeExtractor, useVirtualizer, type Range } from "@tanstack/react-virtual";

export interface VirtualRow {
  key: string;
  estimate: number;
}

interface Options {
  rows: readonly VirtualRow[];
  viewport: RefObject<HTMLElement | null>;
  retain: readonly number[];
  active: number;
  /** Only an explicit navigation request follows selection. */
  navigation: number;
  resetKey: string;
  locale: string;
  overscan?: number;
  footer?: number;
  gap?: number;
  start?: number;
  initialHeight?: number;
}

/** The caller owns the scroll element and all logical selection and grouping. */
export function useVirtualRows({
  rows,
  viewport,
  retain,
  active,
  navigation,
  resetKey,
  locale,
  // WKWebView can deliver scroll events several frames before React commits
  // the new window. 12 rows (about 460 px) was too small for a fast fling and
  // exposed blank frames. 44 compact rows keep roughly the same 1.7K px
  // buffer as the taller Emoji grid while keeping the mounted window bounded.
  overscan = 44,
  footer = 0,
  gap = 0,
  start = 0,
  initialHeight = 0,
}: Options) {
  const getScrollElement = useCallback(() => viewport.current, [viewport]);
  const getItemKey = useCallback((index: number) => rows[index]?.key ?? String(index), [rows]);
  const estimateSize = useCallback((index: number) => rows[index]?.estimate ?? 0, [rows]);
  const retainKey = retain.join(",");
  const retainList = useMemo(
    () => (retainKey ? retainKey.split(",").map(Number) : []),
    [retainKey],
  );
  const rangeExtractor = useCallback(
    (range: Range) => {
      const indices = new Set(defaultRangeExtractor(range));
      for (const index of retainList) {
        if (index >= 0 && index < range.count) indices.add(index);
      }
      return Array.from(indices).sort((a, b) => a - b);
    },
    [retainList],
  );
  const virtual = useVirtualizer({
    count: rows.length,
    getScrollElement,
    getItemKey,
    estimateSize,
    overscan,
    gap,
    rangeExtractor,
    scrollPaddingEnd: footer,
    scrollMargin: start,
    initialRect: { width: 0, height: initialHeight },
    indexAttribute: "data-virtual-index",
    useFlushSync: false,
    useAnimationFrameWithResizeObserver: true,
  });
  const lastNavigation = useRef(navigation);
  const lastResetKey = useRef(resetKey);
  const lastLocale = useRef(locale);
  useLayoutEffect(() => {
    const resetChanged = lastResetKey.current !== resetKey;
    lastResetKey.current = resetKey;
    const el = viewport.current;
    if (!el || (!resetChanged && el.scrollTop === 0)) return;
    if (el.scrollTop !== 0) virtual.scrollToOffset(0);
  }, [virtual, resetKey, viewport]);
  useLayoutEffect(() => {
    if (lastNavigation.current === navigation) return;
    lastNavigation.current = navigation;
    if (active < 0) return;
    if (active === 0) virtual.scrollToOffset(0);
    else virtual.scrollToIndex(active, { align: "auto" });
  }, [active, navigation, virtual]);
  useLayoutEffect(() => {
    const measure = () => {
      virtual.measure();
      for (const node of virtual.elementsCache.values()) virtual.measureElement(node);
    };
    if (lastLocale.current !== locale) {
      lastLocale.current = locale;
      measure();
    }
    window.addEventListener("resize", measure);
    window.visualViewport?.addEventListener("resize", measure);
    return () => {
      window.removeEventListener("resize", measure);
      window.visualViewport?.removeEventListener("resize", measure);
    };
  }, [virtual, locale]);
  return {
    visible: virtual.getVirtualItems(),
    height: virtual.getTotalSize(),
    measure: virtual.measureElement,
    start,
  };
}
