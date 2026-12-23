import type { BookmarkMatchItem } from "../bookmarks";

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
  if (loading) {
    return <div className="empty-state">Loading bookmarks…</div>;
  }
  if (error) {
    return <div className="empty-state">{error}</div>;
  }
  if (items.length === 0) {
    return <div className="empty-state">No matching bookmarks</div>;
  }
  return (
    <ul className="result-list" role="listbox" aria-label="Browser bookmarks">
      {items.map((item, index) => {
        const active = index === selectedIndex;
        return (
          <li
            key={item.bookmark.id}
            role="option"
            aria-selected={active}
            className={active ? "result-row selected" : "result-row"}
            onMouseEnter={() => onSelect(index)}
            onClick={() => onOpen(item)}
          >
            <div className="result-main">
              <span className="result-title">{item.bookmark.title}</span>
              <span className="result-subtitle">{item.domain}</span>
            </div>
            <span className="result-meta">{item.bookmark.browser}</span>
          </li>
        );
      })}
    </ul>
  );
}
