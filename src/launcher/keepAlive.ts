/**
 * The rules that keep the panel on screen when it loses the keyboard focus.
 *
 * A launcher normally hides itself when the user moves to another app. That
 * is wrong while the panel is in use: a path has to be copied from the
 * clipboard app, or a screenshot is taken with a shortcut that takes the
 * keyboard focus away. In both cases the panel has to stay, with what was
 * typed still in it.
 */

/** True for an element the user types into. */
export function isTextEntryElement(element: Element | null): boolean {
  if (!element) return false;
  if (element.tagName === "TEXTAREA") return true;
  if (element.tagName === "INPUT") {
    const type = (element as HTMLInputElement).type;
    return ![
      "button",
      "submit",
      "reset",
      "checkbox",
      "radio",
      "file",
      "color",
      "range",
    ].includes(type);
  }
  return (element as HTMLElement).isContentEditable === true;
}

/**
 * True when a focus loss must not dismiss the panel.
 *
 * Both the launcher palette and settings view dismiss when the user clicks
 * outside or switches to another app.
 */
export function shouldKeepAlive(_mode: string, _textEntryFocused: boolean): boolean {
  return false;
}

