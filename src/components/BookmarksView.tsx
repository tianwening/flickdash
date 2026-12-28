import { useMemo, useRef, type RefObject } from "react";
import type { BookmarkMatchItem } from "../lib/bookmarks";
import { normalizeHost } from "../lib/favicon";
import { useFavicon } from "../hooks/useFavicon";
import { useVirtualRows, type VirtualRow } from "../hooks/useVirtualRows";
import { useI18n } from "../i18n/i18n";
import { Artwork } from "./icons/Artwork";
import { EmptyState } from "./ui/EmptyState";
import { LoadingState } from "./ui/LoadingState";

const ROW_ESTIMATE = 38;

function BookmarkIcon({ url }: { url: string }) {
  const favicon = useFavicon(normalizeHost(url));
  if (favicon) {
    return (
      <img
        className="h-[24px] w-[24px] shrink-0 rounded-[6px] object-contain"
        src={favicon}
        alt=""
      />
    );
  }
  return <Artwork name="browser" size={24} />;
}

export interface BookmarksViewProps {
  items: BookmarkMatchItem[];
  selectedIndex: number;
  viewport?: RefObject<HTMLElement | null>;
  navigation?: number;
  resetKey?: string;
  loading?: boolean;
  error?: string | null;
  onSelect: (index: number) => void;
  onOpen: (item: BookmarkMatchItem) => void;
}

export function BookmarksView({
  items,
  selectedIndex,
  viewport,
  navigation = 0,
  resetKey = "",
  loading = false,
  error = null,
  onSelect,
  onOpen,
}: BookmarksViewProps) {
  const { t, locale } = useI18n();
  const fallbackRef = useRef<HTMLElement | null>(null);
  const rows = useMemo<VirtualRow[]>(
    () => items.map((item) => ({ key: item.bookmark.id, estimate: ROW_ESTIMATE })),
    [items],
  );
  const retain = useMemo(
    () => (selectedIndex >= 0 && selectedIndex < items.length ? [selectedIndex] : []),
    [items.length, selectedIndex],
  );
  const { visible, height, start } = useVirtualRows({
    rows,
    viewport: viewport ?? fallbackRef,
    retain,
    active: selectedIndex >= 0 && selectedIndex < items.length ? selectedIndex : -1,
    navigation,
    resetKey,
    locale,
    footer: 56,
    gap: 1,
    start: 4,
    initialHeight: 460,
  });
  if (loading) {
    return <LoadingState label={t("bookmarks.loading")} />;
  }
  if (error) {
    return (
      <EmptyState artwork="bookmarks" title={error} />
    );
  }
  if (items.length === 0) {
    return (
      <EmptyState artwork="bookmarks" title={t("bookmarks.empty")} />
    );
  }
  return (
    <div
      className="relative m-0 shrink-0 [contain:layout_style] [overflow-anchor:none]"
      role="listbox"
      aria-label={t("bookmarks.ariaLabel")}
      style={{ height }}
    >
      {visible.map((virtualItem) => {
        const index = virtualItem.index;
        const item = items[index];
        const active = index === selectedIndex;
        return (
          <ul
            key={item.bookmark.id}
            data-virtual-index={index}
            role="presentation"
            className="absolute top-0 left-0 m-0 w-full list-none p-0"
            style={{ transform: `translate3d(0, ${virtualItem.start - start}px, 0)` }}
          >
            <li
              role="option"
              aria-selected={active}
              aria-posinset={index + 1}
              aria-setsize={items.length}
              className={active ? "row selected" : "row"}
              data-index={index}
              onMouseEnter={() => onSelect(index)}
              onClick={() => onOpen(item)}
            >
              <BookmarkIcon url={item.bookmark.url} />
              <div className="row-main">
                <span className="row-title">{item.bookmark.title}</span>
                <span className="row-subtitle">{item.domain}</span>
              </div>
              <span className="row-kind kind-link">{item.bookmark.browser}</span>
            </li>
          </ul>
        );
      })}
    </div>
  );
}
