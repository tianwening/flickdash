import { invoke } from "@tauri-apps/api/core";

import { getLocale } from "./i18n/i18n";
import type {
  ToolStatus,
  ClipAction,
  Clip,
  ClipRaw,
  Snippet,
  Layout,
  LocalPlugin,
  ExpandedSnippet,
  FileRow,
  ImportCategory,
  ConflictPolicy,
  ImportPreview,
  ImportReport,
  ClipboardPolicy,
  ClipboardPrivacySnapshot,
  Note,
  PluginPreferencesManifest,
} from "./types";
import type { BookmarkMatchItem } from "./lib/bookmarks";
import type { RecentFileFilter } from "./lib/fileSearchLogic";
import type { CommandHotkeyBinding } from "./settings/commandHotkeys";

export const bookmarksSearch = (query: string, limit?: number) =>
  invoke<BookmarkMatchItem[]>(
    "bookmarks_search",
    limit === undefined ? { query } : { query, limit },
  );
export interface BookmarkBrowserInfo {
  browser: string;
  profiles: string[];
  count: number;
}

export const bookmarkBrowsers = (): Promise<BookmarkBrowserInfo[]> =>
  invoke<BookmarkBrowserInfo[]>("bookmark_browsers");

export interface ProcessRow {
  pid: number;
  name: string;
  cpuPercent: string;
  cpuValue: number;
  memory: string;
  memoryKb: number;
  /** Platform creation identity used to reject PID reuse. */
  startTime: number | null;
  /** Application bundle or executable path; null for system processes. */
  iconPath: string | null;
}

export const processList = (): Promise<ProcessRow[]> =>
  invoke<ProcessRow[]>("process_list");

export const processKill = (
  pid: number,
  force = false,
  startTime: number | null = null,
): Promise<void> =>
  invoke<void>("process_kill", { pid, force, startTime });

export const processIcon = (path: string): Promise<string | null> =>
  invoke<string | null>("process_icon", { path });

export interface SystemMetrics {
  cpuPercent: number;
  cpuUserPercent: number;
  cpuSystemPercent: number;
  cpuCores: number;
  memoryUsed: string;
  memoryTotal: string;
  memoryPercent: number;
  diskUsed: string;
  diskTotal: string;
  diskPercent: number;
}

export const systemMetrics = (): Promise<SystemMetrics> =>
  invoke<SystemMetrics>("system_metrics");

export interface UninstallRow {
  id: string;
  name: string;
  version: string;
  location: string;
}

export interface UninstallResult {
  verified: boolean;
}

export const uninstallList = (): Promise<UninstallRow[]> =>
  invoke<UninstallRow[]>("uninstall_list");

export const uninstallRun = (id: string): Promise<UninstallResult> =>
  invoke<UninstallResult>("uninstall_run", { id });

/** One package manager of the machine. */
export interface PackageProvider {
  id: string;
  installed: boolean;
  version: string;
  /** The stable error code when the provider could not be read. */
  error: string | null;
  upgradable: number;
  broken: number;
}

/** One package of one package manager. */
export interface PackageRow {
  provider: string;
  kind: string;
  id: string;
  name: string;
  installedVersion: string;
  availableVersion: string;
  state: string;
  duplicate: boolean;
}

/** The packages of the machine. */
export interface PackageSnapshot {
  providers: PackageProvider[];
  rows: PackageRow[];
  cleanupBytes: number;
  selection: string;
}

export const packagesSnapshot = (): Promise<PackageSnapshot> =>
  invoke<PackageSnapshot>("packages_snapshot");

export const packagesProviders = (): Promise<PackageProvider[]> =>
  invoke<PackageProvider[]>("packages_providers");

/** Localized notification strings passed to the Rust package task runner. */
export interface PackageNotifyTemplates {
  failedTitle: string;
  failedBody: string;
  interactiveBody: string;
  batchDoneTitle: string;
  batchDoneBody: string;
  batchPartialBody: string;
}

/** Live state of one background package upgrade task. */
export interface PackageTask {
  taskId: number;
  provider: string;
  action: "upgrade" | "upgradeAll" | string;
  id: string;
  name: string;
  kind: string;
  packageState: string;
  status: "queued" | "running" | "succeeded" | "failed" | "cancelled" | string;
  lastLine: string;
  tailLines: string[];
  error: string | null;
  needsTerminal: boolean;
}

export const packagesTasks = (): Promise<PackageTask[]> =>
  invoke<PackageTask[]>("packages_tasks");

export const packagesStart = (
  action: "upgrade" | "upgradeAll",
  provider: string,
  id?: string,
  name?: string,
  kind?: string,
  packageState?: string,
  notify?: PackageNotifyTemplates,
): Promise<PackageTask> =>
  invoke<PackageTask>("packages_start", {
    action,
    provider,
    id,
    name,
    kind,
    packageState,
    notify,
  });

export const packagesCancel = (taskId: number): Promise<void> =>
  invoke<void>("packages_cancel", { taskId });

export const packagesDismissTask = (taskId: number): Promise<void> =>
  invoke<void>("packages_dismiss_task", { taskId });

/**
 * Carries out a change of a package manager in a terminal window.
 */
export const packagesAction = (
  action: "upgrade" | "upgradeAll" | "diagnostics",
  provider: string,
  id?: string,
  kind?: string,
  packageState?: string,
): Promise<void> =>
  invoke<void>("packages_action", { action, provider, id, kind, packageState });

export const bookmarkOpen = (url: string) =>
  invoke<void>("bookmark_open", { url });
export const commandHotkeysList = () =>
  invoke<CommandHotkeyBinding[]>("command_hotkeys_list");
export const commandHotkeySave = (commandId: string, shortcut: string) =>
  invoke<CommandHotkeyBinding>("command_hotkey_save", { commandId, shortcut });
export const commandHotkeyClear = (commandId: string) =>
  invoke<void>("command_hotkey_clear", { commandId });

export const listPlugins = () => invoke<LocalPlugin[]>("list_plugins");
export interface PluginPermissionStatus {
  name: string;
  granted: boolean;
}
export const pluginPermissions = (id: string) =>
  invoke<PluginPermissionStatus[]>("plugin_permissions", { id });
export const pluginSetPermission = (id: string, permission: string, granted: boolean) =>
  invoke<PluginPermissionStatus[]>("plugin_set_permission", { id, permission, granted });
export const installPlugin = (source: string) => invoke<LocalPlugin>("install_plugin", { source });
export const setPluginEnabled = (id: string, enabled: boolean) =>
  invoke<void>("set_plugin_enabled", { id, enabled });
export const uninstallPlugin = (id: string) => invoke<void>("uninstall_plugin", { id });
export const pluginPreferences = (id: string, values: Record<string, unknown> | null = null) =>
  invoke<Record<string, unknown>>("plugin_preferences", { id, values });

/**
 * Reads the preference definitions of one extension.
 *
 * The manifest of the installed extension is the only source, so the panel
 * never has to guess what a field looks like.
 */
export const pluginPreferencesManifest = (id: string) =>
  invoke<PluginPreferencesManifest>("plugin_preferences_manifest", { id });

export interface PluginInspection {
  rootPath: string;
  id: string;
  title: string;
  version: string;
  commandCount: number;
  preferenceCount: number;
  hasRequiredPreference: boolean;
  built: boolean;
  missingEntries: string[];
  alreadyInstalled: boolean;
  installedVersion?: string | null;
}

export const pickPluginSource = () => invoke<string | null>("pick_plugin_source");
export const inspectLocalPlugin = (source: string) =>
  invoke<PluginInspection>("inspect_local_plugin", { source });
export const installPluginAndEnable = (source: string, enable: boolean) =>
  invoke<LocalPlugin>("install_plugin_and_enable", { source, enable });

export const toolsStatus = () => invoke<ToolStatus>("tools_status");

/**
 * Maps one backend entry onto what the views use. Image placeholders are kept
 * so the history view can filter and preview them when a data URL is available.
 */
export function toClip(raw: ClipRaw): Clip | null {
  const isImage = raw.kind === "image";
  if (!isImage && typeof raw.text !== "string") return null;
  const maybePreview = (raw as { preview_data_url?: unknown }).preview_data_url;
  const previewDataUrl = typeof maybePreview === "string" ? maybePreview : undefined;
  const source =
    raw.source && typeof raw.source.process_name === "string" && raw.source.process_name !== ""
      ? raw.source
      : null;
  return {
    id: raw.id,
    text: typeof raw.text === "string" ? raw.text : "",
    pinned: raw.pinned === true,
    kind: raw.kind,
    byteSize: raw.byte_size,
    createdAt: raw.created_at,
    lastUsed: raw.last_used,
    imageDimensions: isImage ? raw.image_dimensions : undefined,
    previewDataUrl,
    source,
  };
}

export const clipHistory = async (action: ClipAction): Promise<Clip[]> => {
  const rows = await invoke<ClipRaw[]>("clip_history", { action });
  return rows.map(toClip).filter((row): row is Clip => row !== null);
};
export const clipImagePreview = (id: string) =>
  invoke<string | null>("clip_image_preview", { id });
export const clipRestoreAndPaste = (id: string) =>
  invoke<void>("clip_restore_and_paste", { id });
/** Writes text to the clipboard and pastes it if the previous app had a focused text input. */
export const clipWriteAndPasteIfFocused = (text: string) =>
  invoke<boolean>("clip_write_and_paste_if_focused", { text });
/** Writes text to the clipboard, hides the panel, and pastes it into the frontmost app. */
export const clipWriteAndPaste = (text: string) =>
  invoke<void>("clip_write_and_paste", { text });
/** Writes text to the system clipboard. */
export const clipWrite = (text: string) => invoke<void>("clip_write", { text });
export const snippetList = () => invoke<Snippet[]>("snippet_list");
export const snippetSave = (draft: Snippet) => invoke<void>("snippet_save", { ...draft });
export const snippetRemove = (id: string) => invoke<boolean>("snippet_remove", { id });
export const snippetExpand = (keyword: string, copy: boolean, now = new Date()) =>
  invoke<ExpandedSnippet>("snippet_expand", {
    keyword,
    copy,
    date: now.toLocaleDateString(getLocale()),
    time: now.toLocaleTimeString(getLocale()),
  });
export interface FileSearchPage {
  rows: FileRow[];
  total: number | null;
  nextCursor: string | null;
  revision: number;
  stale: boolean;
}

export const fileSearch = (
  query: string,
  home?: "preview" | "all",
  recentFilter?: RecentFileFilter,
  cursor?: string,
  limit?: number,
) =>
  invoke<FileSearchPage>("file_search", {
    query,
    home,
    recentFilter,
    cursor,
    limit,
  });

export const fileContentSearch = (query: string) =>
  invoke<FileRow[]>("file_content_search", { query });

export interface WindowSearchRow {
  id: string;
  title: string;
  appName: string;
  minimized: boolean;
  screenId: number | null;
  screenIndex: number | null;
  screenPrimary: boolean;
}

export const windowSearch = (query: string) =>
  invoke<WindowSearchRow[]>("window_search", { query });

export const windowActivate = (id: string) =>
  invoke<void>("window_activate", { id });

export const windowMinimize = (id: string) =>
  invoke<void>("window_minimize", { id });

export const windowMove = (id: string, screenId: number) =>
  invoke<void>("window_move", { id, screenId });

export interface WorkspaceView {
  id: string;
  name: string;
  windowCount: number;
}

export interface WorkspaceRestoreResult {
  applied: number;
  missing: number;
  failed: number;
  matched: number;
}

export const workspaceList = () => invoke<WorkspaceView[]>("workspace_list");
export const workspaceSave = (name: string) => invoke<WorkspaceView>("workspace_save", { name });
export const workspaceRestore = (id: string, dryRun: boolean) =>
  invoke<WorkspaceRestoreResult>("workspace_restore", { id, dryRun });
export const workspaceRemove = (id: string) => invoke<void>("workspace_remove", { id });

export interface ScreenshotSearchRow {
  name: string;
  path: string;
  modified: number | null;
  size: number | null;
  matchText: string | null;
}

export interface ScreenshotSearchResult {
  rows: ScreenshotSearchRow[];
  ocrAvailable: boolean;
  indexing: boolean;
}

export const screenshotsSearch = (query: string) =>
  invoke<ScreenshotSearchResult>("screenshots_search", { query });
export const layoutPreview = (command: string) => invoke<Layout>("layout_preview", { command });

/** The state of the clipboard privacy engine. */
export const clipPrivacyGet = (): Promise<ClipboardPrivacySnapshot> =>
  invoke<ClipboardPrivacySnapshot>("clip_privacy_get");

/** Applies a privacy policy and returns the state the engine is now in. */
export const clipPrivacySet = (policy: ClipboardPolicy, paused?: boolean): Promise<ClipboardPrivacySnapshot> =>
  invoke<ClipboardPrivacySnapshot>("clip_privacy_set", { policy, paused });

/** Pauses or resumes the capture without losing the history. */
export const clipPrivacyPause = (paused: boolean): Promise<ClipboardPrivacySnapshot> =>
  invoke<ClipboardPrivacySnapshot>("clip_privacy_pause", { paused });

/** Drops the entries the retention policy no longer allows. */
export const clipApplyRetention = (): Promise<number> =>
  invoke<number>("clip_apply_retention");

/** Authorizes a directory and returns the whole list. */
export const fileRootsAdd = (root: string): Promise<string[]> =>
  invoke<string[]>("file_roots_add_canonical", { root });

/** The directories the user authorized. */
export const fileRootsList = (): Promise<string[]> =>
  invoke<string[]>("file_roots_list");

/** Withdraws the authorization of a directory. */
export const fileRootsRemove = (root: string): Promise<string[]> =>
  invoke<string[]>("file_roots_remove", { root });

/** Opens a native folder picker dialog and returns the selected path, if any. */
export const fileRootsPick = (): Promise<string | null> =>
  invoke<string | null>("file_roots_pick");

/** Opens an authorized file using the system default application. */
export const fileOpen = (path: string): Promise<void> =>
  invoke<void>("file_open", { path });

/** Reveals an authorized file in Finder or File Explorer. */
export const fileReveal = (path: string): Promise<void> =>
  invoke<void>("file_reveal", { path });

/** Loads a bounded data URL preview for a local image file. */
export const filePreviewImage = (path: string): Promise<string | null> =>
  invoke<string | null>("file_preview_image", { path });

export interface FileTextPreview {
  content: string;
  truncated: boolean;
}

export const filePreviewText = (path: string): Promise<FileTextPreview | null> =>
  invoke<FileTextPreview | null>("file_preview_text", { path });

/** Extracts the readable text of a zipped document (docx, xlsx, pptx, epub). */
export const filePreviewDocument = (path: string): Promise<FileTextPreview | null> =>
  invoke<FileTextPreview | null>("file_preview_document", { path });

/**
 * Returns a cached JPEG data URL of the video's cover frame. `null` lets the
 * video element paint its own first frame instead.
 */
export const fileVideoPoster = (path: string): Promise<string | null> =>
  invoke<string | null>("file_video_poster", { path });

/** The private URI scheme that streams authorized video, audio and PDF files. */
export const FILE_MEDIA_PROTOCOL = "flickdash-media";

/**
 * Builds the URL the media elements load. In the webview Tauri owns the
 * platform spelling (`scheme://` on macOS, `http://scheme.localhost/` on
 * Windows); outside Tauri the macOS form keeps server-side tests deterministic.
 */
export function fileMediaUrl(path: string): string {
  const internals =
    typeof window === "undefined"
      ? undefined
      : (
          window as unknown as {
            __TAURI_INTERNALS__?: {
              convertFileSrc?: (filePath: string, protocol: string) => string;
            };
          }
        ).__TAURI_INTERNALS__;
  if (internals && typeof internals.convertFileSrc === "function") {
    return internals.convertFileSrc(path, FILE_MEDIA_PROTOCOL);
  }
  return `${FILE_MEDIA_PROTOCOL}://localhost/${encodeURIComponent(path)}`;
}

/** Opens (or focuses) the standalone preview window for a file. */
export const previewOpen = (path: string, name?: string): Promise<void> =>
  invoke<void>("preview_open", { path, name: name ?? null });

/** Closes the standalone preview window. */
export const previewClose = (): Promise<void> => invoke<void>("preview_close");

/**
 * Runs one capture through the privacy engine without touching the real
 * clipboard.
 *
 * The answer says whether the content was kept or dropped and why, so the
 * policy can be checked without capturing anything of the user.
 */
export const clipAdmitSimulated = (
  processName: string,
  bundleId?: string,
): Promise<unknown> =>
  invoke("clip_admit_simulated", {
    source: { process_name: processName, bundle_id: bundleId ?? null },
  });

/**
 * Applies synthetic file changes to the index.
 *
 * Only the paths below an authorized directory are accepted; everything
 * else is dropped before it reaches the index.
 */
export const fileApplyChangesSimulated = (changes: unknown[]): Promise<number> =>
  invoke<number>("file_apply_changes_simulated", { changes });

/**
 * Reads and classifies a Raycast export file without writing anything.
 *
 * The passphrase travels as a plain argument and is dropped by the backend as
 * soon as the call returns: it is never stored, never logged and never part of
 * an answer. An encrypted archive is refused with the same reason whether the
 * passphrase is right or not.
 */
export const raycastImportPickFile = () =>
  invoke<string | null>("raycast_import_pick_file");

export const raycastImportPreview = (path: string, passphrase?: string) =>
  invoke<ImportPreview>("raycast_import_preview", { path, passphrase: passphrase ?? null });

/** Writes the categories the user ticked, and reports what happened. */
export const raycastImportCommit = (
  path: string,
  previewId: string,
  categories: ImportCategory[],
  policy: ConflictPolicy,
  passphrase?: string,
) =>
  invoke<ImportReport>("raycast_import_commit", {
    path,
    previewId,
    passphrase: passphrase ?? null,
    categories,
    policy,
  });

/** Reads back the report of one run of this session, or null when it is gone. */
export const raycastImportReport = (id: string) =>
  invoke<ImportReport | null>("raycast_import_report", { id });
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

import type {
  Activation,
  AliasView,
  Diagnostics,
  HistoryView,
  HotkeyStatus,
  LinkView,
  Material,
  MaterialStatus,
  SearchResult,
  TargetView,
} from "./types";

export const search = (query: string): Promise<SearchResult[]> =>
  invoke<SearchResult[]>("search", { query });

export const commandsList = (): Promise<SearchResult[]> =>
  invoke<SearchResult[]>("commands_list");

export interface CommandDetails {
  id: string;
  kind: string;
  title: string;
  path: string | null;
  bundleId: string | null;
  target: string | null;
  action: string | null;
  extension: string | null;
  command: string | null;
  uninstallId: string | null;
  isRunning: boolean;
}

export const commandDetails = (id: string): Promise<CommandDetails | null> =>
  invoke<CommandDetails | null>("command_details", { id });

export type AppControlAction = "hide" | "quit" | "forceQuit" | "restart";

export const appControl = (id: string, action: AppControlAction): Promise<void> =>
  invoke<void>("app_control", { id, action });

/**
 * Runs a command. The query that produced the result travels with it, so
 * the backend decides whether the search belongs in the history.
 */
export const systemConfirmReply = (ticket: number, confirmed: boolean) =>
  invoke<void>("system_confirm_reply", { ticket, confirmed });

export const activate = (commandId: string, query?: string): Promise<Activation> =>
  invoke<Activation>("activate", { commandId, query: query ?? null });

export const hideWindow = (): Promise<void> => invoke<void>("hide");

/**
 * Tells the native side that a focus loss must not dismiss the panel.
 *
 * The launcher normally hides itself when the user moves to another app.
 * That is wrong while the panel is in use: a path that has to be copied
 * from the clipboard app, or a screenshot taken with a global shortcut
 * that takes the keyboard focus away.
 */
export const setKeepAlive = (enabled: boolean): Promise<void> =>
  invoke<void>("set_keep_alive", { enabled });

/** Starts dragging the launcher panel with native dashed center-alignment guides. */
export const panelStartDrag = (): Promise<void> =>
  invoke<void>("panel_start_drag");

export const rescan = (): Promise<number> => invoke<number>("rescan");

export const diagnostics = (): Promise<Diagnostics> => invoke<Diagnostics>("diagnostics");

export const commandIcon = (id: string): Promise<string | null> =>
  invoke<string | null>("command_icon", { id });

/**
 * The icon of a web host as a data URL, or null when the host has no icon.
 * The backend caches the icon on disk, so only the first request downloads.
 */
export const faviconFetch = (host: string): Promise<string | null> =>
  invoke<string | null>("favicon_fetch", { host });

export const reportReady = (generation: number, ready = true): Promise<number | null> =>
  invoke<number | null>("report_ready", { generation, ready });

/**
 * The show number while the panel is visible, or null when it is hidden.
 * A show that happens before the event listeners are installed is recovered
 * with this query.
 */
export const shownGeneration = (): Promise<number | null> =>
  invoke<number | null>("shown_generation");

export const aliasList = (): Promise<AliasView[]> => invoke<AliasView[]>("alias_list");

export const aliasResolve = (target: string): Promise<TargetView | null> =>
  invoke<TargetView | null>("alias_resolve", { target });

/**
 * Applies an alias edit. The command id was confirmed in the interface
 * before, so the alias is never attached to a command that only looked
 * similar. The write happens in one transaction.
 */
export const aliasApply = (
  alias: string,
  commandId: string,
  previousCommandId?: string,
  previousAlias?: string,
): Promise<AliasView> =>
  invoke<AliasView>("alias_apply", {
    alias,
    commandId,
    previousCommandId: previousCommandId ?? null,
    previousAlias: previousAlias ?? null,
  });

export const aliasRemove = (commandId: string, alias: string): Promise<boolean> =>
  invoke<boolean>("alias_remove", { commandId, alias });

export const linkList = (): Promise<LinkView[]> => invoke<LinkView[]>("link_list");

export const linkAdd = (title: string, target: string): Promise<LinkView> =>
  invoke<LinkView>("link_add", { title, target });

export const linkUpdate = (id: string, title: string, target: string): Promise<LinkView> =>
  invoke<LinkView>("link_update", { id, title, target });

export const linkRemove = (id: string): Promise<boolean> => invoke<boolean>("link_remove", { id });

export const historyList = (limit?: number): Promise<HistoryView[]> =>
  invoke<HistoryView[]>("history_list", { limit: limit ?? null });

export const historyClear = (): Promise<void> => invoke<void>("history_clear");

export const historyRemove = (query: string): Promise<boolean> =>
  invoke<boolean>("history_remove", { query });

export const settingsGet = (key: string): Promise<string | null> =>
  invoke<string | null>("settings_get", { key });

export const settingsSet = (key: string, value: string): Promise<void> =>
  invoke<void>("settings_set", { key, value });

export const settingsOpen = (
  section?: string | null,
  extensionId?: string | null,
): Promise<void> =>
  invoke<void>("settings_open", {
    section: section ?? null,
    extensionId: extensionId ?? null,
  });

export const settingsClose = (): Promise<void> => invoke<void>("settings_close");

export const settingsRevealDir = (target: "plugins" | "data"): Promise<void> =>
  invoke<void>("settings_reveal_dir", { target });

/**
 * Hands the tray menu titles to the backend.
 *
 * The tray is drawn by the operating system and cannot read the dictionary
 * itself, so the panel pushes the translated titles.
 */
export const traySetTitles = (titles: Record<string, string>): Promise<void> =>
  invoke<void>("tray_set_titles", { titles });

export const hotkeySet = (spec: string): Promise<string> => invoke<string>("hotkey_set", { spec });

export const hotkeyGet = (): Promise<string> => invoke<string>("hotkey_get");

export const hotkeyStatus = (): Promise<HotkeyStatus> =>
  invoke<HotkeyStatus>("hotkey_status");

export const panelMaterial = (): Promise<MaterialStatus> =>
  invoke<MaterialStatus>("panel_material");

export const panelMaterialSet = (
  material: Material,
  solidColor?: string,
): Promise<MaterialStatus> =>
  invoke<MaterialStatus>("panel_material_set", {
    material,
    solidColor: solidColor ?? null,
  });

/**
 * Applies a material without storing it. The stored choice of the user is
 * not touched.
 */
export const panelMaterialApply = (
  material: Material,
  solidColor?: string,
): Promise<MaterialStatus> =>
  invoke<MaterialStatus>("panel_material_apply", {
    material,
    solidColor: solidColor ?? null,
  });

export const pluginDispatch = (
  sessionId: string,
  handlerId: string,
  args: unknown[],
): Promise<void> => invoke<void>("plugin_dispatch", { sessionId, handlerId, args });

export const pluginPop = (sessionId: string): Promise<void> =>
  invoke<void>("plugin_pop", { sessionId });

export const pluginStop = (sessionId: string): Promise<void> =>
  invoke<void>("plugin_stop", { sessionId });

export const pluginConfirmReply = (
  sessionId: string,
  callId: number,
  confirmed: boolean,
): Promise<void> =>
  invoke<void>("plugin_confirm_reply", { sessionId, callId, confirmed });

export interface StoreConfig {
  defaultRegistryUrl: string;
  allowedHosts: string[];
}

export interface StoreCommandInfo {
  name: string;
  title: string;
  mode: string;
  entry: string;
}

export interface StoreExtensionInfo {
  id: string;
  name: string;
  version: string;
  description: string;
  author: string;
  platforms: string[];
  categories: string[];
  license: string;
  archiveUrl: string;
  sha256: string;
  sizeBytes: number;
  sdk?: string | null;
  permissions?: string[] | null;
  network?: string[] | null;
  yanked?: boolean;
  commands: StoreCommandInfo[];
}

export interface StoreExtensionView {
  extension: StoreExtensionInfo;
  status: "not_installed" | "installed" | "update_available";
  installedVersion: string | null;
  installedPermissions?: string[] | null;
  installedNetwork?: string[] | null;
}

export const storeGetConfig = (): Promise<StoreConfig> =>
  invoke<StoreConfig>("store_get_config");

export const storeFetchRegistry = (url: string): Promise<string> =>
  invoke<string>("store_fetch_registry", { url });

export const storeSearchExtensions = (
  registryJson: string,
  query?: string,
  category?: string,
  platform?: string,
): Promise<StoreExtensionView[]> =>
  invoke<StoreExtensionView[]>("store_search_extensions", {
    registryJson,
    query: query ?? null,
    category: category ?? null,
    platform: platform ?? null,
  });

function installRequest(entry: StoreExtensionView, registryJson: string) {
  const { id, version, sha256 } = entry.extension;
  return { registryJson, id, version, sha256, installedVersion: entry.installedVersion ?? null };
}

export const storeVerifyAndInstallLocal = (
  entry: StoreExtensionView, registryJson: string, archiveBytes: number[],
): Promise<string> =>
  invoke<string>("store_verify_and_install_local", {
    request: installRequest(entry, registryJson), archiveBytes,
  });

export const storeUninstallExtension = (id: string): Promise<void> =>
  invoke<void>("store_uninstall_extension", { id });

export const storeInstallRemote = (entry: StoreExtensionView, registryJson: string): Promise<string> =>
  invoke<string>("store_install_remote", { request: installRequest(entry, registryJson) });

/** Lists registered window layout commands and their i18n keys. */
export const windowLayoutCommands = (): Promise<
  Array<{ id: string; titleKey: string; descriptionKey: string }>
> => invoke("window_layout_commands");

/** Lists available displays in logical points for layout preview. */
export const windowLayoutScreens = (): Promise<
  Array<{
    id: number;
    name: string;
    frame: { x: number; y: number; width: number; height: number };
    workArea: { x: number; y: number; width: number; height: number };
    scaleFactor: number;
    isPrimary: boolean;
  }>
> => invoke("window_layout_screens");

/** Plans or applies a window layout command. */
export const windowLayoutApply = (params: {
  commandId: string;
  currentRect: { x: number; y: number; width: number; height: number };
  previousRect?: { x: number; y: number; width: number; height: number } | null;
  screens: Array<{
    id: number;
    frame: { x: number; y: number; width: number; height: number };
    work_area: { x: number; y: number; width: number; height: number };
    scale_factor: number;
    is_primary: boolean;
  }>;
  insets?: { left: number; top: number; right: number; bottom: number } | null;
  dryRun?: boolean;
}): Promise<{
  applied: boolean;
  dryRun: boolean;
  x: number;
  y: number;
  width: number;
  height: number;
}> => invoke("window_layout_apply", params);

/** Opens the OS accessibility permission settings page (macOS). */
export const windowOpenAccessibilitySettings = (): Promise<void> =>
  invoke("window_open_accessibility_settings");

/** Reads whether Flickdash is configured to start when the user logs in. */
export const autostartStatus = (): Promise<{ enabled: boolean }> =>
  invoke("autostart_status");

/** Enables or disables starting Flickdash when the user logs in. */
export const autostartSet = (enabled: boolean): Promise<{ enabled: boolean }> =>
  invoke("autostart_set", { enabled });

/** Reads every stored note ordered by pinned state and update time. */
export const notesList = (): Promise<Note[]> => invoke("notes_list");

/** Reads one stored note by id. */
export const noteGet = (id: string): Promise<Note | null> =>
  invoke("note_get", { id });

/** Creates a new note and returns the saved row. */
export const noteCreate = (content?: string): Promise<Note> =>
  invoke("note_create", { content: content ?? null });

/** Gets or creates the daily note for the given YYYY-MM-DD date. */
export const noteCreateDaily = (date?: string): Promise<Note> =>
  invoke("note_create_daily", { date: date ?? null });

/** Updates a note's body and recomputes its title. */
export const noteUpdate = (id: string, content: string): Promise<Note> =>
  invoke("note_update", { id, content });

/** Toggles whether a note is pinned to the top of the list. */
export const noteSetPinned = (id: string, pinned: boolean): Promise<Note> =>
  invoke("note_set_pinned", { id, pinned });

/** Deletes a note by id. */
export const noteDelete = (id: string): Promise<boolean> =>
  invoke("note_delete", { id });

/** Opens or focuses the floating Notes window for an optional note id. */
export const noteOpen = (noteId?: string): Promise<void> =>
  invoke("note_open", { noteId: noteId ?? null });

/** Closes the floating Notes window if open. */
export const noteClose = (): Promise<void> => invoke("note_close");

/** Resizes the main launcher panel height while keeping width fixed at 720. */
export const panelSetHeight = (height: number): Promise<void> =>
  invoke("panel_set_height", { height });

/** Lists favorited command IDs in user-defined sort order. */
export const favoritesList = (): Promise<string[]> => invoke("favorites_list");

/** Toggles whether a command is favorited and returns the updated ordered list. */
export const favoriteToggle = (id: string): Promise<string[]> =>
  invoke("favorite_toggle", { id });

/** Persists a new order for favorited command IDs and returns the saved list. */
export const favoritesReorder = (ids: string[]): Promise<string[]> =>
  invoke("favorites_reorder", { ids });

export const onEvent = <T>(
  name: string,
  handler: (payload: T) => void,
): Promise<UnlistenFn> =>
  listen<T>(name, (event) => handler(event.payload));

export interface AppleShortcutItem {
  name: string;
  folder: string | null;
}

export interface PowerToysStatus {
  supported: boolean;
  installed: boolean;
  installDir: string | null;
  hasSettingsCli: boolean;
  hasLightSwitchCli: boolean;
  hasAwakeCli: boolean;
  downloadUrl: string;
}

/** Checks whether the native macOS Shortcuts CLI is available. */
export const appleShortcutsAvailable = (): Promise<boolean> =>
  invoke("apple_shortcuts_available");

/** Lists Apple Shortcuts with optional folder metadata. */
export const appleShortcutsList = (): Promise<AppleShortcutItem[]> =>
  invoke("apple_shortcuts_list");

/** Runs an Apple Shortcut by exact name. */
export const appleShortcutsRun = (name: string): Promise<void> =>
  invoke("apple_shortcuts_run", { name });

/** Opens an Apple Shortcut in the Shortcuts app for inspection or editing. */
export const appleShortcutsView = (name: string): Promise<void> =>
  invoke("apple_shortcuts_view", { name });

/** Detects Microsoft PowerToys CLI availability on Windows. */
export const powertoysStatus = (): Promise<PowerToysStatus> =>
  invoke("powertoys_status");

/** Reads PowerToys modules metadata JSON from PowerToys.Settings.CLI. */
export const powertoysModules = (): Promise<string> =>
  invoke("powertoys_modules");

/** Enables or disables a PowerToys module by id. */
export const powertoysSetModuleEnabled = (
  moduleId: string,
  enabled: boolean,
): Promise<void> => invoke("powertoys_set_module_enabled", { moduleId, enabled });

/** Reads Light Switch status JSON from PowerToys.LightSwitch.CLI. */
export const powertoysLightSwitchStatus = (): Promise<string> =>
  invoke("powertoys_light_switch_status");

/** Toggles Light Switch theme immediately. */
export const powertoysLightSwitchToggle = (): Promise<void> =>
  invoke("powertoys_light_switch_toggle");

/** Updates the Light Switch schedule mode. */
export const powertoysLightSwitchSetMode = (mode: string): Promise<void> =>
  invoke("powertoys_light_switch_set_mode", { mode });

/** One open browser tab returned by the local browser bridge. */
export interface BrowserTabMatch {
  hostId: string;
  browser: string;
  id: number;
  windowId: number;
  title: string;
  url: string;
  domain: string;
  active: boolean;
  faviconUrl: string | null;
}

/** One currently connected browser session. */
export interface PairedBrowser {
  id: string;
  browser: string;
  version: string | null;
  profile: string | null;
}

/** Detected browser family and native messaging host installation status. */
export interface BrowserHostStatus {
  browser: string;
  displayName: string;
  installed: boolean;
  hostInstalled: boolean;
  extensionProfiles: string[];
  forgotten: boolean;
  nickname: string | null;
}

/** Aggregate status of the local browser bridge. */
export interface BrowserStatus {
  connected: boolean;
  paired: PairedBrowser[];
  browsers: BrowserHostStatus[];
  blockedSites: string[];
  extensionId: string;
}

export const browserStatus = (): Promise<BrowserStatus> =>
  invoke<BrowserStatus>("browser_status");

export const browserTabsSearch = (
  query: string,
  refresh = false,
  limit?: number,
): Promise<BrowserTabMatch[]> =>
  invoke<BrowserTabMatch[]>(
    "browser_tabs_search",
    limit === undefined ? { query, refresh } : { query, refresh, limit },
  );

export const browserTabActivate = (
  hostId: string,
  tabId: number,
): Promise<void> => invoke<void>("browser_tab_activate", { hostId, tabId });

export const browserTabClose = (
  hostId: string,
  tabId: number,
): Promise<void> => invoke<void>("browser_tab_close", { hostId, tabId });

export const browserHostInstall = (browser: string): Promise<string[]> =>
  invoke<string[]>("browser_host_install", { browser });

export const browserHostUninstall = (browser: string): Promise<boolean> =>
  invoke<boolean>("browser_host_uninstall", { browser });

export const browserForget = (browser: string): Promise<string[]> =>
  invoke<string[]>("browser_forget", { browser });

export const browserAllow = (browser: string): Promise<string[]> =>
  invoke<string[]>("browser_allow", { browser });

export const browserSetNickname = (
  browser: string,
  nickname: string,
): Promise<void> => invoke<void>("browser_set_nickname", { browser, nickname });

export const browserSetBlockedSites = (sites: string[]): Promise<string[]> =>
  invoke<string[]>("browser_set_blocked_sites", { sites });
