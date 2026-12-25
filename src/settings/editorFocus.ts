//! Tracks the inline editors of the settings pages.
//!
//! An open editor owns the keyboard: Escape cancels the edit instead of
//! handing the focus to another pane, and the arrow keys stay in the field
//! instead of walking the list behind it.
//!
//! The editors live deep in the tree — an alias is edited inside a row of a
//! table, a quicklink is edited inside a card — so they cannot report their
//! state to the page that owns the keyboard one prop at a time. They share
//! this small store instead.

let openCount = 0;
const listeners = new Set<() => void>();

function notify(): void {
  for (const listener of listeners) listener();
}

/**
 * Marks an editor as open and returns the function that closes it again.
 *
 * The returned function is safe to call twice, so a component can release
 * its editor when it unmounts while the editor is still open.
 */
export function openEditor(): () => void {
  openCount += 1;
  notify();
  let closed = false;
  return () => {
    if (closed) return;
    closed = true;
    openCount = Math.max(0, openCount - 1);
    notify();
  };
}

/** Whether an editor of the settings pages is open right now. */
export function isEditorOpen(): boolean {
  return openCount > 0;
}

/** Notifies the listener whenever an editor opens or closes. */
export function subscribeEditorFocus(listener: () => void): () => void {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}
