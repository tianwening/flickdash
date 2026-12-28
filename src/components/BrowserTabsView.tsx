import { useMemo, useRef, type RefObject } from "react";
import { useVirtualRows, type VirtualRow } from "../hooks/useVirtualRows";
import { useI18n } from "../i18n/i18n";
import type { BrowserTabMatch } from "../ipc";
import { Artwork } from "./icons/Artwork";
import { EmptyState } from "./ui/EmptyState";
import { LoadingState } from "./ui/LoadingState";

const ROW_ESTIMATE = 38;

export interface BrowserTabsViewProps {
  items: BrowserTabMatch[];
  selectedIndex: number;
  viewport?: RefObject<HTMLElement | null>;
  navigation?: number;
  resetKey?: string;
  loading?: boolean;
  error?: string | null;
  onSelect: (index: number) => void;
  onActivate: (item: BrowserTabMatch) => void;
  onOpenSettings?: () => void;
}

export function BrowserTabsView({
  items,
  selectedIndex,
  viewport,
  navigation = 0,
  resetKey = "",
  loading = false,
  error = null,
  onSelect,
  onActivate,
  onOpenSettings,
}: BrowserTabsViewProps) {
  const { t, locale } = useI18n();
  const fallbackRef = useRef<HTMLElement | null>(null);
  const rows = useMemo<VirtualRow[]>(
    () => items.map((item) => ({ key: `${item.hostId}:${item.id}`, estimate: ROW_ESTIMATE })),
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
    return <LoadingState label={t("browser.loading")} />;
  }
  if (error) {
    return (
      <div className="flex flex-1 flex-col items-center">
        <EmptyState
          artwork="browser"
          title={error}
          hint={t("browser.disconnectedHint")}
        />
        {onOpenSettings ? (
          <button
            type="button"
            className="-mt-4 rounded-md bg-foreground/[0.08] px-3 py-1.5 text-[12px] font-medium text-foreground transition-colors hover:bg-foreground/[0.12] dark:bg-white/[0.12] dark:hover:bg-white/[0.18]"
            onClick={onOpenSettings}
          >
            {t("browser.openSettings")}
          </button>
        ) : null}
      </div>
    );
  }
  if (items.length === 0) {
    return (
      <EmptyState
        artwork="browser"
        title={t("browser.empty")}
        hint={t("browser.emptyHint")}
      />
    );
  }
  return (
    <div
      className="relative m-0 shrink-0 [contain:layout_style] [overflow-anchor:none]"
      role="listbox"
      aria-label={t("browser.ariaLabel")}
      style={{ height }}
    >
      {visible.map((virtualItem) => {
        const index = virtualItem.index;
        const item = items[index];
        const active = index === selectedIndex;
        return (
          <ul
            key={`${item.hostId}:${item.id}`}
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
              onClick={() => onActivate(item)}
            >
              <Artwork name="browser" size={24} />
              <div className="row-main">
                <span className="row-title">{item.title || item.url}</span>
                <span className="row-subtitle">{item.domain || item.url}</span>
              </div>
              {item.active ? (
                <span className="rounded bg-foreground/[0.08] px-1.5 py-0.5 text-[10px] font-medium text-muted-foreground dark:bg-white/[0.12]">
                  {t("browser.activeBadge")}
                </span>
              ) : null}
              <span className="row-kind kind-link">{item.browser}</span>
            </li>
          </ul>
        );
      })}
    </div>
  );
}
