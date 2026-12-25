export type LauncherKeyAction = "move-down" | "move-up" | "run" | "escape" | "none";

export interface LauncherKeyEvent {
  key: string;
  keyCode: number;
  nativeEvent: { isComposing: boolean };
}

/**
 * True while an input method is composing. WebKit reports composition with
 * `isComposing`, and some IMEs additionally mark the key event with 229.
 */
export function isComposing(event: LauncherKeyEvent, stateComposing: boolean): boolean {
  return stateComposing || event.nativeEvent.isComposing || event.keyCode === 229;
}

export function keyAction(event: LauncherKeyEvent, stateComposing = false): LauncherKeyAction {
  if (isComposing(event, stateComposing)) return "none";
  switch (event.key) {
    case "ArrowDown":
      return "move-down";
    case "ArrowUp":
      return "move-up";
    case "Enter":
      return "run";
    case "Escape":
      return "escape";
    default:
      return "none";
  }
}

export function nextIndex(current: number, delta: number, count: number): number {
  if (count <= 0) return 0;
  return (current + delta + count) % count;
}

export type EscapeBehaviorMode = "clear-or-back" | "navigate-back" | "close-window";

export type EscapeResolution =
  | "cancel-quick-link"
  | "exit-settings"
  | "clear-query"
  | "close-subview"
  | "plugin-pop"
  | "plugin-back"
  | "plugin-close"
  | "hide-window";

export interface EscapeContext {
  behavior: EscapeBehaviorMode;
  hasQuery: boolean;
  hasQuickLinkTarget: boolean;
  mode: string;
  pluginDepth: number;
}

const SUBVIEW_MODES = new Set([
  "clipboard",
  "files",
  "snippets",
  "notes",
  "window-layout",
  "bookmarks",
  "emoji",
  "processes",
  "monitor",
  "uninstall",
  "packages",
]);

export function resolveEscapeAction(ctx: EscapeContext): EscapeResolution {
  if (ctx.hasQuickLinkTarget) return "cancel-quick-link";
  if (ctx.mode === "settings") return "exit-settings";
  if (ctx.behavior === "close-window") {
    return ctx.mode === "plugin" ? "plugin-close" : "hide-window";
  }
  if (SUBVIEW_MODES.has(ctx.mode)) {
    if (ctx.behavior === "clear-or-back" && ctx.hasQuery) return "clear-query";
    return "close-subview";
  }
  if (ctx.mode === "plugin") {
    if (ctx.pluginDepth > 1) return "plugin-pop";
    return "plugin-back";
  }
  if (ctx.behavior === "clear-or-back" && ctx.hasQuery) return "clear-query";
  return "hide-window";
}
