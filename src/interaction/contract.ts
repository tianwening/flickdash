import type { ActionItem } from "../components/ActionPanel";
import type { FilterOption } from "../components/FilterDropdown";
import { SUBVIEWS, type Subview } from "../launcher/subviews.ts";

export const VIEW_IDS = ["root", ...SUBVIEWS, "plugin", "settings"] as const;
export type ViewId = Subview | "root" | "plugin" | "settings";

/** Views that declare a meaningful Mod+P filter dropdown. */
export const FILTERABLE_VIEWS: ReadonlySet<ViewId> = new Set<ViewId>([
  "clipboard",
  "files",
  "notes",
  "window-layout",
  "search-windows",
  "bookmarks",
  "emoji",
  "apple-shortcuts",
  "packages",
  "processes",
  "store",
  "settings",
]);

export type OverlayState = "none" | "actions" | "filter" | "menu";

export type ActionSection =
  | "primary"
  | "item"
  | "copy"
  | "manage"
  | "page"
  | "app"
  | "destructive"
  | "danger";

export const ACTION_SECTION_ORDER: Record<ActionSection, number> = {
  primary: 0,
  item: 1,
  copy: 2,
  manage: 3,
  page: 4,
  app: 5,
  destructive: 6,
  danger: 6,
};

export interface ViewContract<Ctx, Scope extends string = string> {
  id: ViewId;
  title: (ctx: Ctx) => string;
  primary: (ctx: Ctx) => ActionItem | null;
  actions: (ctx: Ctx) => ActionItem[];
  filters?: (ctx: Ctx) => FilterOption<Scope>[];
}

export interface FooterHints {
  showSelect: boolean;
  showBack: boolean;
  primaryLabel: string | null;
  hasActions: boolean;
  hasFilters: boolean;
}

export function platformModifier(platform: string): string {
  return platform === "windows" ? "Ctrl+" : "⌘";
}

export function platformModifierKeys(platform: string): string[] {
  return platform === "windows" ? ["Ctrl"] : ["⌘"];
}

export interface ShortcutLikeEvent {
  key: string;
  metaKey?: boolean;
  ctrlKey?: boolean;
  shiftKey?: boolean;
  altKey?: boolean;
  keyCode?: number;
  isComposing?: boolean;
  nativeEvent?: { isComposing?: boolean };
  repeat?: boolean;
}

export function isShortcutComposing(event: ShortcutLikeEvent): boolean {
  return Boolean(event.isComposing || event.nativeEvent?.isComposing || event.keyCode === 229);
}

function matchesExactMod(
  event: ShortcutLikeEvent,
  options?: { shift?: boolean; alt?: boolean },
): boolean {
  const wantShift = Boolean(options?.shift);
  const wantAlt = Boolean(options?.alt);
  const hasMod = Boolean(event.metaKey || event.ctrlKey);
  if (!hasMod || (event.metaKey && event.ctrlKey)) return false;
  return Boolean(event.shiftKey) === wantShift && Boolean(event.altKey) === wantAlt;
}

export function isActionShortcut(event: ShortcutLikeEvent): boolean {
  if (isShortcutComposing(event) || event.repeat) return false;
  return matchesExactMod(event) && event.key.toLowerCase() === "k";
}

export function isFilterShortcut(event: ShortcutLikeEvent): boolean {
  if (isShortcutComposing(event) || event.repeat) return false;
  return matchesExactMod(event) && event.key.toLowerCase() === "p";
}

export function isPinShortcut(event: ShortcutLikeEvent): boolean {
  if (isShortcutComposing(event) || event.repeat) return false;
  return matchesExactMod(event, { shift: true }) && event.key.toLowerCase() === "p";
}

export function isRemoveShortcut(event: ShortcutLikeEvent): boolean {
  if (isShortcutComposing(event) || event.repeat) return false;
  return matchesExactMod(event) && event.key === "Backspace";
}

export function isPreviewShortcut(event: ShortcutLikeEvent): boolean {
  if (isShortcutComposing(event) || event.repeat) return false;
  return matchesExactMod(event) && event.key.toLowerCase() === "y";
}

export function isModEnterShortcut(event: ShortcutLikeEvent): boolean {
  if (isShortcutComposing(event) || event.repeat) return false;
  return matchesExactMod(event) && event.key === "Enter";
}

export function isCopyPathShortcut(event: ShortcutLikeEvent): boolean {
  if (isShortcutComposing(event) || event.repeat) return false;
  return matchesExactMod(event, { shift: true }) && event.key.toLowerCase() === "c";
}

export function isSettingsShortcut(event: ShortcutLikeEvent): boolean {
  if (isShortcutComposing(event) || event.repeat) return false;
  return matchesExactMod(event) && event.key === ",";
}

export function isFindShortcut(event: ShortcutLikeEvent): boolean {
  if (isShortcutComposing(event) || event.repeat) return false;
  return matchesExactMod(event) && event.key.toLowerCase() === "f";
}

/**
 * Single state transition helper for mutually exclusive overlays (`none`,
 * `actions`, `filter`, `menu`). Opening one layer atomically closes the other.
 */
export function nextOverlayState(
  current: OverlayState,
  intent:
    | { type: "toggle-actions"; available?: boolean }
    | { type: "toggle-filter"; available?: boolean }
    | { type: "toggle-menu"; available?: boolean }
    | { type: "close" },
): OverlayState {
  if (intent.type === "close") return "none";
  if (intent.available === false) return current;
  if (intent.type === "toggle-actions") {
    return current === "actions" ? "none" : "actions";
  }
  if (intent.type === "toggle-filter") {
    return current === "filter" ? "none" : "filter";
  }
  return current === "menu" ? "none" : "menu";
}

export function sortActionsBySection(actions: ActionItem[]): ActionItem[] {
  return [...actions].sort((left, right) => {
    const leftRank = ACTION_SECTION_ORDER[(left.section as ActionSection) ?? "item"] ?? 1;
    const rightRank = ACTION_SECTION_ORDER[(right.section as ActionSection) ?? "item"] ?? 1;
    return leftRank - rightRank;
  });
}

export function deriveFooterHints(options: {
  mode: ViewId;
  primaryLabel?: string | null;
  hasActions?: boolean;
  hasFilters?: boolean;
}): FooterHints {
  const isRoot = options.mode === "root";
  return {
    showSelect: !isRoot,
    showBack: !isRoot,
    primaryLabel: options.primaryLabel ?? null,
    hasActions: options.hasActions ?? false,
    hasFilters: options.hasFilters ?? false,
  };
}
