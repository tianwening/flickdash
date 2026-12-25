import { Globe } from "lucide-react";
import type { BookmarkMatchItem } from "../lib/bookmarks";
import { useI18n } from "../i18n/i18n";
import { EmptyState } from "./ui/EmptyState";
import { LoadingState } from "./ui/LoadingState";

export interface BookmarksViewProps {
  items: BookmarkMatchItem[];
  selectedIndex: number;
  loading?: boolean;
  error?: string | null;
  onSelect: (index: number) => void;
  onOpen: (item: BookmarkMatchItem) => void;
}

export function BookmarksView({
  items,
  selectedIndex,
  loading = false,
  error = null,
  onSelect,
  onOpen,
}: BookmarksViewProps) {
  const { t } = useI18n();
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
    <ul className="results" role="listbox" aria-label={t("bookmarks.ariaLabel")}>
      {items.map((item, index) => {
        const active = index === selectedIndex;
        return (
          <li
            key={item.bookmark.id}
            role="option"
            aria-selected={active}
            className={active ? "row selected" : "row"}
            data-index={index}
            onMouseEnter={() => onSelect(index)}
            onClick={() => onOpen(item)}
          >
            <span className="row-icon kind-link" aria-hidden="true">
              <Globe size={13} strokeWidth={1.9} />
            </span>
            <div className="row-main">
              <span className="row-title">{item.bookmark.title}</span>
              <span className="row-subtitle">{item.domain}</span>
            </div>
            <span className="row-kind kind-link">{item.bookmark.browser}</span>
          </li>
        );
      })}
    </ul>
  );
}
