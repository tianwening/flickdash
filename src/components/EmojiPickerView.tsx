import { memo, useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  EMOJI_SECTION_LABEL_KEYS,
  applySkinTone,
  displayEmojiName,
  type EmojiEntry,
  type EmojiSection,
  type EmojiSkinTone,
} from "../lib/emojiLogic";
import { useI18n } from "../i18n/i18n";
import { EmptyState } from "./ui/EmptyState";
import { LoadingState } from "./ui/LoadingState";

const COLS = 8;
const CELL_H = 44;
const ROW_GAP = 4;
const ROW_STRIDE = CELL_H + ROW_GAP;
const HEADER_H = 24;
const SECTION_GAP = 10;
const DEFAULT_VIEWPORT_H = 460;
const OVERSCAN_PX = 240;
const FOOTER_INSET_PX = 56;

type VirtualItem =
  | {
      kind: "header";
      key: string;
      top: number;
      height: number;
      labelKey: (typeof EMOJI_SECTION_LABEL_KEYS)[EmojiSection["id"]];
      count: number;
    }
  | {
      kind: "row";
      key: string;
      top: number;
      height: number;
      sectionId: EmojiSection["id"];
      startIndex: number;
      entries: readonly EmojiEntry[];
    };

interface VirtualLayout {
  items: VirtualItem[];
  totalHeight: number;
  rowTops: Float32Array;
}

function buildVirtualLayout(sections: readonly EmojiSection[]): VirtualLayout {
  const items: VirtualItem[] = [];
  let flatCount = 0;
  for (const section of sections) {
    flatCount += section.entries.length;
  }
  const rowTops = new Float32Array(flatCount);
  let y = 6;
  let flatIndex = 0;

  for (let s = 0; s < sections.length; s++) {
    const section = sections[s];
    if (s > 0) y += SECTION_GAP;
    items.push({
      kind: "header",
      key: `h:${section.id}`,
      top: y,
      height: HEADER_H,
      labelKey: EMOJI_SECTION_LABEL_KEYS[section.id],
      count: section.entries.length,
    });
    y += HEADER_H;

    for (let i = 0; i < section.entries.length; i += COLS) {
      const slice = section.entries.slice(i, i + COLS);
      const start = flatIndex;
      for (let c = 0; c < slice.length; c++) {
        rowTops[flatIndex++] = y;
      }
      items.push({
        kind: "row",
        key: `r:${section.id}:${i}`,
        top: y,
        height: CELL_H,
        sectionId: section.id,
        startIndex: start,
        entries: slice,
      });
      y += ROW_STRIDE;
    }
  }

  return { items, totalHeight: y + 6, rowTops };
}

function findFirstVisibleIndex(items: readonly VirtualItem[], targetY: number): number {
  let low = 0;
  let high = items.length - 1;
  let result = 0;
  while (low <= high) {
    const mid = (low + high) >> 1;
    const item = items[mid];
    if (item.top + item.height >= targetY) {
      result = mid;
      high = mid - 1;
    } else {
      low = mid + 1;
    }
  }
  return result;
}

interface EmojiRowProps {
  top: number;
  sectionId: EmojiSection["id"];
  startIndex: number;
  entries: readonly EmojiEntry[];
  selectedCol: number;
  skinTone: EmojiSkinTone;
  pinnedSet: ReadonlySet<string>;
  locale: string;
  onSelect: (index: number) => void;
  onActivate: (entry: EmojiEntry) => void;
}

const EmojiRow = memo(function EmojiRow({
  top,
  sectionId,
  startIndex,
  entries,
  selectedCol,
  skinTone,
  pinnedSet,
  locale,
  onSelect,
  onActivate,
}: EmojiRowProps) {
  return (
    <div
      style={{ top, height: CELL_H }}
      className="absolute right-0 left-0 grid grid-cols-8 gap-1"
    >
      {entries.map((entry, offset) => {
        const flatIndex = startIndex + offset;
        const isSelected = offset === selectedCol;
        const rendered = applySkinTone(entry.char, skinTone, entry.supportsSkinTone);
        const showPinDot = sectionId !== "pinned" && pinnedSet.has(entry.char);
        const label = displayEmojiName(entry, locale);
        return (
          <button
            key={`${sectionId}:${entry.char}`}
            type="button"
            role="option"
            aria-selected={isSelected}
            aria-label={label}
            data-index={flatIndex}
            title={label}
            onMouseEnter={() => onSelect(flatIndex)}
            onClick={() => onActivate(entry)}
            className={[
              "relative flex h-11 items-center justify-center rounded-[10px] leading-none transition-colors",
              entry.isSymbol ? "font-sans text-[19px] text-foreground" : "text-[24px]",
              isSelected ? "bg-accent" : "hover:bg-elevated/70",
            ].join(" ")}
          >
            <span>{rendered}</span>
            {showPinDot ? (
              <span
                className="pointer-events-none absolute top-1.5 right-1.5 h-1.5 w-1.5 rounded-full bg-primary/75"
                aria-hidden="true"
              />
            ) : null}
          </button>
        );
      })}
    </div>
  );
});

interface EmojiPickerViewProps {
  sections: EmojiSection[];
  selectedIndex: number;
  skinTone: EmojiSkinTone;
  pinnedChars?: readonly string[];
  loading?: boolean;
  onSelect: (index: number) => void;
  onActivate: (entry: EmojiEntry) => void;
}

export function EmojiPickerView({
  sections,
  selectedIndex,
  skinTone,
  pinnedChars = [],
  loading = false,
  onSelect,
  onActivate,
}: EmojiPickerViewProps) {
  const { locale, t } = useI18n();
  const rootRef = useRef<HTMLDivElement | null>(null);
  const pointerSelectedRef = useRef(false);
  const didResetScrollRef = useRef(false);
  const [viewport, setViewport] = useState({ scrollTop: 0, height: DEFAULT_VIEWPORT_H });

  const pinnedSet = useMemo(() => new Set(pinnedChars), [pinnedChars]);
  const layout = useMemo(() => buildVirtualLayout(sections), [sections]);

  const handleHoverSelect = useCallback(
    (index: number) => {
      pointerSelectedRef.current = true;
      onSelect(index);
    },
    [onSelect],
  );

  useEffect(() => {
    if (didResetScrollRef.current) return;
    const scrollEl = rootRef.current?.closest<HTMLElement>(".body");
    if (!scrollEl) return;
    didResetScrollRef.current = true;
    scrollEl.scrollTop = 0;
  }, [layout.items.length]);

  useEffect(() => {
    const scrollEl = rootRef.current?.closest<HTMLElement>(".body");
    if (!scrollEl) return;

    let rafId = 0;
    const sync = () => {
      rafId = 0;
      setViewport((prev) => {
        const nextTop = scrollEl.scrollTop;
        const nextHeight = scrollEl.clientHeight || DEFAULT_VIEWPORT_H;
        if (prev.scrollTop === nextTop && prev.height === nextHeight) {
          return prev;
        }
        return { scrollTop: nextTop, height: nextHeight };
      });
    };

    const onScroll = () => {
      if (rafId === 0) {
        rafId = window.requestAnimationFrame(sync);
      }
    };

    sync();
    scrollEl.addEventListener("scroll", onScroll, { passive: true });
    const resizeObserver =
      typeof ResizeObserver === "function" ? new ResizeObserver(onScroll) : null;
    resizeObserver?.observe(scrollEl);

    return () => {
      scrollEl.removeEventListener("scroll", onScroll);
      resizeObserver?.disconnect();
      if (rafId !== 0) window.cancelAnimationFrame(rafId);
    };
  }, [layout.items.length]);

  useEffect(() => {
    if (pointerSelectedRef.current) {
      pointerSelectedRef.current = false;
      return;
    }
    if (selectedIndex < 0 || selectedIndex >= layout.rowTops.length) return;
    const scrollEl = rootRef.current?.closest<HTMLElement>(".body");
    if (!scrollEl) return;
    const rowTop = layout.rowTops[selectedIndex];
    const rowBottom = rowTop + CELL_H;
    const viewTop = scrollEl.scrollTop;
    const viewBottom = viewTop + (scrollEl.clientHeight || DEFAULT_VIEWPORT_H) - FOOTER_INSET_PX;
    if (rowTop < viewTop + 6) {
      scrollEl.scrollTop = Math.max(0, rowTop - 6);
    } else if (rowBottom > viewBottom) {
      scrollEl.scrollTop = Math.max(0, rowBottom - (scrollEl.clientHeight || DEFAULT_VIEWPORT_H) + FOOTER_INSET_PX);
    }
  }, [selectedIndex, layout.rowTops]);

  if (loading && sections.length === 0) {
    return <LoadingState />;
  }

  if (sections.length === 0) {
    return (
      <EmptyState
        artwork="emoji"
        title={t("emoji.empty.title")}
        hint={t("emoji.empty.subtitle")}
      />
    );
  }

  const minY = Math.max(0, viewport.scrollTop - OVERSCAN_PX);
  const maxY = viewport.scrollTop + viewport.height + OVERSCAN_PX;
  const startIdx = findFirstVisibleIndex(layout.items, minY);
  const visible: VirtualItem[] = [];
  for (let i = startIdx; i < layout.items.length; i++) {
    const item = layout.items[i];
    if (item.top > maxY) break;
    visible.push(item);
  }

  return (
    <div
      ref={rootRef}
      role="listbox"
      aria-label={t("builtin.emoji.title")}
      style={{ height: layout.totalHeight }}
      className="relative w-full"
    >
      {visible.map((item) => {
        if (item.kind === "header") {
          return (
            <div
              key={item.key}
              style={{ top: item.top, height: item.height }}
              className="absolute right-0 left-0 flex items-center justify-between px-1.5 text-[11px] font-medium text-muted-foreground"
            >
              <span>{t(item.labelKey)}</span>
              <span className="tabular-nums text-faint-foreground">{item.count}</span>
            </div>
          );
        }
        const selectedCol =
          selectedIndex >= item.startIndex && selectedIndex < item.startIndex + item.entries.length
            ? selectedIndex - item.startIndex
            : -1;
        return (
          <EmojiRow
            key={item.key}
            top={item.top}
            sectionId={item.sectionId}
            startIndex={item.startIndex}
            entries={item.entries}
            selectedCol={selectedCol}
            skinTone={skinTone}
            pinnedSet={pinnedSet}
            locale={locale}
            onSelect={handleHoverSelect}
            onActivate={onActivate}
          />
        );
      })}
    </div>
  );
}
