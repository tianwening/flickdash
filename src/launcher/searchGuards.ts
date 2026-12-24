//! The rules that decide which answer of the backend may land.
//!
//! Every request the panel sends is numbered by a local sequence. An answer
//! that carries an older number is late: the user typed on, the panel was
//! hidden, or the index was rebuilt in between. Late answers are dropped,
//! the empty query and the failures included.
//!
//! Nothing here knows about React. The hook hands its state to these
//! functions and applies what they return. The decision *which command may
//! be executed* lives in `selection.ts`.

export interface SearchResponse<T> {
  /** The sequence number of the request this answer belongs to. */
  sequence: number;
  /** The show the request was sent for. Zero means "never shown". */
  generation: number;
  /** True when the answer carries the results of the request. */
  ok: boolean;
  items?: T[];
  /** The error text of a failed request. */
  error?: string;
}

export interface SearchLanding<T> {
  /** True when the answer may change what is on screen. */
  accept: boolean;
  /** True when the request is over, so the spinner may stop. */
  settle: boolean;
  items?: T[];
  error?: string;
}

/**
//! Hands out the numbers of the requests.
//!
//! Fast typing sends a search for every keystroke and the answers come back
//! in any order, so each answer is compared with the number that is current
//! when it lands.
*/
export function createSearchSequence(): { next: () => number; current: () => number } {
  let sequence = 0;
  return {
    next: () => {
      sequence += 1;
      return sequence;
    },
    current: () => sequence,
  };
}

/**
//! Decides whether an answer may land.
//!
//! * An answer of an older request never lands and never settles the
//!   spinner: the request that is current still owns it.
//! * An answer that arrives while the panel is hidden never lands, so a
//!   search that was still running when the panel went away cannot paint
//!   itself into the next show.
//! * An answer of an older show never lands.
//! * A failure never replaces the results that are on screen. It settles the
//!   request and reports its error, nothing more.
*/
export function landSearchResponse<T>(
  response: SearchResponse<T>,
  state: { sequence: number; generation: number; visible: boolean },
): SearchLanding<T> {
  if (response.sequence !== state.sequence) return { accept: false, settle: false };
  if (!state.visible) return { accept: false, settle: true };
  if (response.generation !== state.generation) return { accept: false, settle: true };
  if (!response.ok) return { accept: false, settle: true, error: response.error };
  return { accept: true, settle: true, items: response.items ?? [] };
}

/**
//! Whether the panel counts as visible.
//!
//! The show and hide events are the authority. Before any of them arrived —
//! a page that runs outside of the window, or a show that was missed — the
//! visibility of the document is the fallback, so the panel is not left
//! unable to run anything.
*/
export function panelVisible(input: {
  signaled: boolean;
  visible: boolean;
  documentVisible: boolean;
}): boolean {
  return input.signaled ? input.visible : input.documentVisible;
}

/**
//! Handles a show number once.
//!
//! The number reaches the panel over two paths: the event, and the catch-up
//! query that recovers a show which happened before the listeners existed.
//! Whichever comes first handles it; the second one, every repeat and every
//! older number are ignored. Returns the number to handle, or null.
*/
export function nextShownGeneration(handled: number, generation: number): number | null {
  if (generation <= handled) return null;
  return generation;
}

/**
//! Whether a plugin tree may be put on screen.
//!
//! The session on screen wins: a tree of an older session is late output and
//! is dropped. So is every tree of a session that was retired when the panel
//! was hidden — the backend stops the session on a hide, and its last tree
//! would otherwise paint a plugin view into the next show that no longer
//! answers to any dispatch.
*/
export function acceptPluginRender(input: {
  /** The session the tree belongs to. */
  sessionId: string;
  /** The session that is on screen, if any. */
  currentSessionId: string | null;
  /** Sessions that were stopped when the panel was hidden. */
  retired: readonly string[];
  /** False while the panel is hidden. */
  visible: boolean;
}): boolean {
  if (!input.visible) return false;
  if (input.retired.includes(input.sessionId)) return false;
  if (input.currentSessionId !== null && input.sessionId !== input.currentSessionId) return false;
  return true;
}

export interface IconEpoch {
  /** The epoch the icon layer is in. */
  epoch: () => number;
  /** Moves to a new epoch: every id may be asked again, old answers die. */
  bump: () => number;
  /** Marks an id as asked for in the current epoch. False when it already was. */
  request: (id: string) => boolean;
  /** Releases the mark of one id, so it may be asked for again. */
  release: (id: string, at: number) => void;
  /** The icon to store, or null when the answer is late or empty. */
  accept: (id: string, at: number, icon: string | null) => string | null;
}

/**
//! The icon layer follows the generation of the icon cache of the backend.
//!
//! A rescan invalidates that cache and wakes the requests that were in
//! flight with no value. The front end bumps its own epoch for the same
//! event: the requests are stamped with the epoch they were sent in, an
//! answer of an older epoch never lands, and the marks are released so every
//! visible row asks once more. Without that, an application whose icon
//! changed — or a command that disappeared — keeps showing the old icon for
//! as long as the panel lives.
*/
export function createIconEpoch(): IconEpoch {
  let epoch = 0;
  const requested = new Map<string, number>();
  return {
    epoch: () => epoch,
    bump: () => {
      epoch += 1;
      requested.clear();
      return epoch;
    },
    request: (id) => {
      if (requested.get(id) === epoch) return false;
      requested.set(id, epoch);
      return true;
    },
    release: (id, at) => {
      if (requested.get(id) === at) requested.delete(id);
    },
    accept: (id, at, icon) => {
      if (at !== epoch) return null;
      if (requested.get(id) !== at) return null;
      if (!icon) return null;
      return icon;
    },
  };
}

/**
//! A one-in-flight outbox for the requests that answer over the event bus.
//!
//! The search of a plugin view is dispatched to its runtime, and the answer
//! comes back as a render event, so there is no request number to compare:
//! two dispatches that overtake each other leave the older text on screen.
//! Only one dispatch is in flight at a time and the latest value is sent
//! when it settles, which keeps the answers in order and drops the values
//! that were overtaken before they were ever sent.
*/
export function createOutbox<T>(): {
  /** The value to send now, or null while a request is in flight. */
  submit: (value: T) => T | null;
  /**
   * Called when the in-flight request settled. Returns the value to send
   * next — and stays busy, because that value is now the one in flight — or
   * null, which makes the outbox idle.
   */
  settle: () => T | null;
  /** True while a request is in flight. */
  pending: () => boolean;
  /** Forgets everything: the session that was being searched is over. */
  drop: () => void;
} {
  let inFlight = false;
  let waiting: T | null = null;
  return {
    submit: (value) => {
      if (inFlight) {
        waiting = value;
        return null;
      }
      inFlight = true;
      return value;
    },
    settle: () => {
      if (waiting !== null) {
        const next = waiting;
        waiting = null;
        return next;
      }
      inFlight = false;
      return null;
    },
    pending: () => inFlight,
    drop: () => {
      inFlight = false;
      waiting = null;
    },
  };
}
