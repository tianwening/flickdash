//! The queue of the messages that are shown above the footer.
//!
//! Plugin output, backend notices and the errors of a failed activation all
//! end up here. Without a limit a plugin that emits a message per item would
//! cover the panel, so the queue is bounded and the oldest message goes
//! first. The bookkeeping is pure: the hook only stores what these functions
//! return and arms the timers.

export type ToastStyle = "info" | "success" | "warning" | "error";

export interface ToastEntry {
  /** Unique within the panel session. */
  id: number;
  style: string;
  title: string;
  message: string;
}

export interface ToastQueueOptions {
  /** The largest number of messages on screen. */
  limit?: number;
  /** How long a message stays, in milliseconds. */
  timeoutMs?: number;
}

/** The default number of messages that fit above the footer. */
export const TOAST_LIMIT = 3;

/** The default lifetime of a message. */
export const TOAST_TIMEOUT = 3200;

export function toastDuration(style: string, duration = TOAST_TIMEOUT): number {
  return style === "error" ? duration * 2 : duration;
}

/**
//! Adds a message and keeps the queue within its limit.
//!
//! The dropped ids are returned so the caller can cancel their timers: a
//! timer that fires for a message that is already gone would otherwise
//! remove a later message by mistake if the ids were ever reused.
*/
export function pushToast(
  current: readonly ToastEntry[],
  payload: Omit<ToastEntry, "id">,
  nextId: number,
  limit = TOAST_LIMIT,
): { toasts: ToastEntry[]; dropped: number[] } {
  const entry: ToastEntry = { ...payload, id: nextId };
  const toasts = [...current, entry];
  const dropped: number[] = [];
  while (toasts.length > limit) {
    const removed = toasts.shift();
    if (!removed) break;
    dropped.push(removed.id);
  }
  return { toasts, dropped };
}

/** Removes one message. Unknown ids leave the queue alone. */
export function dismissToast(
  current: readonly ToastEntry[],
  id: number,
): ToastEntry[] {
  if (!current.some((toast) => toast.id === id)) return [...current];
  return current.filter((toast) => toast.id !== id);
}

/**
//! Hands out the message ids and knows which timers are still armed.
//!
//! A timer of a message that was pushed out of the queue is cancelled, and a
//! hide of the panel cancels them all: a message that survives a hide would
//! be shown at the top of the next show, long after it made sense.
*/
export function createToastQueue(options?: ToastQueueOptions): {
  limit: number;
  timeoutMs: number;
  nextId: () => number;
  /** The ids whose timer was cancelled because the message left the queue. */
  prune: (dropped: readonly number[]) => void;
  forget: (id: number) => void;
  /** Every id that still waits for its timeout. */
  pending: () => number[];
  clear: () => number[];
} {
  const limit = options?.limit ?? TOAST_LIMIT;
  const timeoutMs = options?.timeoutMs ?? TOAST_TIMEOUT;
  let id = 0;
  const armed = new Set<number>();
  return {
    limit,
    timeoutMs,
    nextId: () => {
      id += 1;
      armed.add(id);
      return id;
    },
    prune: (dropped) => {
      for (const entry of dropped) armed.delete(entry);
    },
    forget: (entry) => {
      armed.delete(entry);
    },
    pending: () => [...armed],
    clear: () => {
      const all = [...armed];
      armed.clear();
      return all;
    },
  };
}
