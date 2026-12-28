export type ConfirmFocus = "dismiss" | "primary";

export type ConfirmKeyAction =
  | "cancel"
  | "confirm"
  | "next"
  | "previous"
  | "focus-dismiss"
  | "block";

interface ConfirmKeyInput {
  key: string;
  active: ConfirmFocus | null;
  shiftKey?: boolean;
  modifierKey?: boolean;
}

/** Resolves one key in the shared confirmation dialog without touching the DOM. */
export function confirmDialogKeyAction({
  key,
  active,
  shiftKey = false,
  modifierKey = false,
}: ConfirmKeyInput): ConfirmKeyAction | null {
  if (key === "Escape") return "cancel";
  if (key === "Enter") {
    if (modifierKey || active === null) return "block";
    return active === "primary" ? "confirm" : "cancel";
  }
  if (key === "Tab" && !modifierKey) {
    if (active === null) return "focus-dismiss";
    if (shiftKey) return active === "primary" ? "next" : "previous";
    return active === "dismiss" ? "next" : "previous";
  }
  if ((key === "ArrowLeft" || key === "ArrowRight") && !modifierKey && active !== null) {
    return active === "dismiss" ? "next" : "previous";
  }
  return null;
}

export function otherConfirmFocus(focus: ConfirmFocus): ConfirmFocus {
  return focus === "dismiss" ? "primary" : "dismiss";
}
