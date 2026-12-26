import { RAW_EMOJI_CATALOG } from "./emojiCatalog.ts";
import { hydrateEmojiCatalog, type EmojiEntry } from "./emojiLogic.ts";

export type { EmojiEntry };

/** Full hydrated Unicode CLDR emoji & curated symbol catalog (lazy-loaded chunk). */
export const EMOJI_CATALOG: EmojiEntry[] = hydrateEmojiCatalog(RAW_EMOJI_CATALOG);

export function filterEmojis(query: string): EmojiEntry[] {
  const tokens = query
    .trim()
    .toLowerCase()
    .split(/\s+/)
    .filter(Boolean);
  if (tokens.length === 0) return EMOJI_CATALOG;
  return EMOJI_CATALOG.filter((entry) =>
    tokens.every((token) => entry.searchHaystack.includes(token)),
  );
}
