import type { ActionItem } from "../components/ActionPanel";
import type { FilterOption } from "../components/FilterDropdown";

export type ViewId =
  | "root"
  | "clipboard"
  | "files"
  | "snippets"
  | "window-layout"
  | "bookmarks"
  | "store"
  | "plugin"
  | "settings";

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

export interface ViewContract<Ctx> {
  id: ViewId;
  title: (ctx: Ctx) => string;
  primary: (ctx: Ctx) => ActionItem | null;
  actions: (ctx: Ctx) => ActionItem[];
  filters?: (ctx: Ctx) => FilterOption[];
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

export function isActionShortcut(event: {
  key: string;
  metaKey?: boolean;
  ctrlKey?: boolean;
  isComposing?: boolean;
}): boolean {
  if (event.isComposing) return false;
  return Boolean((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === "k");
}

export function isFilterShortcut(event: {
  key: string;
  metaKey?: boolean;
  ctrlKey?: boolean;
  isComposing?: boolean;
}): boolean {
  if (event.isComposing) return false;
  return Boolean((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === "p");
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
