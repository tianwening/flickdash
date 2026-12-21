//! The decision which command a key press or a click runs.
//!
//! The rule lives outside of React and outside of the views: a different
//! result row must not change which command is executed. The views only
//! hand the state to these functions.

/** How an activation was asked for. */
export type ActivationVia = "keyboard" | "pointer";

export interface Selectable {
  id: string;
}

export interface RootActivationState {
  /** The results that are on screen. */
  results: readonly Selectable[];
  /** The index of the highlighted row. */
  selected: number;
  /** The query in the input field. */
  query: string;
  /** The query the results belong to. */
  resultsQuery: string;
  /** True while a search is in flight. */
  searching: boolean;
  /** False while the panel is hidden. Defaults to true. */
  visible?: boolean;
  /** The show the panel is in right now. */
  generation?: number;
  /** The show the results on screen were fetched for. */
  resultsGeneration?: number;
  /**
   * How the activation was asked for. The keyboard has to wait for the
   * results of the text that is in the input field; a pointer press aims at
   * a row the user can see. Defaults to "keyboard".
   */
  via?: ActivationVia;
}

/**
 * True when the show of the results is not the show that is on screen.
 *
 * A show number of zero means "no show was ever signalled" — a page that
 * runs outside of the launcher window. There is nothing to compare with, so
 * it is not a mismatch.
 */
function fromAnotherShow(state: {
  generation?: number;
  resultsGeneration?: number;
}): boolean {
  if (state.generation === undefined || state.resultsGeneration === undefined) return false;
  if (state.generation <= 0) return false;
  return state.generation !== state.resultsGeneration;
}

/**
 * The command that may be executed right now, or null when nothing may be
 * executed.
 *
 * A result of an older query is never executed: fast typing plus Enter used
 * to launch whatever was selected before the search had settled. A result
 * that survived a hide is never executed either, and neither is one that
 * belongs to an older show: the panel is painted again with a new show
 * number, and until the search of that show has landed the rows on screen
 * are a snapshot of the past.
 */
export function resolveRootActivation<T extends Selectable>(
  state: RootActivationState & { results: readonly T[] },
): T | null {
  if (state.visible === false) return null;
  if (state.searching) return null;
  const via = state.via ?? "keyboard";
  if (via === "keyboard" && state.resultsQuery !== state.query) return null;
  if (fromAnotherShow(state)) return null;
  const result = state.results[state.selected];
  return result ?? null;
}

/**
 * The row a pointer press may run, or null.
 *
 * A click aims at something the user can see, so it is not held back by a
 * search that is still settling or by a text field that moved on. It is
 * still held back when the panel is hidden, when the results belong to an
 * older show, or when the row is no longer part of the results on screen: a
 * late answer replaced it after the pointer went down.
 */
export function resolvePointerActivation<T extends Selectable>(
  state: Pick<RootActivationState, "visible" | "generation" | "resultsGeneration"> & {
    results: readonly T[];
  },
  target: T,
): T | null {
  if (state.visible === false) return null;
  if (fromAnotherShow(state)) return null;
  return state.results.find((result) => result.id === target.id) ?? null;
}

export interface PluginActivationState<T> {
  /** The items that are on screen. */
  items: readonly T[];
  /** The index of the highlighted row. */
  selected: number;
  /** False while the panel is hidden. Defaults to true. */
  visible?: boolean;
}

/**
 * The plugin item that may be executed right now, or null.
 *
 * A hidden panel executes nothing, so a key that was still in the queue when
 * the panel went away cannot open a plugin action later on.
 */
export function resolvePluginActivation<T>(state: PluginActivationState<T>): T | null {
  if (state.visible === false) return null;
  return state.items[state.selected] ?? null;
}

/**
 * Guards against a second activation while one is still running. Opening
 * the same command twice is never wanted, no matter which input started it.
 *
 * A key that repeats, or an Enter followed by a click on the same row, is
 * refused for a short window after the activation ended as well: most
 * commands hide the panel, so the second one would land on the next show and
 * open the command a second time. A different row, or the same row in a
 * result set that changed since — a different token — is never held back.
 */
export function createActivationGuard(options?: {
  /** Injectable clock, so the window can be tested without waiting. */
  now?: () => number;
  /** How long a repeat of the same activation is refused. */
  repeatWindowMs?: number;
}): {
  start: (commandId?: string, token?: string | number) => boolean;
  finish: () => void;
  active: () => boolean;
} {
  const now = options?.now ?? (() => Date.now());
  const repeatWindowMs = options?.repeatWindowMs ?? 350;
  let running = false;
  let lastId: string | null = null;
  let lastToken: string | number | null = null;
  let lastAt = Number.NEGATIVE_INFINITY;
  return {
    start: (commandId = "", token = 0) => {
      if (running) return false;
      // The window only guards a real command: an activation that does not
      // say what it ran has nothing to compare with.
      const repeated =
        commandId !== "" &&
        commandId === lastId &&
        token === lastToken &&
        now() - lastAt < repeatWindowMs;
      if (repeated) return false;
      running = true;
      lastId = commandId;
      lastToken = token;
      lastAt = now();
      return true;
    },
    finish: () => {
      running = false;
      // The window is measured from the moment the activation ended: a
      // command that takes a while to run must not open a second one right
      // after it.
      lastAt = now();
    },
    active: () => running,
  };
}
