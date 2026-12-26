import { t, translateText } from "../i18n/i18n";
import type { MessageKey } from "../locales";

export interface LayoutRect {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface DisplayScreen {
  id: number;
  name: string;
  frame: LayoutRect;
  workArea: LayoutRect;
  scaleFactor: number;
  isPrimary: boolean;
}

export type LayoutCommandId =
  | "window.left-half"
  | "window.right-half"
  | "window.top-half"
  | "window.bottom-half"
  | "window.top-left-quarter"
  | "window.top-right-quarter"
  | "window.bottom-left-quarter"
  | "window.bottom-right-quarter"
  | "window.maximize"
  | "window.almost-maximize"
  | "window.maximize-height"
  | "window.larger"
  | "window.smaller"
  | "window.restore"
  | "window.center"
  | "window.left-third"
  | "window.center-third"
  | "window.right-third"
  | "window.first-two-thirds"
  | "window.last-two-thirds"
  | "window.next-screen"
  | "window.previous-screen";

export interface LayoutPreset {
  id: LayoutCommandId;
  title: string;
  group: "half" | "quarter" | "third" | "general" | "screen";
  description: string;
}

/**
 * The window layout presets.
 *
 * The titles come from the dictionary, so the list is built when it is
 * asked for and not once at import time; a language change is then visible
 * right away.
 */
export function layoutPresets(): LayoutPreset[] {
  return [
    { id: "window.left-half", title: t("window.action.leftHalf"), group: "half", description: t("window.action.leftHalfDesc") },
    { id: "window.right-half", title: t("window.action.rightHalf"), group: "half", description: t("window.action.rightHalfDesc") },
    { id: "window.top-half", title: t("window.action.topHalf"), group: "half", description: t("window.action.topHalfDesc") },
    { id: "window.bottom-half", title: t("window.action.bottomHalf"), group: "half", description: t("window.action.bottomHalfDesc") },
    { id: "window.top-left-quarter", title: t("window.action.topLeftQuarter"), group: "quarter", description: t("window.action.topLeftQuarterDesc") },
    { id: "window.top-right-quarter", title: t("window.action.topRightQuarter"), group: "quarter", description: t("window.action.topRightQuarterDesc") },
    { id: "window.bottom-left-quarter", title: t("window.action.bottomLeftQuarter"), group: "quarter", description: t("window.action.bottomLeftQuarterDesc") },
    { id: "window.bottom-right-quarter", title: t("window.action.bottomRightQuarter"), group: "quarter", description: t("window.action.bottomRightQuarterDesc") },
    { id: "window.maximize", title: t("window.action.maximize"), group: "general", description: t("window.action.maximizeDesc") },
    { id: "window.almost-maximize", title: t("window.action.almostMaximize"), group: "general", description: t("window.action.almostMaximizeDesc") },
    { id: "window.maximize-height", title: t("window.action.maximizeHeight"), group: "general", description: t("window.action.maximizeHeightDesc") },
    { id: "window.larger", title: t("window.action.larger"), group: "general", description: t("window.action.largerDesc") },
    { id: "window.smaller", title: t("window.action.smaller"), group: "general", description: t("window.action.smallerDesc") },
    { id: "window.restore", title: t("window.action.restore"), group: "general", description: t("window.action.restoreDesc") },
    { id: "window.center", title: t("window.action.center"), group: "general", description: t("window.action.centerDesc") },
    { id: "window.left-third", title: t("window.action.leftThird"), group: "third", description: t("window.action.leftThirdDesc") },
    { id: "window.center-third", title: t("window.action.centerThird"), group: "third", description: t("window.action.centerThirdDesc") },
    { id: "window.right-third", title: t("window.action.rightThird"), group: "third", description: t("window.action.rightThirdDesc") },
    { id: "window.first-two-thirds", title: t("window.action.firstTwoThirds"), group: "third", description: t("window.action.firstTwoThirdsDesc") },
    { id: "window.last-two-thirds", title: t("window.action.lastTwoThirds"), group: "third", description: t("window.action.lastTwoThirdsDesc") },
    { id: "window.next-screen", title: t("window.action.nextScreen"), group: "screen", description: t("window.action.nextScreenDesc") },
    { id: "window.previous-screen", title: t("window.action.prevScreen"), group: "screen", description: t("window.action.prevScreenDesc") },
  ];
}

/**
 * The window layout commands the backend knows, mapped to the message key
 * that carries their name. The backend only hands out the stable command
 * id; the display text belongs to the dictionary.
 */
export const WINDOW_LAYOUT_KEYS: Readonly<Record<string, MessageKey>> = {
  "window.left-half": "window.action.leftHalf",
  "window.right-half": "window.action.rightHalf",
  "window.top-half": "window.action.topHalf",
  "window.bottom-half": "window.action.bottomHalf",
  "window.top-left-quarter": "window.action.topLeftQuarter",
  "window.top-right-quarter": "window.action.topRightQuarter",
  "window.bottom-left-quarter": "window.action.bottomLeftQuarter",
  "window.bottom-right-quarter": "window.action.bottomRightQuarter",
  "window.maximize": "window.action.maximize",
  "window.almost-maximize": "window.action.almostMaximize",
  "window.maximize-height": "window.action.maximizeHeight",
  "window.larger": "window.action.larger",
  "window.smaller": "window.action.smaller",
  "window.restore": "window.action.restore",
  "window.center": "window.action.center",
  "window.left-third": "window.action.leftThird",
  "window.center-third": "window.action.centerThird",
  "window.right-third": "window.action.rightThird",
  "window.first-two-thirds": "window.action.firstTwoThirds",
  "window.last-two-thirds": "window.action.lastTwoThirds",
  "window.next-screen": "window.action.nextScreen",
  "window.previous-screen": "window.action.prevScreen",
  "window.move-to-screen": "window.action.moveToScreen",
};

/** The localized name of a window layout command. */
export function windowLayoutTitle(id: string): string {
  const key = WINDOW_LAYOUT_KEYS[id];
  return key ? translateText(key) : id;
}

export type LayoutGroupFilter = "all" | LayoutPreset["group"];

/** Filters layout presets by localized title, description, command id, or group. */
export function filterLayoutPresets(
  presets: LayoutPreset[],
  query: string,
  group: LayoutGroupFilter = "all",
): LayoutPreset[] {
  const scoped = group === "all" ? presets : presets.filter((preset) => preset.group === group);
  const needle = query.trim().toLowerCase();
  if (!needle) return scoped;
  return scoped.filter(
    (preset) =>
      preset.title.toLowerCase().includes(needle) ||
      preset.description.toLowerCase().includes(needle) ||
      preset.id.toLowerCase().includes(needle) ||
      preset.group.toLowerCase().includes(needle),
  );
}
