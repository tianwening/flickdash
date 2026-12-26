import type { MessageKey } from "../locales";
import type { RawEmojiTuple } from "./emojiCatalog";

export type EmojiSkinTone =
  | "default"
  | "light"
  | "medium-light"
  | "medium"
  | "medium-dark"
  | "dark";

export type EmojiPrimaryAction = "paste" | "copy";

export type EmojiCategoryId =
  | "smileys"
  | "people"
  | "animals"
  | "food"
  | "travel"
  | "activities"
  | "objects"
  | "symbols"
  | "flags"
  | "arrows"
  | "technical"
  | "math"
  | "punctuation"
  | "geometric"
  | "greek";

export type EmojiSectionId = "pinned" | "frequent" | EmojiCategoryId;

export type EmojiFilterId = "all" | "frequent" | "pinned" | EmojiCategoryId;

export interface EmojiEntry {
  /** Base fully-qualified Unicode character (without skin-tone modifier). */
  char: string;
  /** English Unicode CLDR name. */
  name: string;
  /** Chinese Unicode CLDR name (empty if unavailable). */
  zhName: string;
  category: EmojiCategoryId;
  /** Search keywords (bilingual zh + en). */
  keywords: string[];
  /** Precomputed lowercase search haystack for fast filtering. */
  searchHaystack: string;
  /** Whether Fitzpatrick skin-tone modifiers apply cleanly to this emoji. */
  supportsSkinTone: boolean;
  /** True for non-emoji typographic / technical / math symbols. */
  isSymbol: boolean;
}

export interface EmojiSection {
  id: EmojiSectionId;
  entries: EmojiEntry[];
}

export const EMOJI_GRID_COLUMNS = 8;
export const MAX_PINNED_EMOJIS = 64;
export const MAX_RECENT_EMOJIS = 48;
export const FREQUENT_SECTION_LIMIT = 16;

export const EMOJI_SKIN_TONE_OPTIONS: readonly {
  id: EmojiSkinTone;
  labelKey: MessageKey;
  preview: string;
  codePoint: number | null;
}[] = [
  { id: "default", labelKey: "emoji.skinTone.default", preview: "👋", codePoint: null },
  { id: "light", labelKey: "emoji.skinTone.light", preview: "👋🏻", codePoint: 0x1f3fb },
  { id: "medium-light", labelKey: "emoji.skinTone.mediumLight", preview: "👋🏼", codePoint: 0x1f3fc },
  { id: "medium", labelKey: "emoji.skinTone.medium", preview: "👋🏽", codePoint: 0x1f3fd },
  { id: "medium-dark", labelKey: "emoji.skinTone.mediumDark", preview: "👋🏾", codePoint: 0x1f3fe },
  { id: "dark", labelKey: "emoji.skinTone.dark", preview: "👋🏿", codePoint: 0x1f3ff },
];

const SKIN_TONE_CODEPOINT: Readonly<Record<EmojiSkinTone, number | null>> = {
  default: null,
  light: 0x1f3fb,
  "medium-light": 0x1f3fc,
  medium: 0x1f3fd,
  "medium-dark": 0x1f3fe,
  dark: 0x1f3ff,
};

export const EMOJI_CATEGORY_ORDER: readonly EmojiCategoryId[] = [
  "smileys",
  "people",
  "animals",
  "food",
  "travel",
  "activities",
  "objects",
  "symbols",
  "flags",
  "arrows",
  "technical",
  "math",
  "punctuation",
  "geometric",
  "greek",
];

export const EMOJI_SECTION_LABEL_KEYS: Readonly<Record<EmojiSectionId, MessageKey>> = {
  pinned: "emoji.category.pinned",
  frequent: "emoji.category.frequent",
  smileys: "emoji.category.smileys",
  people: "emoji.category.people",
  animals: "emoji.category.animals",
  food: "emoji.category.food",
  travel: "emoji.category.travel",
  activities: "emoji.category.activities",
  objects: "emoji.category.objects",
  symbols: "emoji.category.symbols",
  flags: "emoji.category.flags",
  arrows: "emoji.category.arrows",
  technical: "emoji.category.technical",
  math: "emoji.category.math",
  punctuation: "emoji.category.punctuation",
  geometric: "emoji.category.geometric",
  greek: "emoji.category.greek",
};

export const EMOJI_FILTER_OPTIONS: readonly {
  value: EmojiFilterId;
  labelKey: MessageKey;
}[] = [
  { value: "all", labelKey: "emoji.category.all" },
  { value: "frequent", labelKey: "emoji.category.frequent" },
  { value: "pinned", labelKey: "emoji.category.pinned" },
  ...EMOJI_CATEGORY_ORDER.map((id) => ({
    value: id as EmojiFilterId,
    labelKey: EMOJI_SECTION_LABEL_KEYS[id],
  })),
];

const UNSUPPORTED_UNICODE_DRAFT_EMOJIS = new Set([
  "\u{1FAEB}", // Cracking Face (Unicode 18.0 draft)
  "\u{1FAF9}", // Leftwards Thumb Sign (Unicode 18.0 draft)
  "\u{1FAFA}", // Rightwards Thumb Sign (Unicode 18.0 draft)
  "\u{1FAEA}", // Distorted Face (Unicode 17.0)
  "\u{1FAEF}", // Fight Cloud (Unicode 17.0)
  "\u{1FAC8}", // Hairy Creature (Unicode 17.0)
  "\u{1F9D1}\u200D\u{1FA70}", // Ballet Dancer (Unicode 17.0)
]);

/** Hydrates compact tuple data from `emojiCatalog.ts` into indexed `EmojiEntry` objects. */
export function hydrateEmojiCatalog(raw: readonly RawEmojiTuple[]): EmojiEntry[] {
  return raw
    .filter((tuple) => !UNSUPPORTED_UNICODE_DRAFT_EMOJIS.has(tuple[0]))
    .map((tuple) => {
    const [char, name, zhName, category, keywordsStr, flags = 0] = tuple;
    const keywords = keywordsStr ? keywordsStr.split(" ").filter(Boolean) : [];
    const codeHex = formatCodePoints(char).toLowerCase();
    const searchHaystack = `${char} ${name} ${zhName} ${keywordsStr} ${codeHex}`.toLowerCase();
    return {
      char,
      name,
      zhName,
      category: category as EmojiCategoryId,
      keywords,
      searchHaystack,
      supportsSkinTone: (flags & 1) !== 0,
      isSymbol: (flags & 2) !== 0,
    };
  });
}

/** Applies a Fitzpatrick skin-tone modifier when supported by the base emoji. */
export function applySkinTone(
  char: string,
  tone: EmojiSkinTone,
  supportsSkinTone = true,
): string {
  if (!supportsSkinTone || tone === "default") return char;
  const toneCp = SKIN_TONE_CODEPOINT[tone];
  if (toneCp === null) return char;
  const cps = Array.from(char, (ch) => ch.codePointAt(0) ?? 0).filter((cp) => cp > 0);
  if (cps.length === 0) return char;
  const rest = cps[1] === 0xfe0f ? cps.slice(2) : cps.slice(1);
  return String.fromCodePoint(cps[0], toneCp, ...rest);
}

/** Returns the canonical Unicode code point notation, e.g. `U+1F680` or `U+2318`. */
export function formatCodePoints(char: string): string {
  return Array.from(char)
    .map((ch) => {
      const cp = ch.codePointAt(0);
      return cp === undefined ? "" : `U+${cp.toString(16).toUpperCase().padStart(4, "0")}`;
    })
    .filter(Boolean)
    .join(" ");
}

/** Returns the HTML hexadecimal entity sequence, e.g. `&#x1F680;`. */
export function formatHtmlEntity(char: string): string {
  return Array.from(char)
    .map((ch) => {
      const cp = ch.codePointAt(0);
      return cp === undefined ? "" : `&#x${cp.toString(16).toUpperCase()};`;
    })
    .filter(Boolean)
    .join("");
}

/** Returns the localized display name for an emoji or symbol. */
export function displayEmojiName(entry: EmojiEntry, locale: string): string {
  if (locale.toLowerCase().startsWith("zh") && entry.zhName) {
    return entry.zhName;
  }
  return entry.name;
}

/** Returns secondary metadata for the footer capsule (English name / code point / keywords). */
export function displayEmojiSecondary(entry: EmojiEntry, locale: string): string {
  const isZh = locale.toLowerCase().startsWith("zh");
  if (entry.isSymbol) {
    const code = formatCodePoints(entry.char);
    return isZh && entry.zhName ? `${entry.name} · ${code}` : code;
  }
  const extras: string[] = [];
  if (isZh && entry.zhName && entry.name && entry.name !== entry.zhName) {
    extras.push(entry.name);
  }
  for (const kw of entry.keywords) {
    if (extras.length >= 4) break;
    if (kw === entry.zhName || kw.toLowerCase() === entry.name.toLowerCase()) continue;
    if (!extras.includes(kw)) extras.push(kw);
  }
  return extras.join(" · ");
}

/** Prepends `char` to the recent list, deduplicating and bounding to `limit`. */
export function recordRecentEmoji(
  recent: readonly string[],
  char: string,
  limit = MAX_RECENT_EMOJIS,
): string[] {
  const next = [char, ...recent.filter((item) => item !== char)];
  return next.slice(0, limit);
}

/** Toggles `char` in the pinned list, keeping most recently pinned first. */
export function togglePinnedEmoji(
  pinned: readonly string[],
  char: string,
  limit = MAX_PINNED_EMOJIS,
): string[] {
  if (pinned.includes(char)) {
    return pinned.filter((item) => item !== char);
  }
  return [char, ...pinned].slice(0, limit);
}

function matchesTokens(entry: EmojiEntry, tokens: readonly string[]): boolean {
  for (const token of tokens) {
    if (!entry.searchHaystack.includes(token)) return false;
  }
  return true;
}

/**
 * Builds ordered, grouped Emoji & Symbols sections for the current query,
 * category filter, pinned items, and recently used history.
 */
export function buildEmojiSections(
  catalog: readonly EmojiEntry[],
  query: string,
  filter: EmojiFilterId,
  pinned: readonly string[],
  recent: readonly string[],
): EmojiSection[] {
  if (catalog.length === 0) return [];

  const byChar = new Map<string, EmojiEntry>();
  for (const entry of catalog) {
    byChar.set(entry.char, entry);
  }

  const tokens = query
    .trim()
    .toLowerCase()
    .split(/\s+/)
    .filter(Boolean);
  const hasQuery = tokens.length > 0;

  const resolveChars = (chars: readonly string[]): EmojiEntry[] => {
    const list: EmojiEntry[] = [];
    for (const ch of chars) {
      const entry = byChar.get(ch);
      if (entry && (!hasQuery || matchesTokens(entry, tokens))) {
        list.push(entry);
      }
    }
    return list;
  };

  if (filter === "pinned") {
    const entries = resolveChars(pinned);
    return entries.length > 0 ? [{ id: "pinned", entries }] : [];
  }

  if (filter === "frequent") {
    const entries = resolveChars(recent);
    return entries.length > 0 ? [{ id: "frequent", entries }] : [];
  }

  if (filter !== "all") {
    const entries = catalog.filter(
      (entry) => entry.category === filter && (!hasQuery || matchesTokens(entry, tokens)),
    );
    return entries.length > 0 ? [{ id: filter, entries }] : [];
  }

  // `filter === "all"`
  const sections: EmojiSection[] = [];
  if (!hasQuery) {
    const pinnedEntries = resolveChars(pinned);
    if (pinnedEntries.length > 0) {
      sections.push({ id: "pinned", entries: pinnedEntries });
    }
    const pinnedSet = new Set(pinned);
    const frequentEntries = resolveChars(
      recent.filter((ch) => !pinnedSet.has(ch)).slice(0, FREQUENT_SECTION_LIMIT),
    );
    if (frequentEntries.length > 0) {
      sections.push({ id: "frequent", entries: frequentEntries });
    }
  }

  const grouped = new Map<EmojiCategoryId, EmojiEntry[]>();
  for (const entry of catalog) {
    if (hasQuery && !matchesTokens(entry, tokens)) continue;
    let bucket = grouped.get(entry.category);
    if (!bucket) {
      bucket = [];
      grouped.set(entry.category, bucket);
    }
    bucket.push(entry);
  }

  for (const categoryId of EMOJI_CATEGORY_ORDER) {
    const entries = grouped.get(categoryId);
    if (entries && entries.length > 0) {
      sections.push({ id: categoryId, entries });
    }
  }

  return sections;
}

/** Flattens grouped sections into a single indexable entry array. */
export function flattenEmojiSections(sections: readonly EmojiSection[]): EmojiEntry[] {
  const flat: EmojiEntry[] = [];
  for (const section of sections) {
    for (const entry of section.entries) {
      flat.push(entry);
    }
  }
  return flat;
}

/**
 * Moves selection within a multi-section 2D grid.
 *
 * - `left` / `right` step horizontally across the flattened list (wrapping at ends).
 * - `up` / `down` preserve the visual column across rows and across section
 *   boundaries, clamping to the last item of shorter rows.
 */
export function moveEmojiGridSelection(
  sections: readonly EmojiSection[],
  currentIndex: number,
  direction: "left" | "right" | "up" | "down",
  columns = EMOJI_GRID_COLUMNS,
): number {
  const rows: { start: number; length: number }[] = [];
  let total = 0;
  for (const section of sections) {
    const count = section.entries.length;
    for (let offset = 0; offset < count; offset += columns) {
      rows.push({
        start: total + offset,
        length: Math.min(columns, count - offset),
      });
    }
    total += count;
  }

  if (total === 0) return 0;
  const safeIndex = Math.max(0, Math.min(total - 1, Math.trunc(currentIndex)));

  if (direction === "left") {
    return safeIndex === 0 ? total - 1 : safeIndex - 1;
  }
  if (direction === "right") {
    return safeIndex === total - 1 ? 0 : safeIndex + 1;
  }

  let rowIdx = 0;
  for (let i = 0; i < rows.length; i++) {
    const row = rows[i];
    if (safeIndex >= row.start && safeIndex < row.start + row.length) {
      rowIdx = i;
      break;
    }
  }
  const col = safeIndex - rows[rowIdx].start;

  if (direction === "down") {
    const nextRow = rows[rowIdx + 1];
    if (!nextRow) return safeIndex;
    return nextRow.start + Math.min(col, nextRow.length - 1);
  }

  const prevRow = rows[rowIdx - 1];
  if (!prevRow) return safeIndex;
  return prevRow.start + Math.min(col, prevRow.length - 1);
}
