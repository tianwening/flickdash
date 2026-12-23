export interface BookmarkEntry {
  id: string;
  browser: string;
  profile: string;
  title: string;
  url: string;
  folder_path: string;
  date_added: number | null;
}

export interface BookmarkMatchItem {
  bookmark: BookmarkEntry;
  score: number;
  domain: string;
}

export function isSafeBookmarkUrl(url: string): boolean {
  const trimmed = url.trim();
  return trimmed.startsWith("https://") || trimmed.startsWith("http://");
}

export function filterBookmarksLocal(
  items: BookmarkMatchItem[],
  query: string,
): BookmarkMatchItem[] {
  const trimmed = query.trim().toLowerCase();
  if (!trimmed) return items;
  return items.filter(
    (item) =>
      item.bookmark.title.toLowerCase().includes(trimmed) ||
      item.domain.toLowerCase().includes(trimmed),
  );
}
