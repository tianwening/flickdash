import type { MessageKey } from "../locales";
import type { Subview } from "./subviews";

export const DESKTOP_SEARCH_VIEWS = {
  "search-windows": {
    title: "builtin.search-windows.title",
    placeholder: "desktop.windows.placeholder",
    empty: "desktop.windows.empty",
  },
  workspaces: {
    title: "builtin.workspaces.title",
    placeholder: "desktop.workspaces.placeholder",
    empty: "desktop.workspaces.empty",
  },
  "file-contents": {
    title: "builtin.file-contents.title",
    placeholder: "desktop.contents.placeholder",
    empty: "files.empty.noResults",
  },
  screenshots: {
    title: "builtin.screenshots.title",
    placeholder: "desktop.screenshots.placeholder",
    empty: "desktop.screenshots.empty",
  },
} as const satisfies Partial<Record<Subview, Record<"title" | "placeholder" | "empty", MessageKey>>>;

export type DesktopSearchMode = keyof typeof DESKTOP_SEARCH_VIEWS;
export type DesktopOperation = "primary" | "restore" | "remove" | "minimize" | "move";

export function isDesktopSearchMode(mode: string): mode is DesktopSearchMode {
  return Object.hasOwn(DESKTOP_SEARCH_VIEWS, mode);
}

export interface DesktopScreen {
  id: number;
  index: number;
  name: string;
  isPrimary: boolean;
}

export type DesktopEntry =
  | {
      kind: "window";
      id: string;
      title: string;
      appName: string;
      minimized: boolean;
      screenId: number | null;
      screenIndex: number | null;
      screenPrimary: boolean;
    }
  | { kind: "workspace"; id: string; title: string; windowCount: number }
  | { kind: "file"; id: string; title: string; path: string; matchText?: string | null };

export function selectedDesktopIndex(rows: readonly DesktopEntry[], cursor: string | null): number {
  if (cursor === null) return rows.length ? 0 : -1;
  return rows.findIndex((row) => row.id === cursor);
}

export interface WindowSearchEntry {
  id: string;
  title: string;
  appName: string;
  minimized: boolean;
  screenId: number | null;
  screenIndex: number | null;
  screenPrimary: boolean;
}

export interface WorkspaceSearchEntry {
  id: string;
  name: string;
  windowCount: number;
}

export interface FileSearchEntry {
  path: string;
  name: string;
}

export interface ScreenshotSearchEntry extends FileSearchEntry {
  matchText: string | null;
}

/** Maps the window list of the backend onto the rows the panel shows. */
export function windowEntries(windows: readonly WindowSearchEntry[]): DesktopEntry[] {
  return windows.map((window) => ({
    kind: "window",
    id: window.id,
    title: window.title,
    appName: window.appName,
    minimized: window.minimized,
    screenId: window.screenId ?? null,
    screenIndex: window.screenIndex ?? null,
    screenPrimary: window.screenPrimary ?? false,
  }));
}

/** The scope every window row belongs to before the user narrows the list. */
export const WINDOW_SCOPE_ALL = "all";

export type WindowScopeKind = "all" | "app" | "screen";

export interface WindowScopeOption {
  value: string;
  kind: WindowScopeKind;
  appName: string | null;
  screenIndex: number | null;
  screenPrimary: boolean;
}

export function windowScopeValue(
  kind: Exclude<WindowScopeKind, "all">,
  key: string | number,
): string {
  return `${kind}:${key}`;
}

/**
 * Builds the scopes of the window list from the rows on screen: one scope per
 * application and one per display. The options follow the rows, so a scope
 * never points at a window that is not there.
 */
export function windowScopeOptions(rows: readonly DesktopEntry[]): WindowScopeOption[] {
  const apps = new Map<string, string>();
  const screens = new Map<number, { index: number; primary: boolean }>();
  for (const row of rows) {
    if (row.kind !== "window") continue;
    if (row.appName && !apps.has(row.appName)) apps.set(row.appName, row.appName);
    if (row.screenIndex !== null && !screens.has(row.screenIndex)) {
      screens.set(row.screenIndex, { index: row.screenIndex, primary: row.screenPrimary });
    }
  }
  return [
    {
      value: WINDOW_SCOPE_ALL,
      kind: "all",
      appName: null,
      screenIndex: null,
      screenPrimary: false,
    },
    ...[...apps.keys()].sort((a, b) => a.localeCompare(b)).map((appName) => ({
      value: windowScopeValue("app", appName),
      kind: "app" as const,
      appName,
      screenIndex: null,
      screenPrimary: false,
    })),
    ...[...screens.values()]
      .sort((a, b) => a.index - b.index)
      .map((screen) => ({
        value: windowScopeValue("screen", screen.index),
        kind: "screen" as const,
        appName: null,
        screenIndex: screen.index,
        screenPrimary: screen.primary,
      })),
  ];
}

/** Whether a window row belongs to the chosen scope. */
export function windowRowMatchesScope(row: DesktopEntry, scope: string): boolean {
  if (scope === WINDOW_SCOPE_ALL || scope === "") return true;
  if (row.kind !== "window") return true;
  const separator = scope.indexOf(":");
  if (separator < 0) return true;
  const kind = scope.slice(0, separator);
  const key = scope.slice(separator + 1);
  if (kind === "app") return row.appName === key;
  if (kind === "screen") return row.screenIndex === Number(key);
  return true;
}

/** Maps the workspace list of the backend onto the rows the panel shows. */
export function workspaceEntries(
  workspaces: readonly WorkspaceSearchEntry[],
  query: string,
): DesktopEntry[] {
  const needle = query.toLocaleLowerCase();
  return workspaces
    .filter((workspace) => workspace.name.toLocaleLowerCase().includes(needle))
    .map((workspace) => ({
      kind: "workspace",
      id: workspace.id,
      title: workspace.name,
      windowCount: workspace.windowCount,
    }));
}

/** Maps a file row of the backend onto the rows the panel shows. */
export function fileEntries(files: readonly FileSearchEntry[]): DesktopEntry[] {
  return files.map((file) => ({
    kind: "file",
    id: file.path,
    path: file.path,
    title: file.name,
  }));
}

/** Maps a screenshot row of the backend onto the rows the panel shows. */
export function screenshotEntries(
  screenshots: readonly ScreenshotSearchEntry[],
): DesktopEntry[] {
  return screenshots.map((shot) => ({
    kind: "file",
    id: shot.path,
    path: shot.path,
    title: shot.name,
    matchText: shot.matchText,
  }));
}
