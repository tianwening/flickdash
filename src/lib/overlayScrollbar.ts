const HIDE_DELAY_MS = 750;
const USER_SCROLL_INTENT_MS = 320;
const MIN_THUMB_HEIGHT = 20;
const MAX_THUMB_HEIGHT = 32;
const DEFAULT_INSET_TOP = 6;
const DEFAULT_INSET_BOTTOM = 6;
const RAIL_INSET_RIGHT = 2;
const RAIL_WIDTH = 12;
const THUMB_INSET_Y = 2;

const SCROLL_INTENT_KEYS = new Set([
  "ArrowDown",
  "ArrowUp",
  "PageDown",
  "PageUp",
  "Home",
  "End",
]);

export interface ScrollbarMetrics {
  scrollable: boolean;
  trackHeight: number;
  thumbHeight: number;
  thumbTop: number;
  travel: number;
  maxScroll: number;
}

export function computeThumbOffset(
  scrollTop: number,
  maxScroll: number,
  travel: number,
): number {
  if (maxScroll <= 0 || travel <= 0) return THUMB_INSET_Y;
  const progress = Math.min(1, Math.max(0, scrollTop / maxScroll));
  return Math.round((THUMB_INSET_Y + travel * progress) * 10) / 10;
}

export function computeScrollbarMetrics(
  clientHeight: number,
  scrollHeight: number,
  scrollTop: number,
  insetTop: number = DEFAULT_INSET_TOP,
  insetBottom: number = DEFAULT_INSET_BOTTOM,
): ScrollbarMetrics {
  const maxScroll = scrollHeight - clientHeight;
  const trackHeight = clientHeight - insetTop - insetBottom;
  if (maxScroll <= 1 || trackHeight <= MIN_THUMB_HEIGHT) {
    return {
      scrollable: false,
      trackHeight: 0,
      thumbHeight: 0,
      thumbTop: 0,
      travel: 0,
      maxScroll: 0,
    };
  }
  const innerHeight = Math.max(MIN_THUMB_HEIGHT, trackHeight - THUMB_INSET_Y * 2);
  const maxThumb = Math.max(
    MIN_THUMB_HEIGHT,
    Math.min(MAX_THUMB_HEIGHT, Math.round(innerHeight * 0.45)),
  );
  const proportional = Math.round(innerHeight * (clientHeight / scrollHeight));
  const thumbHeight = Math.max(MIN_THUMB_HEIGHT, Math.min(innerHeight, maxThumb, proportional));
  const travel = Math.max(0, innerHeight - thumbHeight);
  const thumbTop = computeThumbOffset(scrollTop, maxScroll, travel);
  return {
    scrollable: true,
    trackHeight: Math.round(trackHeight),
    thumbHeight,
    thumbTop,
    travel,
    maxScroll,
  };
}

interface CachedGeometry {
  element: HTMLElement;
  rectTop: number;
  insetTop: number;
  clientHeight: number;
  scrollHeight: number;
  trackHeight: number;
  thumbHeight: number;
  travel: number;
  maxScroll: number;
}

function parseInset(raw: string | undefined, fallback: number): number {
  if (!raw) return fallback;
  const parsed = Number.parseFloat(raw);
  return Number.isFinite(parsed) && parsed >= 0 ? parsed : fallback;
}

function readInsets(element: HTMLElement): { top: number; bottom: number } {
  return {
    top: parseInset(element.dataset.scrollbarInsetTop, DEFAULT_INSET_TOP),
    bottom: parseInset(element.dataset.scrollbarInsetBottom, DEFAULT_INSET_BOTTOM),
  };
}

function nowMs(): number {
  return typeof performance !== "undefined" ? performance.now() : Date.now();
}

function isVerticallyScrollable(element: HTMLElement): boolean {
  if (!element.isConnected) return false;
  if (element.scrollHeight <= element.clientHeight + 1) return false;
  const style = window.getComputedStyle(element);
  return (
    style.overflowY === "auto" ||
    style.overflowY === "scroll" ||
    style.overflowY === "overlay"
  );
}

export function initOverlayScrollbar(): () => void {
  if (typeof document === "undefined" || typeof window === "undefined") {
    return () => {};
  }

  for (const stale of document.querySelectorAll(".fd-sb")) {
    stale.remove();
  }

  const rail = document.createElement("div");
  rail.className = "fd-sb";
  rail.style.width = `${RAIL_WIDTH}px`;
  rail.setAttribute("aria-hidden", "true");
  rail.setAttribute("data-no-drag", "");

  const thumb = document.createElement("div");
  thumb.className = "fd-sb-thumb";
  thumb.setAttribute("data-no-drag", "");
  rail.appendChild(thumb);

  document.body.appendChild(rail);

  let active: HTMLElement | null = null;
  let cached: CachedGeometry | null = null;
  let hideTimer: number | null = null;
  let hovering = false;
  let dragPointerId: number | null = null;
  let dragStartY = 0;
  let dragStartScrollTop = 0;
  let dragRafId: number | null = null;
  let pendingDragClientY = 0;
  let syncRafId: number | null = null;
  let lastUserScrollIntentAt = -Infinity;
  const lastScrollTops = new WeakMap<HTMLElement, number>();

  let renderedTop = -1;
  let renderedLeft = -1;
  let renderedHeight = -1;
  let renderedThumbHeight = -1;
  let renderedThumbTop = -1;

  const clearHideTimer = () => {
    if (hideTimer !== null) {
      window.clearTimeout(hideTimer);
      hideTimer = null;
    }
  };

  const clearSyncRaf = () => {
    if (syncRafId !== null) {
      window.cancelAnimationFrame(syncRafId);
      syncRafId = null;
    }
  };

  const invalidateCache = () => {
    cached = null;
  };

  const hideNow = () => {
    clearHideTimer();
    clearSyncRaf();
    hovering = false;
    invalidateCache();
    delete rail.dataset.visible;
    delete rail.dataset.expanded;
  };

  const scheduleHide = () => {
    clearHideTimer();
    if (hovering || dragPointerId !== null) return;
    hideTimer = window.setTimeout(() => {
      hideTimer = null;
      if (!hovering && dragPointerId === null) {
        invalidateCache();
        delete rail.dataset.visible;
        delete rail.dataset.expanded;
      }
    }, HIDE_DELAY_MS);
  };

  const applyThumbOffset = (thumbTop: number) => {
    if (thumbTop !== renderedThumbTop) {
      thumb.style.transform = `translate3d(0, ${thumbTop}px, 0)`;
      renderedThumbTop = thumbTop;
    }
  };

  const measureActive = (): CachedGeometry | null => {
    if (!active || !isVerticallyScrollable(active)) {
      active = null;
      hideNow();
      return null;
    }
    const rect = active.getBoundingClientRect();
    if (rect.width <= 0 || rect.height <= 0) {
      hideNow();
      return null;
    }
    const { top: insetTop, bottom: insetBottom } = readInsets(active);
    const clientHeight = active.clientHeight;
    const scrollHeight = active.scrollHeight;
    const metrics = computeScrollbarMetrics(
      clientHeight,
      scrollHeight,
      active.scrollTop,
      insetTop,
      insetBottom,
    );
    if (!metrics.scrollable) {
      hideNow();
      return null;
    }

    const nextTop = Math.round(rect.top + insetTop);
    const nextLeft = rect.right - RAIL_WIDTH - RAIL_INSET_RIGHT;
    if (nextTop !== renderedTop) {
      rail.style.top = `${nextTop}px`;
      renderedTop = nextTop;
    }
    if (nextLeft !== renderedLeft) {
      rail.style.left = `${nextLeft}px`;
      renderedLeft = nextLeft;
    }
    if (metrics.trackHeight !== renderedHeight) {
      rail.style.height = `${metrics.trackHeight}px`;
      renderedHeight = metrics.trackHeight;
    }
    if (metrics.thumbHeight !== renderedThumbHeight) {
      thumb.style.height = `${metrics.thumbHeight}px`;
      renderedThumbHeight = metrics.thumbHeight;
    }
    applyThumbOffset(metrics.thumbTop);
    cached = {
      element: active,
      rectTop: rect.top,
      insetTop,
      clientHeight,
      scrollHeight,
      trackHeight: metrics.trackHeight,
      thumbHeight: metrics.thumbHeight,
      travel: metrics.travel,
      maxScroll: metrics.maxScroll,
    };
    return cached;
  };

  const syncGeometry = (forceMeasure = false): boolean => {
    if (!active || !active.isConnected) {
      active = null;
      hideNow();
      return false;
    }
    if (
      !forceMeasure &&
      cached &&
      cached.element === active &&
      active.clientHeight === cached.clientHeight &&
      active.scrollHeight === cached.scrollHeight
    ) {
      const thumbTop = computeThumbOffset(active.scrollTop, cached.maxScroll, cached.travel);
      applyThumbOffset(thumbTop);
      return true;
    }
    return measureActive() !== null;
  };

  const scheduleSync = () => {
    if (syncRafId !== null) return;
    syncRafId = window.requestAnimationFrame(() => {
      syncRafId = null;
      if (!active) return;
      if (!syncGeometry()) return;
      rail.dataset.visible = "true";
      if (hovering || dragPointerId !== null) {
        rail.dataset.expanded = "true";
      }
      scheduleHide();
    });
  };

  const markUserScrollIntent = () => {
    lastUserScrollIntentAt = nowMs();
  };

  const handleKeyDown = (event: KeyboardEvent) => {
    if (SCROLL_INTENT_KEYS.has(event.key)) {
      lastUserScrollIntentAt = nowMs();
    }
  };

  const handleScroll = (event: Event) => {
    const raw = event.target;
    const target = raw === document ? document.documentElement : raw;
    if (!(target instanceof HTMLElement)) return;
    if (dragPointerId !== null && active === target) {
      lastScrollTops.set(target, target.scrollTop);
      return;
    }
    if (!target.isConnected || target.scrollHeight <= target.clientHeight + 1) {
      if (active === target) hideNow();
      return;
    }
    const previousTop = lastScrollTops.get(target);
    const currentTop = target.scrollTop;
    lastScrollTops.set(target, currentTop);

    const alreadyVisibleForTarget =
      active === target && rail.dataset.visible === "true";
    const hasRecentIntent = nowMs() - lastUserScrollIntentAt <= USER_SCROLL_INTENT_MS;
    const actuallyMoved = previousTop === undefined || Math.abs(currentTop - previousTop) > 0.5;

    if (!alreadyVisibleForTarget) {
      if (!hasRecentIntent || !actuallyMoved) {
        return;
      }
    }

    if (active !== target) {
      hovering = false;
      invalidateCache();
      delete rail.dataset.expanded;
    }
    active = target;
    scheduleSync();
  };

  const handleDragPointerMove = (event: PointerEvent) => {
    if (event.pointerId !== dragPointerId || !active) return;
    pendingDragClientY = event.clientY;
    if (dragRafId !== null) return;
    dragRafId = window.requestAnimationFrame(() => {
      dragRafId = null;
      if (dragPointerId === null || !active || !active.isConnected) return;
      const geometry =
        cached &&
        cached.element === active &&
        active.clientHeight === cached.clientHeight &&
        active.scrollHeight === cached.scrollHeight
          ? cached
          : measureActive();
      if (!geometry || geometry.travel <= 0) return;
      const deltaY = pendingDragClientY - dragStartY;
      const nextScrollTop = Math.min(
        geometry.maxScroll,
        Math.max(0, dragStartScrollTop + (deltaY / geometry.travel) * geometry.maxScroll),
      );
      active.scrollTop = nextScrollTop;
      lastScrollTops.set(active, nextScrollTop);
      applyThumbOffset(computeThumbOffset(nextScrollTop, geometry.maxScroll, geometry.travel));
    });
  };

  const handleRailEnter = () => {
    if (rail.dataset.visible !== "true") return;
    hovering = true;
    clearHideTimer();
    if (active && syncGeometry(true)) {
      rail.dataset.visible = "true";
      rail.dataset.expanded = "true";
    }
  };

  const handleRailLeave = () => {
    hovering = false;
    if (dragPointerId === null) {
      delete rail.dataset.expanded;
      scheduleHide();
    }
  };

  const handleRailPointerDown = (event: PointerEvent) => {
    if (event.button !== 0 || !active || dragPointerId !== null) return;
    event.preventDefault();
    event.stopPropagation();
    const geometry = measureActive();
    if (!geometry || geometry.travel <= 0) return;

    if (event.target !== thumb) {
      const trackTop = geometry.rectTop + geometry.insetTop + THUMB_INSET_Y;
      const clickOffset = event.clientY - trackTop - geometry.thumbHeight / 2;
      const nextProgress = Math.min(1, Math.max(0, clickOffset / geometry.travel));
      const nextScrollTop = nextProgress * geometry.maxScroll;
      active.scrollTop = nextScrollTop;
      lastScrollTops.set(active, nextScrollTop);
      applyThumbOffset(computeThumbOffset(nextScrollTop, geometry.maxScroll, geometry.travel));
    }

    dragPointerId = event.pointerId;
    dragStartY = event.clientY;
    dragStartScrollTop = active.scrollTop;
    rail.dataset.visible = "true";
    rail.dataset.expanded = "true";
    clearHideTimer();
    rail.setPointerCapture(event.pointerId);
    window.addEventListener("pointermove", handleDragPointerMove);
  };

  const endDrag = (event?: PointerEvent) => {
    if (dragPointerId === null || (event && event.pointerId !== dragPointerId)) return;
    const pointerId = dragPointerId;
    dragPointerId = null;
    window.removeEventListener("pointermove", handleDragPointerMove);
    if (dragRafId !== null) {
      window.cancelAnimationFrame(dragRafId);
      dragRafId = null;
    }
    if (rail.hasPointerCapture(pointerId)) {
      rail.releasePointerCapture(pointerId);
    }
    // Pointer capture can suppress pointerleave until the drag ends.
    hovering = false;
    if (event?.type === "pointerup" && event.pointerType !== "touch") {
      const bounds = rail.getBoundingClientRect();
      hovering =
        event.clientX >= bounds.left && event.clientX < bounds.right &&
        event.clientY >= bounds.top && event.clientY < bounds.bottom;
    }
    if (!hovering) {
      delete rail.dataset.expanded;
      scheduleHide();
    }
  };

  const handleResize = () => {
    invalidateCache();
    if (active && rail.dataset.visible === "true") {
      syncGeometry(true);
    }
  };

  const handleBlur = () => {
    endDrag();
    hideNow();
  };

  const handleVisibilityChange = () => {
    if (document.hidden) {
      endDrag();
      hideNow();
    }
  };

  document.addEventListener("wheel", markUserScrollIntent, { capture: true, passive: true });
  document.addEventListener("touchmove", markUserScrollIntent, { capture: true, passive: true });
  document.addEventListener("keydown", handleKeyDown, { capture: true, passive: true });
  document.addEventListener("scroll", handleScroll, { capture: true, passive: true });
  window.addEventListener("pointerup", endDrag);
  window.addEventListener("pointercancel", endDrag);
  window.addEventListener("resize", handleResize, { passive: true });
  window.addEventListener("blur", handleBlur);
  document.addEventListener("visibilitychange", handleVisibilityChange);
  rail.addEventListener("pointerenter", handleRailEnter);
  rail.addEventListener("pointerleave", handleRailLeave);
  rail.addEventListener("pointerdown", handleRailPointerDown);
  rail.addEventListener("lostpointercapture", endDrag);

  return () => {
    clearHideTimer();
    clearSyncRaf();
    if (dragRafId !== null) window.cancelAnimationFrame(dragRafId);
    window.removeEventListener("pointermove", handleDragPointerMove);
    document.removeEventListener("wheel", markUserScrollIntent, { capture: true });
    document.removeEventListener("touchmove", markUserScrollIntent, { capture: true });
    document.removeEventListener("keydown", handleKeyDown, { capture: true });
    document.removeEventListener("scroll", handleScroll, { capture: true });
    window.removeEventListener("pointerup", endDrag);
    window.removeEventListener("pointercancel", endDrag);
    window.removeEventListener("resize", handleResize);
    window.removeEventListener("blur", handleBlur);
    document.removeEventListener("visibilitychange", handleVisibilityChange);
    rail.removeEventListener("pointerenter", handleRailEnter);
    rail.removeEventListener("pointerleave", handleRailLeave);
    rail.removeEventListener("pointerdown", handleRailPointerDown);
    rail.removeEventListener("lostpointercapture", endDrag);
    rail.remove();
  };
}
