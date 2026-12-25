import { translateText } from "../i18n/i18n";
import type { MessageKey } from "../locales";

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
