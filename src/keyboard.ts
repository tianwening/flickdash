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
