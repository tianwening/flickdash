/**
 * The extension whose preferences should be opened.
 *
 * A plugin asks the host to open its preferences, and the host answers
 * with an event. The settings view is not always mounted, so the request
 * is kept here: the plugin manager reads it when it appears.
 */

type Listener = (extensionId: string) => void;

let current: string | null = null;
const listeners = new Set<Listener>();

/** Asks for the preferences of an extension to be opened. */
export function requestPluginPreferences(extensionId: string): void {
  if (!extensionId) return;
  current = extensionId;
  for (const listener of listeners) {
    listener(extensionId);
  }
}

/** The extension whose preferences were asked for, if any. */
export function pluginPreferencesTarget(): string | null {
  return current;
}

/** Watches for the request. The returned function stops watching. */
export function onPluginPreferencesRequest(listener: Listener): () => void {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}
