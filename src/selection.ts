// The decision which command a key press or a click runs.
//
// The rule lives outside of React and outside of the views: a different
// result row must not change which command is executed. The views only
// hand the state to these functions.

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
}

/**
 * The command that may be executed right now, or null when nothing may be
 * executed.
 *
 * A result of an older query is never executed: fast typing plus Enter used
 * to launch whatever was selected before the search had settled.
 */
export function resolveRootActivation<T extends Selectable>(
  state: RootActivationState & { results: readonly T[] },
): T | null {
  if (state.searching) return null;
  if (state.resultsQuery !== state.query) return null;
  const result = state.results[state.selected];
  return result ?? null;
}

/**
 * Guards against a second activation while one is still running. Opening
 * the same command twice is never wanted, no matter which input started it.
 */
export function createActivationGuard(): {
  start: () => boolean;
  finish: () => void;
  active: () => boolean;
} {
  let running = false;
  return {
    start: () => {
      if (running) return false;
      running = true;
      return true;
    },
    finish: () => {
      running = false;
    },
    active: () => running,
  };
}
