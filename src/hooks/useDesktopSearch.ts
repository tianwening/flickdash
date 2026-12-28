import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { errorMessage, t } from "../i18n/i18n";
import {
  fileContentSearch,
  fileOpen,
  screenshotsSearch,
  windowActivate,
  windowMinimize,
  windowLayoutScreens,
  windowMove,
  windowSearch,
  workspaceList,
  workspaceRemove,
  workspaceRestore,
} from "../ipc";
import {
  fileEntries,
  screenshotEntries,
  selectedDesktopIndex,
  windowEntries,
  windowRowMatchesScope,
  workspaceEntries,
  type DesktopEntry,
  type DesktopOperation,
  type DesktopScreen,
  type DesktopSearchMode,
} from "../launcher/desktopSearch";
import { createActivationGuard } from "../launcher/selection";
import type { ToastStyle } from "../launcher/toasts";

const EMPTY: readonly DesktopEntry[] = [];
const EMPTY_SCREENS: readonly DesktopScreen[] = [];

interface Answer {
  rows: readonly DesktopEntry[];
  screens?: readonly DesktopScreen[];
  ocrAvailable?: boolean;
  indexing?: boolean;
}

async function searchDesktop(mode: DesktopSearchMode, query: string): Promise<Answer> {
  switch (mode) {
    case "search-windows": {
      const [windows, screens] = await Promise.all([
        windowSearch(query),
        windowLayoutScreens().catch(() => []),
      ]);
      return {
        rows: windowEntries(windows),
        screens: screens.map((screen, index) => ({
          id: screen.id,
          index: index + 1,
          name: screen.name,
          isPrimary: screen.isPrimary,
        })),
      };
    }
    case "workspaces":
      return { rows: workspaceEntries(await workspaceList(), query) };
    case "file-contents":
      return { rows: query ? fileEntries(await fileContentSearch(query)) : EMPTY };
    case "screenshots": {
      const answer = await screenshotsSearch(query);
      return { ...answer, rows: screenshotEntries(answer.rows) };
    }
  }
}

export function useDesktopSearch(
  mode: DesktopSearchMode | null,
  query: string,
  visit: number,
  composing: boolean,
  isVisible: () => boolean,
  notify: (message: string, style?: ToastStyle) => void,
  windowScope: string,
) {
  const [revision, setRevision] = useState(0);
  const [snapshot, setSnapshot] = useState<{
    request: string;
    answer?: Answer;
    error?: unknown;
  } | null>(null);
  const [cursor, setCursor] = useState<{ scope: string; id: string } | null>(null);
  const refresh = useCallback(() => setRevision((value) => value + 1), []);
  const scope = JSON.stringify([mode, query, visit, windowScope]);
  const request = JSON.stringify([scope, revision]);
  const current = !composing && snapshot?.request === request ? snapshot : null;
  const allRows = current?.answer?.rows ?? EMPTY;
  const screens = current?.answer?.screens ?? EMPTY_SCREENS;
  const rows = useMemo(
    () => allRows.filter((row) => windowRowMatchesScope(row, windowScope)),
    [allRows, windowScope],
  );
  const selected = selectedDesktopIndex(rows, cursor?.scope === scope ? cursor.id : null);
  const select = useCallback((id: string) => setCursor({ scope, id }), [scope]);
  const live = useRef({ rows, request, mode });
  live.current = { rows, request, mode };
  const activation = useRef(createActivationGuard()).current;

  useEffect(() => {
    if (!mode || composing || !isVisible()) return;
    let cancelled = false;
    let timer: number;
    const poll = () => {
      if (cancelled || !isVisible()) return;
      void searchDesktop(mode, query.trim()).then((answer) => {
        if (cancelled || !isVisible()) return;
        setSnapshot({ request, answer });
        // The cursor follows the rows the user can see, so a scope that hides
        // the first window does not leave the panel without a selection.
        const first = answer.rows.find((row) => windowRowMatchesScope(row, windowScope));
        if (first) setCursor((current) => current?.scope === scope ? current : { scope, id: first.id });
        if (answer.indexing) timer = window.setTimeout(poll, 700);
      }).catch((error: unknown) => {
        if (!cancelled && isVisible()) setSnapshot({ request, error });
      });
    };
    timer = window.setTimeout(poll, query ? 110 : 0);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [composing, isVisible, mode, query, request, scope, windowScope]);

  const run = useCallback(async (
    id: string,
    operation: DesktopOperation = "primary",
    destinationScreenId?: number,
  ) => {
    const target = live.current;
    if (!target.mode || !isVisible()) return;
    const row = target.rows.find((item) => item.id === id);
    if (!row) return;
    if (operation === "minimize" && row.kind !== "window") return;
    if (
      operation === "move"
      && (row.kind !== "window" || !destinationScreenId || destinationScreenId <= 0)
    ) return;
    if ((operation === "restore" || operation === "remove") && row.kind !== "workspace") return;
    const activationKey = operation === "move"
      ? `${operation}:${id}:${destinationScreenId}`
      : `${operation}:${id}`;
    if (!activation.start(activationKey, target.request)) return;
    try {
      switch (row.kind) {
        case "window":
          if (operation === "minimize") {
            await windowMinimize(id);
            refresh();
            notify(t("desktop.windows.minimizedNotice"), "success");
          } else if (operation === "move") {
            await windowMove(id, destinationScreenId!);
            refresh();
            notify(t("desktop.windows.movedNotice"), "success");
          } else {
            await windowActivate(id);
          }
          break;
        case "file":
          await fileOpen(row.path);
          break;
        case "workspace": {
          if (operation === "remove") {
            await workspaceRemove(id);
            refresh();
            notify(t("desktop.workspaces.removed"), "success");
            break;
          }
          const dryRun = operation === "primary";
          const { applied, failed, matched, missing } = await workspaceRestore(id, dryRun);
          notify(
            dryRun
              ? t("desktop.workspaces.previewResult", { matched, missing })
              : t("desktop.workspaces.restoreResult", { applied, failed, missing }),
            missing || failed ? "warning" : "success",
          );
          break;
        }
      }
    } catch (error) {
      notify(errorMessage(error), "error");
    } finally {
      activation.finish();
    }
  }, [activation, isVisible, notify, refresh]);

  return {
    mode, rows, allRows, screens, selected, select, run, refresh, composing,
    loading: mode !== null && !current,
    error: current?.error === undefined ? null : errorMessage(current.error),
    ocrAvailable: current?.answer?.ocrAvailable,
    indexing: current?.answer?.indexing ?? false,
  };
}
