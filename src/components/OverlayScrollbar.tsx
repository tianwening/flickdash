import { useCallback, useEffect, useRef, useState, type RefObject } from "react";

interface OverlayScrollbarProps {
  scrollRef: RefObject<HTMLElement | null>;
  resetKey?: string;
  bottomInset?: number;
  topInset?: number;
}

const MIN_THUMB_HEIGHT = 20;
const MAX_THUMB_HEIGHT = 32;
const HIDE_DELAY_MS = 750;

function computeThumbHeight(
  clientHeight: number,
  scrollHeight: number,
  trackHeight: number,
): number {
  const proportional = trackHeight * (clientHeight / scrollHeight);
  return Math.max(MIN_THUMB_HEIGHT, Math.min(trackHeight, MAX_THUMB_HEIGHT, proportional));
}

export function OverlayScrollbar({
  scrollRef,
  resetKey,
  bottomInset = 52,
  topInset = 6,
}: OverlayScrollbarProps) {
  const trackRef = useRef<HTMLDivElement | null>(null);
  const hideTimerRef = useRef<number | null>(null);
  const dragStateRef = useRef<{ startY: number; startScrollTop: number } | null>(null);
  const [metrics, setMetrics] = useState({
    scrollable: false,
    thumbHeight: 0,
    thumbTop: 0,
  });
  const [scrolling, setScrolling] = useState(false);
  const [hovered, setHovered] = useState(false);
  const [dragging, setDragging] = useState(false);

  const measure = useCallback(() => {
    const container = scrollRef.current;
    if (!container) {
      setMetrics({ scrollable: false, thumbHeight: 0, thumbTop: 0 });
      return;
    }
    const { scrollTop, scrollHeight, clientHeight } = container;
    const maxScroll = scrollHeight - clientHeight;
    if (maxScroll <= 1) {
      setMetrics({ scrollable: false, thumbHeight: 0, thumbTop: 0 });
      return;
    }
    const trackHeight = Math.max(0, clientHeight - topInset - bottomInset);
    if (trackHeight <= 0) {
      setMetrics({ scrollable: false, thumbHeight: 0, thumbTop: 0 });
      return;
    }
    const thumbHeight = computeThumbHeight(clientHeight, scrollHeight, trackHeight);
    const maxThumbTop = Math.max(0, trackHeight - thumbHeight);
    const thumbTop = maxScroll > 0 ? Math.min(maxThumbTop, (scrollTop / maxScroll) * maxThumbTop) : 0;
    setMetrics({
      scrollable: true,
      thumbHeight,
      thumbTop,
    });
  }, [bottomInset, scrollRef, topInset]);

  useEffect(() => {
    const container = scrollRef.current;
    if (!container) return;

    const clearHideTimer = () => {
      if (hideTimerRef.current !== null) {
        window.clearTimeout(hideTimerRef.current);
        hideTimerRef.current = null;
      }
    };

    const onScroll = () => {
      measure();
      setScrolling(true);
      clearHideTimer();
      hideTimerRef.current = window.setTimeout(() => {
        setScrolling(false);
        hideTimerRef.current = null;
      }, HIDE_DELAY_MS);
    };

    measure();
    container.addEventListener("scroll", onScroll, { passive: true });
    const observer = new ResizeObserver(() => {
      measure();
    });
    observer.observe(container);
    if (container.firstElementChild) {
      observer.observe(container.firstElementChild);
    }
    const mutationObserver = new MutationObserver(() => {
      measure();
    });
    mutationObserver.observe(container, { childList: true, subtree: true });

    return () => {
      clearHideTimer();
      container.removeEventListener("scroll", onScroll);
      observer.disconnect();
      mutationObserver.disconnect();
    };
  }, [measure, resetKey, scrollRef]);

  useEffect(() => {
    if (!dragging) return;
    const onPointerMove = (event: PointerEvent) => {
      const drag = dragStateRef.current;
      const container = scrollRef.current;
      if (!drag || !container) return;
      const { scrollHeight, clientHeight } = container;
      const maxScroll = scrollHeight - clientHeight;
      const trackHeight = Math.max(0, clientHeight - topInset - bottomInset);
      const thumbHeight = computeThumbHeight(clientHeight, scrollHeight, trackHeight);
      const maxThumbTop = Math.max(1, trackHeight - thumbHeight);
      const deltaY = event.clientY - drag.startY;
      container.scrollTop = drag.startScrollTop + (deltaY / maxThumbTop) * maxScroll;
    };
    const onPointerUp = () => {
      dragStateRef.current = null;
      setDragging(false);
    };
    window.addEventListener("pointermove", onPointerMove);
    window.addEventListener("pointerup", onPointerUp);
    return () => {
      window.removeEventListener("pointermove", onPointerMove);
      window.removeEventListener("pointerup", onPointerUp);
    };
  }, [bottomInset, dragging, scrollRef, topInset]);

  const handleTrackPointerDown = useCallback(
    (event: React.PointerEvent<HTMLDivElement>) => {
      if (event.button !== 0) return;
      event.preventDefault();
      event.stopPropagation();
      const container = scrollRef.current;
      const track = trackRef.current;
      if (!container || !track) return;
      const rect = track.getBoundingClientRect();
      const clickY = event.clientY - rect.top;
      const maxScroll = Math.max(0, container.scrollHeight - container.clientHeight);
      const maxThumbTop = Math.max(1, rect.height - metrics.thumbHeight);
      const targetThumbTop = Math.max(0, Math.min(maxThumbTop, clickY - metrics.thumbHeight / 2));
      container.scrollTop = (targetThumbTop / maxThumbTop) * maxScroll;
    },
    [metrics.thumbHeight, scrollRef],
  );

  const handleThumbPointerDown = useCallback(
    (event: React.PointerEvent<HTMLDivElement>) => {
      if (event.button !== 0) return;
      event.preventDefault();
      event.stopPropagation();
      const container = scrollRef.current;
      if (!container) return;
      dragStateRef.current = {
        startY: event.clientY,
        startScrollTop: container.scrollTop,
      };
      setDragging(true);
    },
    [scrollRef],
  );

  if (!metrics.scrollable) return null;

  const expanded = hovered || dragging;
  const visible = scrolling || expanded;

  return (
    <div
      ref={trackRef}
      data-no-drag
      aria-hidden="true"
      className={`absolute right-[4px] z-30 w-[12px] cursor-default select-none rounded-full transition-opacity duration-200 ${
        visible ? "opacity-100" : "opacity-0"
      }`}
      style={{ top: `${topInset}px`, bottom: `${bottomInset}px` }}
      onMouseEnter={() => setHovered(true)}
      onMouseLeave={() => setHovered(false)}
      onMouseDown={(event) => {
        event.stopPropagation();
      }}
      onPointerDown={handleTrackPointerDown}
    >
      <div
        className={`absolute inset-y-0 right-0 rounded-full transition-[width,background-color] duration-200 ${
          expanded ? "w-[9px] bg-border-strong/20" : "w-[5px] bg-transparent"
        }`}
      >
        <div
          data-no-drag
          className={`ml-auto mr-[1px] rounded-full transition-[width,background-color,opacity] duration-200 ${
            expanded
              ? "w-[6px] bg-faint-foreground/65 opacity-100"
              : "w-[3px] bg-faint-foreground/45 opacity-95"
          }`}
          style={{
            height: `${metrics.thumbHeight}px`,
            transform: `translateY(${metrics.thumbTop}px)`,
          }}
          onMouseDown={(event) => {
            event.stopPropagation();
          }}
          onPointerDown={handleThumbPointerDown}
        />
      </div>
    </div>
  );
}
