import type { MessageKey } from "../locales";

export type StoreCategoryValue =
  | ""
  | "Utilities"
  | "Productivity"
  | "Developer Tools"
  | "Communication";

export interface StoreCategoryOption {
  value: StoreCategoryValue;
  labelKey: MessageKey;
}

export const STORE_CATEGORY_OPTIONS: readonly StoreCategoryOption[] = [
  { value: "", labelKey: "store.allCategories" },
  { value: "Utilities", labelKey: "store.category.utilities" },
  { value: "Productivity", labelKey: "store.category.productivity" },
  { value: "Developer Tools", labelKey: "store.category.developerTools" },
  { value: "Communication", labelKey: "store.category.communication" },
];
