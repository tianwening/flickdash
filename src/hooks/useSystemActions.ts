import { useCallback, useEffect, useRef, type Dispatch, type SetStateAction } from "react";
import { errorMessage, t } from "../i18n/i18n";
import { processKill, uninstallRun, type ProcessRow, type UninstallRow } from "../ipc";
import { findLiveProcessGroup, type ProcessGroup } from "../lib/processSort";
import type { ToastStyle } from "../launcher/toasts";

interface SystemActions {
  processGroups: ProcessGroup[];
  uninstallable: UninstallRow[];
  setProcesses: Dispatch<SetStateAction<ProcessRow[]>>;
  setUninstallable: Dispatch<SetStateAction<UninstallRow[]>>;
  notify: (message: string, style?: ToastStyle) => void;
  requestConfirm: (options: {
    title: string;
    message: string;
    primaryLabel?: string;
    onConfirm: () => void;
  }) => boolean;
}

export function useSystemActions({
  processGroups, uninstallable, setProcesses, setUninstallable, notify, requestConfirm,
}: SystemActions) {
  // The lists a confirmation re-checks against when it is answered. They
  // mirror the rows that are on screen at that moment, not the ones that
  // were there when the dialog opened.
  const processGroupsRef = useRef<ProcessGroup[]>([]);
  const uninstallableRef = useRef<UninstallRow[]>([]);
  useEffect(() => {
    processGroupsRef.current = processGroups;
  }, [processGroups]);
  useEffect(() => {
    uninstallableRef.current = uninstallable;
  }, [uninstallable]);
  const killProcessAt = useCallback(
    (entry: ProcessGroup, force: boolean) => {
      // Only the very processes the user pointed at may be signalled: the
      // pids have to still be on screen with the same start times, so a
      // recycled pid or a refreshed list is never hit by mistake.
      const live = findLiveProcessGroup(processGroupsRef.current, entry);
      if (!live) {
        notify(t("process.error.gone"), "error");
        return;
      }
      const pids = live.pids;
      if (pids.length === 0) return;
      const startTimes = live.startTimes ?? [];
      void Promise.allSettled(
        pids.map((pid, index) => processKill(pid, force, startTimes[index] ?? null)),
      ).then((results) => {
        const killed = pids.filter((_, index) => results[index]?.status === "fulfilled");
        const failed = results.filter(
          (result): result is PromiseRejectedResult => result.status === "rejected",
        );
        if (killed.length === 0) {
          notify(errorMessage(failed[0]?.reason), "error");
          return;
        }
        if (pids.length > 1) {
          notify(
            t(force ? "process.killedGroupForce" : "process.killedGroup", {
              name: live.name,
              count: killed.length,
            }),
            "success",
          );
        } else {
          notify(
            t(force ? "process.killedForce" : "process.killed", {
              name: live.name,
              pid: pids[0],
            }),
            "success",
          );
        }
        const killedPids = new Set(killed);
        setProcesses((prev) => prev.filter((row) => !killedPids.has(row.pid)));
        if (failed.length > 0) {
          notify(errorMessage(failed[0]?.reason), "error");
        }
      });
    },
    [notify, setProcesses],
  );

  const uninstallInFlight = useRef<Set<string>>(new Set());
  const uninstallAppById = useCallback(
    (id: string, name: string) => {
      if (uninstallInFlight.current.has(id)) return;
      uninstallInFlight.current.add(id);
      void uninstallRun(id)
        .then((result) => {
          if (result.verified) {
            notify(t("uninstall.done", { name }), "success");
            setUninstallable((prev) => prev.filter((row) => row.id !== id));
          } else {
            notify(t("uninstall.started", { name }), "info");
          }
        })
        .catch((error) => notify(errorMessage(error), "error"))
        .finally(() => uninstallInFlight.current.delete(id));
    },
    [notify, setUninstallable],
  );
  const uninstallAppAt = useCallback(
    (entry: UninstallRow) => uninstallAppById(entry.id, entry.name),
    [uninstallAppById],
  );

  /**
   * Ends a process only after the user confirmed it and the process is still
   * the very same one. The identity is captured when the question is asked;
   * the answer is checked against the list that is current at that moment.
   */
  const requestKillProcess = useCallback(
    (entry: ProcessGroup, force: boolean) => {
      const identity = {
        pids: [...entry.pids],
        startTimes: [...(entry.startTimes ?? [])],
      };
      const title = force ? t("process.action.forceKill") : t("process.action.terminate");
      const message =
        entry.count > 1
          ? t(
              force
                ? "process.action.forceKillGroupConfirm"
                : "process.action.terminateGroupConfirm",
              { name: entry.name, count: entry.count },
            )
          : t(
              force ? "process.action.forceKillConfirm" : "process.action.terminateConfirm",
              { name: entry.name, pid: entry.pids[0] ?? 0 },
            );
      requestConfirm({
        title,
        message,
        primaryLabel: title,
        onConfirm: () => {
          const live = findLiveProcessGroup(processGroupsRef.current, identity);
          if (!live) {
            notify(t("process.error.gone"), "error");
            return;
          }
          killProcessAt(live, force);
        },
      });
    },
    [killProcessAt, notify, requestConfirm],
  );

  /** Uninstalls an application only after confirmation and a fresh row check. */
  const requestUninstallApp = useCallback(
    (entry: UninstallRow) => {
      const { id, name } = entry;
      if (uninstallInFlight.current.has(id)) return;
      requestConfirm({
        title: t("action.uninstallApp"),
        message: t("action.uninstallAppConfirm", { name: [name, entry.location || id].join("\n") }),
        primaryLabel: t("action.uninstallApp"),
        onConfirm: () => {
          const live = uninstallableRef.current.find((row) => row.id === id);
          if (!live) {
            notify(t("uninstall.stale"), "error");
            return;
          }
          uninstallAppAt(live);
        },
      });
    },
    [notify, requestConfirm, uninstallAppAt],
  );

  return { killProcessAt, requestKillProcess, uninstallAppById, uninstallAppAt, requestUninstallApp };
}
