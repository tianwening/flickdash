//! Keyboard navigation between the settings navigation and the settings page.
//!
//! The settings window has two panes: the navigation on the left and the
//! page on the right. The keyboard lives in exactly one of them. The page
//! pane takes the keyboard over when a row of the page is picked, and the
//! navigation takes it back when Escape is pressed.

import { isShortcutComposing, type ShortcutLikeEvent } from "../interaction/contract.ts";

/** The pane that owns the keyboard. */
export type SettingsFocusZone = "nav" | "content";

/**
 * The row that follows the current one.
 *
 * The list stops at its ends: a list that wraps around would jump from the
 * last row back to the first one and hide the page below.
 */
export function nextContentRowId(
  rowIds: string[],
  currentId: string | null,
  step: number,
): string | null {
  if (rowIds.length === 0) return null;
  const currentIndex = currentId === null ? -1 : rowIds.indexOf(currentId);
  if (currentIndex === -1) {
    return step >= 0 ? rowIds[0] : rowIds[rowIds.length - 1];
  }
  const nextIndex = currentIndex + (step >= 0 ? 1 : -1);
  if (nextIndex < 0 || nextIndex >= rowIds.length) return null;
  return rowIds[nextIndex] ?? null;
}

/** Whether a key press belongs to a text field instead of the pane. */
export function isTextEntryTarget(target: Element | null): boolean {
  if (!target) return false;
  const tag = target.tagName;
  return (
    tag === "INPUT" ||
    tag === "TEXTAREA" ||
    tag === "SELECT" ||
    (target as HTMLElement).isContentEditable === true
  );
}

export function settingsSearchKey(
  event: ShortcutLikeEvent,
  hasQuery: boolean,
): "clear" | "select" | null {
  if (
    isShortcutComposing(event) || event.repeat ||
    event.metaKey || event.ctrlKey || event.altKey || event.shiftKey
  ) {
    return null;
  }
  if (event.key === "Escape" && hasQuery) return "clear";
  if (event.key === "Enter") return "select";
  return null;
}
