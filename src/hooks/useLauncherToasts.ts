import { useCallback, useEffect, useRef, useState } from "react";
import type { ToastPayload } from "../types";
import {
  createToastQueue,
  dismissToast,
  pushToast as queueToast,
  toastDuration,
  type ToastStyle,
} from "../launcher/toasts";

export interface Toast extends ToastPayload {
  id: number;
}

export function useLauncherToasts() {
  const [toasts, setToasts] = useState<Toast[]>([]);
  const toastQueue = useRef(createToastQueue()).current;
  const toastList = useRef<Toast[]>([]);
  const toastTimers = useRef(new Map<number, number>());
  const dropToastTimer = useCallback((id: number) => {
    const timer = toastTimers.current.get(id);
    if (timer !== undefined) {
      window.clearTimeout(timer);
      toastTimers.current.delete(id);
    }
  }, []);

  const writeToasts = useCallback((next: Toast[]) => {
    toastList.current = next;
    setToasts(next);
  }, []);

  const pushToast = useCallback(
    (payload: ToastPayload) => {
      const id = toastQueue.nextId();
      // A plugin that emits a message per item must not cover the panel: the
      // oldest message leaves and its timer is cancelled with it.
      const queued = queueToast(toastList.current, payload, id, toastQueue.limit);
      for (const dropped of queued.dropped) dropToastTimer(dropped);
      toastQueue.prune(queued.dropped);
      writeToasts(queued.toasts);
      toastTimers.current.set(
        id,
        window.setTimeout(() => {
          toastTimers.current.delete(id);
          toastQueue.forget(id);
          writeToasts(dismissToast(toastList.current, id));
        }, toastDuration(payload.style, toastQueue.timeoutMs)),
      );
    },
    [dropToastTimer, toastQueue, writeToasts],
  );

  const notify = useCallback(
    (message: string, style: ToastStyle = "info") => {
      pushToast({ style, title: message, message: "" });
    },
    [pushToast],
  );

  // The timers outlive the component otherwise: a message that is still
  // waiting would write into the state of a panel that is gone.
  useEffect(
    () => () => {
      for (const id of toastQueue.clear()) dropToastTimer(id);
    },
    [dropToastTimer, toastQueue],
  );

  return { toasts, pushToast, notify };
}
