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

export function bookmarkBrowsers(items: BookmarkMatchItem[]): string[] {
  const seen = new Set<string>();
  for (const item of items) {
    const name = item.bookmark.browser?.trim();
    if (name) seen.add(name);
  }
  return Array.from(seen).sort((left, right) => left.localeCompare(right));
}

export function filterBookmarksByBrowser(
  items: BookmarkMatchItem[],
  browser: string,
): BookmarkMatchItem[] {
  if (!browser || browser === "all") return items;
  return items.filter((item) => item.bookmark.browser === browser);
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
