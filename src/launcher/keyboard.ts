import { isSubview } from "./subviews.ts";

export type LauncherKeyAction = "move-down" | "move-up" | "run" | "escape" | "none";

export interface LauncherKeyEvent {
  key: string;
  keyCode: number;
  metaKey?: boolean;
  ctrlKey?: boolean;
  shiftKey?: boolean;
  altKey?: boolean;
  repeat?: boolean;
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
      if (event.repeat || event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) {
        return "none";
      }
      return "run";
    case "Escape":
      if (event.repeat) return "none";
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

export function resolveEscapeAction(ctx: EscapeContext): EscapeResolution {
  if (ctx.hasQuickLinkTarget) return "cancel-quick-link";
  if (ctx.mode === "settings") return "exit-settings";
  if (ctx.behavior === "close-window") {
    return ctx.mode === "plugin" ? "plugin-close" : "hide-window";
  }
  if (isSubview(ctx.mode)) {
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

export type EmptyBackspaceResolution =
  | "close-subview"
  | "plugin-pop"
  | "plugin-back"
  | "none";

export interface EmptyBackspaceContext {
  mode: string;
  hasQuery: boolean;
  pluginDepth: number;
  inOtherEditable: boolean;
}

export function resolveEmptyBackspaceAction(
  ctx: EmptyBackspaceContext,
): EmptyBackspaceResolution {
  if (ctx.hasQuery || ctx.inOtherEditable) return "none";
  if (isSubview(ctx.mode)) return "close-subview";
  if (ctx.mode === "plugin") {
    return ctx.pluginDepth > 1 ? "plugin-pop" : "plugin-back";
  }
  return "none";
}
