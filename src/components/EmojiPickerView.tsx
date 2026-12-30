import { memo, useLayoutEffect, useMemo, useRef, type RefObject } from "react";
import {
  EMOJI_SECTION_LABEL_KEYS,
  EMOJI_GRID_COLUMNS,
  applySkinTone,
  displayEmojiName,
  type EmojiEntry,
  type EmojiSection,
  type EmojiSkinTone,
} from "../lib/emojiLogic";
import { useVirtualRows, type VirtualRow } from "../hooks/useVirtualRows";
import { useI18n } from "../i18n/i18n";
import { EmptyState } from "./ui/EmptyState";
import { LoadingState } from "./ui/LoadingState";

const CELL_H = 76;
const ROW_GAP = 8;
// WKWebView can let React commits trail a fast wheel or scrollbar drag by
// several frames (about 10 rows at full fling). This buffer keeps those rows
// mounted until the next commit so the scroller never exposes bare background.
// WebView2 (Chromium/DirectWrite) commits synchronously enough that a lighter
// overscan avoids rasterizing hundreds of color emoji glyphs offscreen.
const OVERSCAN_ROWS =
  typeof navigator !== "undefined" && /win/i.test(navigator.userAgent) ? 6 : 20;
const HEADER_H = 24;
const SECTION_GAP = 10;
const DEFAULT_VIEWPORT_H = 460;
const FOOTER_INSET_PX = 56;
const NO_PINNED_CHARS: readonly string[] = [];
/**
 * Keep emoji glyphs off WebKit's slow system-wide fallback. When the cell's
 * font stack ends in a family without emoji coverage (`sans-serif`,
 * `"PingFang SC"`, …), first layout of every new ZWJ / flag / recent-Unicode
 * cluster calls `systemFallbackFontForCharacterCluster` and stalls for
 * hundreds of milliseconds per cluster while scrolling. `"Apple Color Emoji"`
 * and `system-ui` cover clusters directly, so never add a generic family here.
 */
export const EMOJI_GLYPH_FONT_CLASS =
  "[font-family:'Apple_Color_Emoji','Segoe_UI_Emoji',system-ui]";

type EmojiVirtualRow = VirtualRow &
  (
    | {
      kind: "header";
      labelKey: (typeof EMOJI_SECTION_LABEL_KEYS)[EmojiSection["id"]];
      count: number;
    }
    | {
      kind: "row";
      sectionId: EmojiSection["id"];
      startIndex: number;
      entries: readonly EmojiEntry[];
    }
  );

interface VirtualLayout {
  items: EmojiVirtualRow[];
  rowByFlatIndex: Int32Array;
}

function buildVirtualLayout(sections: readonly EmojiSection[]): VirtualLayout {
  const items: EmojiVirtualRow[] = [];
  let flatCount = 0;
  for (const section of sections) {
    flatCount += section.entries.length;
  }
  const rowByFlatIndex = new Int32Array(flatCount);
  let flatIndex = 0;

  for (let s = 0; s < sections.length; s++) {
    const section = sections[s];
    const hasGap = s > 0;
    items.push({
      kind: "header",
      key: `h:${section.id}`,
      estimate: HEADER_H + (hasGap ? SECTION_GAP : 0),
      labelKey: EMOJI_SECTION_LABEL_KEYS[section.id],
      count: section.entries.length,
    });

    for (let i = 0; i < section.entries.length; i += EMOJI_GRID_COLUMNS) {
      const slice = section.entries.slice(i, i + EMOJI_GRID_COLUMNS);
      const start = flatIndex;
      const rowIndex = items.length;
      const isLastInSection = i + EMOJI_GRID_COLUMNS >= section.entries.length;
      for (let c = 0; c < slice.length; c++) {
        rowByFlatIndex[flatIndex++] = rowIndex;
      }
      items.push({
        kind: "row",
        key: `r:${section.id}:${i}`,
        estimate: CELL_H + (isLastInSection ? 0 : ROW_GAP),
        sectionId: section.id,
        startIndex: start,
        entries: slice,
      });
    }
  }

  return { items, rowByFlatIndex };
}

interface EmojiRowProps {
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
      style={{ height: CELL_H }}
      className="grid w-full grid-cols-8 gap-2"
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
              "relative flex h-full min-w-0 items-center justify-center rounded-[14px] leading-none",
              entry.isSymbol ? "text-[28px] text-foreground" : "text-[36px]",
              isSelected
                ? "bg-accent"
                : "bg-foreground/[0.04] hover:bg-elevated/70 dark:bg-white/[0.06]",
            ].join(" ")}
          >
            {/* `button { font-family: inherit }` is unlayered, so the stack must sit on the span. */}
            <span className={EMOJI_GLYPH_FONT_CLASS}>{rendered}</span>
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
  viewport?: RefObject<HTMLElement | null>;
  navigation?: number;
  resetKey?: string;
  pinnedChars?: readonly string[];
  loading?: boolean;
  error?: string | null;
  onSelect: (index: number) => void;
  onActivate: (entry: EmojiEntry) => void;
}

export function EmojiPickerView({
  sections,
  selectedIndex,
  skinTone,
  viewport,
  navigation = 0,
  resetKey = "",
  pinnedChars = NO_PINNED_CHARS,
  loading = false,
  error,
  onSelect,
  onActivate,
}: EmojiPickerViewProps) {
  const { locale, t } = useI18n();
  const rootRef = useRef<HTMLDivElement | null>(null);
  const fallbackRef = useRef<HTMLElement | null>(null);

  useLayoutEffect(() => {
    if (viewport) return;
    fallbackRef.current = rootRef.current?.closest<HTMLElement>(".body") ?? null;
  }, [viewport]);

  const pinnedSet = useMemo(() => new Set(pinnedChars), [pinnedChars]);
  const layout = useMemo(() => buildVirtualLayout(sections), [sections]);
  const activeRow =
    selectedIndex >= 0 && selectedIndex < layout.rowByFlatIndex.length
      ? layout.rowByFlatIndex[selectedIndex]
      : -1;
  const retain = useMemo(() => (activeRow >= 0 ? [activeRow] : []), [activeRow]);
  const { visible, height, start } = useVirtualRows({
    rows: layout.items,
    viewport: viewport ?? fallbackRef,
    retain,
    active: selectedIndex === 0 ? 0 : activeRow,
    navigation,
    resetKey,
    locale,
    overscan: OVERSCAN_ROWS,
    footer: FOOTER_INSET_PX,
    gap: 0,
    start: 6,
    initialHeight: DEFAULT_VIEWPORT_H,
  });

  if (loading) {
    return <LoadingState />;
  }

  if (error) {
    return (
      <EmptyState artwork="emoji" title={error} />
    );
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

  return (
    <div
      ref={rootRef}
      role="listbox"
      aria-label={t("builtin.emoji.title")}
      style={{ height: height + 12 }}
      className="relative w-full shrink-0 [contain:layout_style] [overflow-anchor:none]"
    >
      {visible.map((virtualItem) => {
        const item = layout.items[virtualItem.index];
        const y = virtualItem.start - start + 6;
        if (item.kind === "header") {
          return (
            <div
              key={item.key}
              data-virtual-index={virtualItem.index}
              style={{ transform: `translate3d(0, ${y}px, 0)`, height: item.estimate }}
              className="absolute top-0 right-0 left-0 flex items-end justify-between px-1.5 pb-1 text-[11px] font-medium text-muted-foreground"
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
        // The virtualizer already bounds mounted rows. WebKit can defer
        // content-visibility:auto rows until after async scrolling exposes them.
        return (
          <div
            key={item.key}
            data-virtual-index={virtualItem.index}
            style={{ transform: `translate3d(0, ${y}px, 0)`, height: item.estimate }}
            className="absolute top-0 right-0 left-0"
          >
            <EmojiRow
              sectionId={item.sectionId}
              startIndex={item.startIndex}
              entries={item.entries}
              selectedCol={selectedCol}
              skinTone={skinTone}
              pinnedSet={pinnedSet}
              locale={locale}
              onSelect={onSelect}
              onActivate={onActivate}
            />
          </div>
        );
      })}
    </div>
  );
}
