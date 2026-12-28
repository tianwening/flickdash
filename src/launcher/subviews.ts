//! The pure logic of the panel subviews.
//!
//! A subview is a page the launcher opens from the root list: the clipboard
//! history and the file search. Both keep the query in the shared input
//! field, so the controller has to decide what a keystroke means on each
//! page, and what may be executed from it. Everything that decides that
//! lives here and is tested without a view.
//!
//! The rows themselves are produced by the components, which export the same
//! pure functions their render uses (`clipRows`, `fileRows`, `clampSelection`)
//! and their own empty states. A second implementation here would let the
//! keyboard act on a row the view does not draw, so this module only owns what
//! a component cannot: which page is on screen, what its keys mean, and whether
//! a late answer may still land.

/**
 * Single source of truth for all panel subviews (pages that are not the root
 * list, a plugin, or settings).
 */
export const SUBVIEWS = [
  "clipboard",
  "files",
  "file-contents",
  "screenshots",
  "snippets",
  "notes",
  "window-layout",
  "search-windows",
  "workspaces",
  "bookmarks",
  "browser",
  "emoji",
  "apple-shortcuts",
  "powertoys",
  "processes",
  "monitor",
  "uninstall",
  "packages",
  "store",
] as const;

/** The pages that are not the root list, a plugin or the settings. */
export type Subview = (typeof SUBVIEWS)[number];

const SUBVIEW_SET: ReadonlySet<string> = new Set(SUBVIEWS);

export const isSubview = (mode: string): mode is Subview => SUBVIEW_SET.has(mode);

/**
 * Whether an answer of a search may still be put on screen.
 *
 * Fast typing sends one request per keystroke. Only the newest request may
 * land; an older answer that arrives late would replace what the user can
 * already read, and an Enter right after it would run a row of a query that
 * is no longer in the field.
 *
 * `landed` is the number of the newest answer that was accepted, `incoming`
 * the number of the one that just arrived.
 */
export function acceptRows(landed: number, incoming: number): boolean {
  if (!Number.isFinite(landed) || !Number.isFinite(incoming)) return false;
  return incoming >= landed;
}

/**
 * The keyboard of a subview.
 * - Clipboard: `Mod+Shift+P` toggles pin, `Mod+Backspace` removes entry.
 * - `Mod+P` (filter) and `Mod+K` (actions) are handled by the overlay controller.
 */
export function subviewKeyAction(
  view: Subview,
  event: {
    key: string;
    metaKey: boolean;
    ctrlKey: boolean;
    shiftKey?: boolean;
    altKey?: boolean;
    isComposing?: boolean;
    keyCode?: number;
    repeat?: boolean;
  },
): "pin" | "remove" | "none" {
  if (view !== "clipboard") return "none";
  if (event.isComposing || event.keyCode === 229 || event.repeat) return "none";
  const modified = event.metaKey || event.ctrlKey;
  if (!modified || event.altKey) return "none";
  if (event.shiftKey && event.key.toLowerCase() === "p") return "pin";
  if (!event.shiftKey && event.key === "Backspace") return "remove";
  return "none";
}
