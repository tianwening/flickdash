//! The controller of the launcher panel.
//!
//! Everything that is not a view lives here: the search, the session of a
//! plugin, the window events and the keyboard handling. The views receive
//! the state and the actions through properties, so a different view can be
//! used without touching the logic.

import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { RefObject } from "react";

import { errorMessage, t, translateText } from "../i18n/i18n";
import { parseCalculatorAnswer } from "../lib/calculatorDisplay";
import {
  CALC_HISTORY_ID_PREFIX,
  clearCalcHistory,
  mergeCalcHistoryResults,
  recordCalcHistory,
  removeCalcHistory,
} from "../lib/calculatorHistory";
import {
  applySkinTone,
  buildEmojiSections,
  flattenEmojiSections,
  moveEmojiGridSelection,
  recordRecentEmoji,
  togglePinnedEmoji,
  type EmojiEntry,
  type EmojiFilterId,
  type EmojiPrimaryAction,
  type EmojiSection,
  type EmojiSkinTone,
} from "../lib/emojiLogic";
import {
  appleShortcutFolders,
  filterAppleShortcuts,
  parseLightSwitchStatus,
  parsePowerToysModules,
  type PowerToysLightSwitchMode,
  type PowerToysLightSwitchStatus,
  type PowerToysModuleEntry,
} from "../lib/integrationsLogic";
import {
  fallbackSubviewForId,
  isFallbackResult,
  directUrlForResult,
  withFallbackResults,
} from "../lib/fallbackCommands";
import {
  groupProcesses,
  processMatchesQuery,
  sortProcessGroups,
  type ProcessGroup,
  type ProcessSort,
} from "../lib/processSort";
import {
  activate,
  systemConfirmReply,
  bookmarkOpen,
  bookmarksSearch,
  browserTabActivate,
  browserTabClose,
  browserTabsSearch,
  type BrowserTabMatch,
  clipHistory,
  clipRestoreAndPaste,
  clipWrite,
  clipWriteAndPaste,
  clipWriteAndPasteIfFocused,
  commandIcon,
  diagnostics,
  favoritesList,
  favoritesReorder,
  favoriteToggle,
  fileOpen,
  fileReveal,
  fileSearch,
  historyList,
  hideWindow,
  onEvent,
  panelMaterial,
  panelMaterialApply,
  panelMaterialSet,
  noteCreate,
  noteCreateDaily,
  noteDelete,
  noteOpen,
  noteSetPinned,
  notesList,
  appleShortcutsList,
  appleShortcutsRun,
  appleShortcutsView,
  powertoysLightSwitchSetMode,
  powertoysLightSwitchStatus,
  powertoysLightSwitchToggle,
  powertoysModules,
  powertoysSetModuleEnabled,
  powertoysStatus,
  type AppleShortcutItem,
  type PowerToysStatus,
  packagesAction,
  packagesCancel,
  packagesDismissTask,
  packagesSnapshot,
  packagesStart,
  packagesTasks,
  type PackageNotifyTemplates,
  type PackageProvider,
  type PackageRow,
  type PackageTask,
  pluginDispatch,
  pluginPop,
  pluginStop,
  pluginConfirmReply,
  processList,
  type ProcessRow,
  reportReady,
  search,
  setKeepAlive,
  settingsGet,
  settingsSet,
  settingsOpen,
  shownGeneration,
  snippetExpand,
  snippetList,
  systemMetrics,
  type SystemMetrics,
  uninstallList,
  type UninstallRow,
  windowLayoutApply,
  windowLayoutScreens,
  toolsStatus,
} from "../ipc";
import {
  activeScreen,
  collectItems,
  filtersLocally,
  handlerOf,
  matchesFilter,
  navigationDepth,
  primaryAction,
  rootComponent,
  searchHandler,
  textProp,
} from "../plugin/pluginTree";
import {
  keyAction,
  nextIndex,
  resolveEmptyBackspaceAction,
  resolveEscapeAction,
} from "../launcher/keyboard";
import { isTextEntryElement, shouldKeepAlive } from "../launcher/keepAlive";
import { applyQuickLinkPlaceholder, isParameterizedQuickLink } from "../lib/quicklink";
import { fileResults, reorderVisible } from "../launcher/home";
import {
  DESKTOP_SEARCH_VIEWS,
  isDesktopSearchMode,
  WINDOW_SCOPE_ALL,
  type DesktopSearchMode,
} from "../launcher/desktopSearch";
import { useDesktopSearch } from "./useDesktopSearch";
import { caretOffset, exactSnippetTrigger, mergeSnippetResults } from "../lib/snippetSearch";
import {
  cancelProbe,
  startProbe,
  stepProbe,
  type InputFacts,
  type ReadyProbeState,
} from "../launcher/ready";
import {
  acceptPluginRender,
  createIconEpoch,
  createOutbox,
  createSearchSequence,
  landSearchResponse,
  nextShownGeneration,
  panelVisible,
  type SearchResponse,
} from "../launcher/searchGuards";
import {
  createActivationGuard,
  resolvePluginActivation,
  resolvePointerActivation,
  resolveRootActivation,
  type ActivationVia,
} from "../launcher/selection";
import {
  DEFAULT_EMOJI_PRIMARY_ACTION,
  DEFAULT_EMOJI_SKIN_TONE,
  DEFAULT_ESCAPE_BEHAVIOR,
  EMOJI_PINNED_SETTING,
  EMOJI_PRIMARY_ACTION_SETTING,
  EMOJI_RECENT_SETTING,
  EMOJI_SKIN_TONE_SETTING,
  ESCAPE_BEHAVIOR_SETTING,
  HISTORY_SETTING,
  MATERIAL_SETTING,
  THEME_SETTING,
  parseEmojiList,
  parseEmojiPrimaryAction,
  parseEmojiSkinTone,
  parseEscapeBehavior,
  resolveTheme,
  type EscapeBehavior,
  type Material,
  type Theme,
} from "../settings/settings";
import {
  DARK_THEME_SETTING,
  LIGHT_THEME_SETTING,
  applyThemePreset,
  parseDarkThemePreset,
  parseLightThemePreset,
  themeBackgroundColor,
  type DarkThemePreset,
  type LightThemePreset,
} from "../settings/themes";
import {
  clampSelection as clampClipSelection,
  clipRows,
  type ClipboardTypeFilter,
} from "../lib/clipboardLogic";
import {
  acceptFileRows,
  FILE_PAGE_SIZE,
  isStalePage,
} from "../lib/filePaging";
import {
  activation as fileActivation,
  isDirectPathQuery,
  partitionRows,
  recentFileFilter,
  type FileKindFilter,
  type FileRow,
} from "../lib/fileSearchLogic";
import {
  clampSelection as clampSnippetSelection,
  snippetRows,
} from "../lib/snippetsLogic";
import {
  filterLayoutPresets,
  layoutPresets,
  type DisplayScreen,
  type LayoutGroupFilter,
  type LayoutPreset,
} from "../lib/windowLayout";
import {
  bookmarkBrowsers,
  filterBookmarksByBrowser,
  type BookmarkMatchItem,
} from "../lib/bookmarks";
import { noteRows, todayLocalDate, type NoteFilter } from "../lib/notes";
import { requestPluginPreferences } from "../plugin/pluginPreferencesTarget";
import { acceptRows, isSubview, subviewKeyAction, type Subview } from "../launcher/subviews";
import { useLauncherToasts, type Toast } from "./useLauncherToasts";
import { presentSystemConfirmation, type SystemConfirmation } from "../launcher/systemConfirmation";
import { useSystemActions } from "./useSystemActions";
import type { ToastStyle } from "../launcher/toasts";
export type { Toast } from "./useLauncherToasts";
import type {
  Clip,
  ClipAction,
  HistoryView,
  MaterialStatus,
  RenderPayload,
  RenderTree,
  SearchResult,
  SessionPayload,
  Snippet,
  ToolStatus,
  ToastPayload,
  ConfirmRequest,
} from "../types";

export type LauncherMode = "root" | "plugin" | "settings" | Subview;

/**
 * The part of a key event the panel needs.
 *
 * The keys are read from the window, so the event can be the native one.
 * The synthetic event of React carries the same information, and both are
 * accepted here.
 */
export interface PanelKeyEvent {
  key: string;
  metaKey: boolean;
  ctrlKey: boolean;
  altKey?: boolean;
  shiftKey?: boolean;
  target?: EventTarget | null;
  preventDefault: () => void;
  keyCode?: number;
  repeat?: boolean;
  /** Set while an input method editor is choosing a candidate. */
  isComposing?: boolean;
  nativeEvent?: { isComposing?: boolean };
}

/** True while an input method editor owns the key. */
export function isComposingEvent(event: PanelKeyEvent): boolean {
  return Boolean(
    event.nativeEvent?.isComposing || event.isComposing || event.keyCode === 229,
  );
}

/** The pages of the settings view. */
export type SettingsSection =
  | "general"
  | "commands"
  | "extensions"
  | "clipboard"
  | "emoji"
  | "apple-shortcuts"
  | "powertoys"
  | "files"
  | "privacy"
  | "advanced"
  | "about"
  | "hotkey"
  | "aliases"
  | "links"
  | "history"
  | "store"
  | "import";

interface ShownPayload {
  generation: number;
  inputFocused?: boolean;
  previousAppName?: string | null;
}

interface InputFocusPayload {
  generation: number;
  focused: boolean;
}

/** The readiness probe of the show that is on screen. */
interface ReadyProbe {
  /** Gives the probe up and reports it as not ready. */
  cancel: () => void;
}

export interface LauncherController {
  mode: LauncherMode;
  query: string;
  results: SearchResult[];
  resultsQuery: string;
  navigation: number;
  continueFiles?: () => void;
  openFileSearch: (path: string) => void;
  desktopSearch: ReturnType<typeof useDesktopSearch>;
  openDesktopSearch: (mode: DesktopSearchMode) => void;
  windowScope: string;
  setWindowScope: (value: string) => void;
  searching: boolean;
  searchError: string | undefined;
  retrySearch: () => void;
  stale: boolean;
  selected: number;
  rowCount: number;
  icons: Record<string, string>;
  items: ReturnType<typeof collectItems>;
  /** The root node of the plugin view. */
  pluginRoot: ReturnType<typeof rootComponent>;
  tree: RenderTree | null;
  /** Counts render trees: an action panel built on an older number is stale. */
  treeGeneration: number;
  sessionId: string | null;
  toasts: Toast[];
  hasFocusedInput: boolean;
  previousAppName: string | null;
  confirmRequest: ConfirmRequest | null;
  replyConfirm: (confirmed: boolean) => void;
  /** A confirmation asked for by the panel itself (not a plugin). */
  pendingConfirm: { request: ConfirmRequest; onConfirm: () => void } | null;
  replyPendingConfirm: (confirmed: boolean) => void;
  history: HistoryView[];
  historyEnabled: boolean;
  theme: Theme;
  /** The material the user asked for. */
  material: Material;
  /** The material that is really in effect. */
  materialEffective: Material;
  materialStatus: MaterialStatus | null;
  platform: string;
  status: string;
  /** The entries the clipboard page holds. The page filters them itself. */
  clipEntries: Clip[];
  /** The rows of the injected listing. The page filters them itself. */
  fileEntries: FileRow[];
  fileKindFilter: FileKindFilter;
  setFileKindFilter: (value: FileKindFilter) => void;
  fileHasMore: boolean;
  fileLoadingMore: boolean;
  fileTotal: number | null;
  fileLoadMoreError: string | null;
  loadMoreFiles: () => void;
  retryLoadMoreFiles: () => void;
  homeFilesHasMore: boolean;
  homeFilesLoadingMore: boolean;
  homeFilesError: string | null;
  loadMoreHomeFiles: () => void;
  retryLoadMoreHomeFiles: () => void;
  clipTypeFilter: ClipboardTypeFilter;
  setClipTypeFilter: (value: ClipboardTypeFilter) => void;
  /** The request the file page is waiting for, so a late answer is dropped. */
  fileRequestId: number;
  subviewBusy: boolean;
  subviewError: string | null;
  /** How many files are searchable (real index or injected listing). */
  subviewIndexed: number;
  fileAuthorizedRoots?: number;
  fileTruncated?: boolean;
  /** True when the clipboard runs in memory mode and a history exists. */
  subviewMemory: boolean;
  /** Enter on the clipboard page: back into the in-memory clipboard. */
  restoreClipAt: (index: number) => Promise<void>;
  pinClip: (clip: Clip) => void;
  removeClip: (clip: Clip) => void;
  clearUnpinnedClips: () => void;
  /** Enter on the file page: show the path of the row. A file is never opened. */
  previewFileAt: (index: number) => void;
  /** Open the visible file at `index` with the system default app. */
  openFileAt: (index: number) => void;
  snippetEntries: Snippet[];
  noteEntries: import("../types").Note[];
  noteVisible: import("../types").Note[];
  noteFilter: NoteFilter;
  setNoteFilter: (filter: NoteFilter) => void;
  openNoteAt: (id?: string) => void;
  createNote: () => void;
  createDailyNote: () => void;
  togglePinNote: (id: string, pinned: boolean) => void;
  deleteNote: (id: string) => void;
  bookmarkEntries: BookmarkMatchItem[];
  bookmarkBrowserFilter: string;
  setBookmarkBrowserFilter: (browser: string) => void;
  bookmarkBrowserOptions: string[];
  browserTabEntries: BrowserTabMatch[];
  activateBrowserTab: (tab: BrowserTabMatch) => void;
  closeBrowserTab: (tab: BrowserTabMatch) => void;
  emojiSections: EmojiSection[];
  emojiEntries: EmojiEntry[];
  emojiLoading: boolean;
  emojiFilter: EmojiFilterId;
  setEmojiFilter: (filter: EmojiFilterId) => void;
  emojiSkinTone: EmojiSkinTone;
  setEmojiSkinTone: (tone: EmojiSkinTone) => void;
  emojiPrimaryAction: EmojiPrimaryAction;
  emojiPinned: string[];
  activateEmojiAt: (entry: EmojiEntry) => void;
  pasteEmojiAt: (entry: EmojiEntry) => void;
  copyEmojiAt: (entry: EmojiEntry) => void;
  togglePinEmoji: (entry: EmojiEntry) => void;
  appleShortcutEntries: AppleShortcutItem[];
  appleShortcutFolderOptions: string[];
  appleShortcutFilter: string;
  setAppleShortcutFilter: (folder: string) => void;
  runAppleShortcut: (name: string) => void;
  viewAppleShortcut: (name: string) => void;
  powerToysStatus: PowerToysStatus | null;
  powerToysLightSwitch: PowerToysLightSwitchStatus;
  powerToysModules: PowerToysModuleEntry[];
  powerToysBusyId: string | null;
  refreshPowerToys: () => void;
  openPowerToysDownload: (url: string) => void;
  togglePowerToysLightSwitch: () => void;
  setPowerToysLightSwitchMode: (mode: PowerToysLightSwitchMode) => void;
  togglePowerToysModule: (moduleId: string, enabled: boolean) => void;
  processGroups: ProcessGroup[];
  processSort: ProcessSort;
  setProcessSort: (value: ProcessSort) => void;
  killProcessAt: (entry: ProcessGroup, force: boolean) => void;
  /** Asks first, then re-checks the process identity before ending it. */
  requestKillProcess: (entry: ProcessGroup, force: boolean) => void;
  /** What the machine uses right now. It is only read while a page asks for it. */
  metrics: SystemMetrics | null;
  /** The reason the last reading failed, if it failed. */
  metricsError: string | null;
  /** The applications that can be uninstalled. */
  uninstallEntries: UninstallRow[];
  uninstallAppAt: (entry: UninstallRow) => void;
  uninstallAppById: (id: string, name: string) => void;
  /** Asks first, then re-checks the row before uninstalling. */
  requestUninstallApp: (entry: UninstallRow) => void;
  /** The packages of the machine, and the managers that own them. */
  packageEntries: PackageRow[];
  /** Unfiltered cached package snapshot for cross-view actions (e.g. root app upgrade). */
  allPackageRows: PackageRow[];
  favoriteIds: string[];
  toggleFavorite: (id: string, currentlyFavorite: boolean) => void;
  reorderFavorites: (orderedIds: string[]) => void;
  packageProviders: PackageProvider[];
  packageCleanupBytes: number;
  /** Active and recent background package upgrade tasks. */
  packageTasks: PackageTask[];
  /** Reads the package managers again. */
  refreshPackages: () => void;
  /** Opens the packages subview with an optional initial query. */
  openPackagesView: (initialQuery?: string) => void;
  /** The provider the packages page shows, `all` or `duplicate`. */
  packageFilter: string;
  setPackageFilter: (value: string) => void;
  /** Upgrades one package in the background. */
  upgradePackageAt: (entry: PackageRow) => void;
  /** Opens a terminal window that upgrades one package as a fallback. */
  upgradePackageInTerminal: (entry: PackageRow) => void;
  /** Upgrades everything of one manager in the background. */
  upgradeAllPackages: (provider: string) => void;
  /** Cancels a queued or running background package task. */
  cancelPackageTask: (taskId: number) => void;
  /** Dismisses a completed/failed/cancelled package task banner. */
  dismissPackageTask: (taskId: number) => void;
  /** Opens a terminal window that checks the health of one manager. */
  diagnosePackages: (provider: string) => void;
  layoutPreviewEnabled: boolean;
  layoutGroupFilter: LayoutGroupFilter;
  setLayoutGroupFilter: (group: LayoutGroupFilter) => void;
  layoutVisiblePresets: LayoutPreset[];
  layoutScreens: DisplayScreen[] | undefined;
  applyLayoutCommand: (commandId: string, options?: { dryRun?: boolean }) => void;
  previewLayoutCommand: (commandId: string) => void;
  applyLayoutRealCommand: (commandId: string) => void;
  layoutDrafts: Record<string, string>;
  setLayoutDraft: (commandId: string, shortcut: string) => void;
  expandSnippetAt: (index: number) => void;
  inputRef: RefObject<HTMLInputElement | null>;
  listRef: RefObject<HTMLDivElement | null>;
  quickLinkTarget: SearchResult | null;
  quickLinkArg: string;
  quickLinkInputRef: RefObject<HTMLInputElement | null>;
  setQuickLinkArg: (value: string) => void;
  /** Opens the quick link whose parameter input is active. */
  submitQuickLink: () => Promise<void>;
  activateQuickLink: (target: SearchResult) => void;
  cancelQuickLink: () => void;
  setQueryValue: (value: string) => void;
  setSelected: (index: number) => void;
  move: (delta: number) => void;
  removeCalcHistoryEntry: (expression: string) => void;
  clearCalcHistoryEntries: () => void;
  /**
   * Runs a result row. `via` says how the activation was asked for: the
   * keyboard has to wait for the results of the text that is in the input
   * field, a pointer press aims at a row the user can see.
   */
  runResult: (result: SearchResult, via?: ActivationVia) => Promise<void>;
  runPrimary: () => Promise<void>;
  escape: () => Promise<void>;
  navigateBack: () => Promise<void>;
  storeRowCount: number;
  registerStoreBridge: (count: number, runPrimary: (() => void) | null) => void;
  onKeyDown: (event: PanelKeyEvent) => void;
  onCompositionStart: () => void;
  onCompositionEnd: () => void;
  requestIcon: (results: SearchResult[]) => void;
  notify: (message: string, style?: ToastStyle) => void;
  pushToast: (payload: ToastPayload) => void;
  refreshHistory: () => Promise<void>;
  /** Which page of the settings is asked for. */
  settingsSection: SettingsSection;
  openSettings: (section?: SettingsSection, extensionId?: string) => void;
  closeSettings: () => void;
  changeTheme: (theme: Theme) => void;
  changeHistoryEnabled: (enabled: boolean) => void;
  changeMaterial: (material: Material) => void;
  focusInput: () => void;
  placeholder: string;
}

interface HomeFilesSession {
  sequence: number;
  query: string;
  cursor: string | null;
  revision: number | null;
  loading: boolean;
  retried: boolean;
}

export function useLauncher(): LauncherController {
  const [query, setQuery] = useState("");
  const [desktopVisit, setDesktopVisit] = useState(0);
  const [navigation, setNavigation] = useState(0);
  const [homeCursor, setHomeCursor] = useState<string | null>(null);
  const [snapshot, setSnapshot] = useState<{
    query: string; version: number; sequence: number; filesExpanded?: boolean;
    commands: SearchResult[]; files: SearchResult[]; error?: string;
  } | null>(null);
  const [historyVersion, setHistoryVersion] = useState(0);
  const [storeRowCount, setStoreRowCount] = useState(0);
  const storePrimaryRef = useRef<(() => void) | null>(null);
  const registerStoreBridge = useCallback(
    (count: number, runPrimaryFn: (() => void) | null) => {
      setStoreRowCount(count);
      storePrimaryRef.current = runPrimaryFn;
    },
    [],
  );
  // The snippets the panel knows about. They are loaded when the root view
  // is entered, so a keyword typed into the main search field can answer
  // with a snippet.
  const [snippetIndex, setSnippetIndex] = useState<Snippet[]>([]);
  const snippetIndexRef = useRef<Snippet[]>([]);
  // The snippet that was expanded into the search field, and the text the
  // expansion produced. The field holds the text, so the key that runs it
  // copies what the user sees — not the stored body.
  const inlineSnippet = useRef<{ keyword: string; name: string; text: string } | null>(null);
  const [searching, setSearching] = useState(false);
  const [indexVersion, setIndexVersion] = useState(0);
  const [favoriteIds, setFavoriteIds] = useState<string[]>([]);
  const [subviewSelected, setSubviewSelected] = useState(0);
  const [quickLinkTarget, setQuickLinkTarget] = useState<SearchResult | null>(null);
  const [quickLinkArg, setQuickLinkArg] = useState("");
  const [mode, setMode] = useState<LauncherMode>("root");
  const [sessionId, setSessionId] = useState<string | null>(null);
  const [tree, setTree] = useState<RenderTree | null>(null);
  // Counts render trees so an action panel can notice that the tree it was
  // built from is gone. It moves with `tree`, never on its own.
  const [treeGeneration, setTreeGeneration] = useState(0);
  const { toasts, pushToast, notify } = useLauncherToasts();
  const [hasFocusedInput, setHasFocusedInput] = useState(false);
  const [previousAppName, setPreviousAppName] = useState<string | null>(null);
  const [confirmRequest, setConfirmRequest] = useState<ConfirmRequest | null>(null);
  const confirmRef = useRef<ConfirmRequest | null>(null);
  // Confirmations asked for by the panel itself (ending a process, removing
  // an application). They are answered before anything is executed.
  const [pendingConfirm, setPendingConfirm] = useState<{
    request: ConfirmRequest;
    onConfirm: () => void;
  } | null>(null);
  const pendingConfirmRef = useRef<{
    onCancel?: () => void;
    request: ConfirmRequest;
    onConfirm: () => void;
  } | null>(null);
  const pendingConfirmTicket = useRef(0);
  const [history, setHistory] = useState<HistoryView[]>([]);
  const [historyEnabled, setHistoryEnabled] = useState(true);
  const [escapeBehavior, setEscapeBehavior] = useState<EscapeBehavior>(DEFAULT_ESCAPE_BEHAVIOR);
  const [theme, setTheme] = useState<Theme>("auto");
  const [lightThemePreset, setLightThemePreset] = useState<LightThemePreset>("default");
  const [darkThemePreset, setDarkThemePreset] = useState<DarkThemePreset>("default");
  const [material, setMaterial] = useState<Material>("glass");
  const [materialEffective, setMaterialEffective] = useState<Material>("solid");
  const [materialStatus, setMaterialStatus] = useState<MaterialStatus | null>(null);
  // The material is only applied after the backend reported which material
  // is in effect. Otherwise the first paint would use the wrong one.
  const [materialKnown, setMaterialKnown] = useState(false);
  const [resolvedTheme, setResolvedTheme] = useState<"light" | "dark">("light");
  const [platform, setPlatform] = useState("macos");
  // The page of the settings a command asked for. The settings view owns the
  // navigation once it is open; this only says where to land.
  const [settingsSection, setSettingsSection] = useState<SettingsSection>("general");
  // True while a text field of the panel holds the keyboard focus. The
  // native side hides the panel when it loses the focus, which is wrong
  // while the user is typing: a path has to be copied from another app, or
  // a screenshot is taken with a shortcut that steals the focus.
  const [textEntryFocused, setTextEntryFocused] = useState(false);
  const [icons, setIcons] = useState<Record<string, string>>({});
  const [composing, setComposing] = useState(false);
  const [status, setStatus] = useState("");
  // What a subview shows. The rows the keyboard walks are derived from the
  // raw answers, so a row can always be mapped back to the entry it came
  // from — a late answer that replaced the list must not be executable
  // through a selection that was made against the old one.
  const [clips, setClips] = useState<Clip[]>([]);
  const [clipTypeFilter, setClipTypeFilter] = useState<ClipboardTypeFilter>("all");
  const [fileEntries, setFileEntries] = useState<FileRow[]>([]);
  const [fileKindFilter, setFileKindFilter] = useState<FileKindFilter>("all");
  const [fileNextCursor, setFileNextCursor] = useState<string | null>(null);
  const [fileTotal, setFileTotal] = useState<number | null>(null);
  const [fileLoadingMore, setFileLoadingMore] = useState(false);
  const [fileLoadMoreError, setFileLoadMoreError] = useState<string | null>(null);
  const [fileReloadToken, setFileReloadToken] = useState(0);
  const [homeFilesHasMore, setHomeFilesHasMore] = useState(false);
  const [homeFilesLoadingMore, setHomeFilesLoadingMore] = useState(false);
  const [homeFilesError, setHomeFilesError] = useState<string | null>(null);
  const [snippets, setSnippets] = useState<Snippet[]>([]);
  const [noteEntries, setNoteEntries] = useState<import("../types").Note[]>([]);
  const [noteFilter, setNoteFilter] = useState<NoteFilter>("all");
  const [emojiFilter, setEmojiFilter] = useState<EmojiFilterId>("all");
  const [emojiSkinTone, setEmojiSkinTone] = useState<EmojiSkinTone>(DEFAULT_EMOJI_SKIN_TONE);
  const [emojiPrimaryAction, setEmojiPrimaryAction] = useState<EmojiPrimaryAction>(
    DEFAULT_EMOJI_PRIMARY_ACTION,
  );
  const [emojiPinned, setEmojiPinned] = useState<string[]>([]);
  const [emojiRecent, setEmojiRecent] = useState<string[]>([]);
  const [bookmarkEntries, setBookmarkEntries] = useState<BookmarkMatchItem[]>([]);
  const [bookmarkBrowserFilter, setBookmarkBrowserFilter] = useState<string>("all");
  const [browserTabEntries, setBrowserTabEntries] = useState<BrowserTabMatch[]>([]);
  const [processes, setProcesses] = useState<ProcessRow[]>([]);
  const [processSort, setProcessSort] = useState<ProcessSort>("cpu");
  const [metrics, setMetrics] = useState<SystemMetrics | null>(null);
  const [uninstallable, setUninstallable] = useState<UninstallRow[]>([]);
  const [packageRows, setPackageRows] = useState<PackageRow[]>([]);
  const [packageManagers, setPackageManagers] = useState<PackageProvider[]>([]);
  const [packageCleanup, setPackageCleanup] = useState(0);
  const [packageTasks, setPackageTasks] = useState<PackageTask[]>([]);
  // The provider the packages page shows. `all` shows every provider that
  // was read, `duplicate` only the packages another provider owns as well.
  const [packageFilter, setPackageFilter] = useState("all");
  const [appleShortcutsRaw, setAppleShortcutsRaw] = useState<AppleShortcutItem[]>([]);
  const [appleShortcutFilter, setAppleShortcutFilter] = useState("all");
  const [powerToysStatusState, setPowerToysStatusState] = useState<PowerToysStatus | null>(null);
  const [powerToysLightSwitchState, setPowerToysLightSwitchState] =
    useState<PowerToysLightSwitchStatus>({
      enabled: false,
      mode: "Off",
      currentTheme: null,
    });
  const [powerToysModulesState, setPowerToysModulesState] = useState<PowerToysModuleEntry[]>([]);
  const [powerToysBusyId, setPowerToysBusyId] = useState<string | null>(null);
  const [metricsError, setMetricsError] = useState<string | null>(null);
  const [layoutScreens, setLayoutScreens] = useState<DisplayScreen[] | undefined>(undefined);
  const [layoutGroupFilter, setLayoutGroupFilter] = useState<LayoutGroupFilter>("all");
  const [layoutDrafts, setLayoutDrafts] = useState<Record<string, string>>({});
  const [subviewBusy, setSubviewBusy] = useState(false);
  const [subviewError, setSubviewError] = useState<string | null>(null);
  const [tools, setTools] = useState<ToolStatus | null>(null);
  // The search of a subview is asked for once per keystroke and the answers
  // arrive in any order, so each one carries the number of the request that
  // produced it.
  const subviewRequest = useRef(0);
  // The newest file search that was asked for, and the newest one that was
  // allowed to land. An answer of an older request never replaces the rows.
  const subviewSearchId = useRef(0);
  const landedSearchId = useRef(0);
  // A keyboard action of a subview reads the selection that is on screen at
  // the moment the key lands, not the one a callback closed over.
  const selectedRef = useRef(0);
  // What the keyboard acts on. A clipboard action reads the row that is on
  // screen the moment the key lands, so these refs mirror the derived lists
  // instead of a value a callback closed over.
  const clipListRef = useRef<ReturnType<typeof clipRows>>([]);
  const fileVisibleRef = useRef<FileRow[]>([]);
  const fileSessionRef = useRef<{
    requestId: number;
    visit: number;
    query: string;
    filter: ReturnType<typeof recentFileFilter>;
  } | null>(null);
  const fileSessionKeyRef = useRef<string | null>(null);
  const fileNextCursorRef = useRef<string | null>(null);
  const fileRevisionRef = useRef<number | null>(null);
  const fileLoadingMoreRef = useRef(false);
  const fileLoadMoreErrorRef = useRef<string | null>(null);
  const fileSeenRef = useRef<Set<string>>(new Set());
  const fileStaleRetryRef = useRef(1);
  const homeFilesRef = useRef<HomeFilesSession | null>(null);
  const homeFilesRequestRef = useRef<(state: HomeFilesSession, append: boolean) => void>(
    () => {},
  );
  const homeFilesErrorRef = useRef<string | null>(null);
  const snippetListRef = useRef<ReturnType<typeof snippetRows>>([]);
  const inputRef = useRef<HTMLInputElement | null>(null);
  const quickLinkInputRef = useRef<HTMLInputElement | null>(null);
  const quickLinkTargetRef = useRef<SearchResult | null>(null);
  // The session that is on screen. A tree of an older session is ignored.
  const sessionIdRef = useRef<string | null>(null);
  const listRef = useRef<HTMLDivElement | null>(null);
  const hotkeyWarningShown = useRef(false);
  // Cancels the in-flight readiness probe for the current show when a new
  // show starts, so a stale focus listener or frame callback cannot report
  // against a later generation.
  const readyProbe = useRef<ReadyProbe | null>(null);
  // A second activation while one is running would open the same command
  // twice.
  const activationGuard = useRef(createActivationGuard()).current;
  // The answers of the backend are checked against what is true when they
  // arrive, not against what a callback closed over when it was created, so
  // these live in refs and not in state: a landing answer must not wait for
  // a repaint.
  //
  // The show the panel is in. Zero while it is hidden or before the first
  // show, and it is what decides whether an answer still belongs to the
  // panel that is on screen. Together with the request that produced the
  // results it is what an activation is checked against, so a snapshot that
  // survived a hide can never be executed.
  const generationRef = useRef(0);
  const resultsMetaRef = useRef({ sequence: 0, generation: 0 });
  const visibleRef = useRef(false);
  const modeRef = useRef<LauncherMode>("root");
  // False until a show or hide event arrived. A page that runs outside of
  // the window (or a show that was missed) still has to work.
  const visibleSignaled = useRef(false);
  const searchSequence = useRef(createSearchSequence()).current;
  const iconEpoch = useRef(createIconEpoch()).current;
  // The number of plugin trees that were put on screen. It is the token of
  // the activation guard inside a plugin session, so a repeat of the same
  // action is refused only while the same tree is up.
  const renderCount = useRef(0);
  // Sessions that were stopped when the panel was hidden. Their last tree is
  // retired output and must not paint a plugin view into the next show.
  const retiredSessions = useRef<string[]>([]);
  // The search of a plugin view is dispatched to its runtime and the answer
  // comes back as a render event, so there is no number to compare: two
  // dispatches that overtake each other would leave the older text on
  // screen. The outbox keeps one in flight and sends the latest value when
  // it settles.
  const pluginSearch = useRef(createOutbox<string>()).current;

  // The backend stops the session when the panel is hidden. A tree that
  // arrives after that belongs to a session nobody can dispatch to any more,
  // so it is retired instead of painted.
  const retireSession = useCallback((id: string) => {
    const retired = retiredSessions.current;
    if (!retired.includes(id)) {
      retired.push(id);
      // Only the few sessions of a panel life matter; keep the list short.
      if (retired.length > 16) retired.shift();
    }
  }, []);

  const clearQuickLink = useCallback(() => {
    quickLinkTargetRef.current = null;
    setQuickLinkTarget(null);
    setQuickLinkArg("");
  }, []);

  const activateQuickLink = useCallback((target: SearchResult) => {
    if (quickLinkTargetRef.current?.id === target.id) {
      quickLinkInputRef.current?.focus();
      return;
    }
    quickLinkTargetRef.current = target;
    setQuickLinkTarget(target);
    setQuickLinkArg("");
    quickLinkInputRef.current?.focus();
    requestAnimationFrame(() => {
      if (quickLinkTargetRef.current?.id === target.id) {
        quickLinkInputRef.current?.focus();
      }
    });
  }, []);

  const cancelQuickLink = useCallback(() => {
    clearQuickLink();
    inputRef.current?.focus();
    requestAnimationFrame(() => {
      if (!quickLinkTargetRef.current) {
        inputRef.current?.focus();
      }
    });
  }, [clearQuickLink]);

  // The mode is read back by the asynchronous paths, which have to know what
  // is on screen the moment an answer lands, not what was rendered last. One
  // writer keeps the ref and the state together.
  const applyMode = useCallback((next: LauncherMode) => {
    if (next !== "root") {
      setHomeCursor(null);
      setSnapshot(null);
      inlineSnippet.current = null;
    }
    modeRef.current = next;
    setMode(next);
    if (isDesktopSearchMode(next)) setDesktopVisit((value) => value + 1);
    if (next !== "root" && quickLinkTargetRef.current) {
      clearQuickLink();
    }
  }, [clearQuickLink]);

  const isVisible = useCallback(
    () =>
      panelVisible({
        signaled: visibleSignaled.current,
        visible: visibleRef.current,
        documentVisible: document.visibilityState !== "hidden",
      }),
    [],
  );

  const applyResultsMeta = useCallback((meta: { sequence: number; generation: number }) => {
    resultsMetaRef.current = meta;
  }, []);

  const desktopMode = isDesktopSearchMode(mode) ? mode : null;
  // The window list can be narrowed to one application or one display. The
  // scope only lives while the window page is open.
  const [windowScope, setWindowScope] = useState(WINDOW_SCOPE_ALL);
  const desktopSearch = useDesktopSearch(
    desktopMode,
    query,
    desktopVisit,
    composing,
    isVisible,
    notify,
    windowScope,
  );

  const replyConfirm = useCallback((confirmed: boolean) => {
    const current = confirmRef.current;
    confirmRef.current = null;
    setConfirmRequest(null);
    if (!current) return;
    void pluginConfirmReply(current.sessionId, current.callId, confirmed).catch(() => undefined);
  }, []);

  /**
   * Shows a confirmation for an action of the panel itself.
   *
   * Only one confirmation can be up at a time — a second request while the
   * first is unanswered is dropped instead of stacking a dialog the user has
   * not seen. Returns whether the confirmation was shown.
   */
  const requestConfirm = useCallback(
    (options: {
      title: string;
      message: string;
      primaryLabel?: string;
      onCancel?: () => void;
      onConfirm: () => void;
    }): boolean => {
      if (pendingConfirmRef.current || confirmRef.current) return false;
      const entry = {
        request: {
          sessionId: "panel",
          callId: ++pendingConfirmTicket.current,
          title: options.title,
          message: options.message,
          primaryTitle: options.primaryLabel ?? options.title,
          primaryStyle: "destructive",
          dismissTitle: t("common.cancel"),
        },
        onConfirm: options.onConfirm,
        onCancel: options.onCancel,
      };
      pendingConfirmRef.current = entry;
      setPendingConfirm(entry);
      return true;
    },
    [],
  );

  const replyPendingConfirm = useCallback((confirmed: boolean) => {
    const current = pendingConfirmRef.current;
    pendingConfirmRef.current = null;
    setPendingConfirm(null);
    if (!current || !confirmed) { current?.onCancel?.(); return; }
    current.onConfirm();
  }, []);

  const clearFilePaging = useCallback(() => {
    fileSessionRef.current = null;
    fileSessionKeyRef.current = null;
    fileNextCursorRef.current = null;
    fileRevisionRef.current = null;
    fileLoadingMoreRef.current = false;
    fileLoadMoreErrorRef.current = null;
    fileSeenRef.current = new Set();
    fileStaleRetryRef.current = 1;
    setFileEntries([]);
    setFileNextCursor(null);
    setFileTotal(null);
    setFileLoadingMore(false);
    setFileLoadMoreError(null);
  }, []);

  const changeFileKindFilter = useCallback((value: FileKindFilter) => {
    setFileKindFilter(value);
    setSubviewSelected(0);
  }, []);

  const backToRoot = useCallback(() => {
    if (confirmRef.current) {
      const pending = confirmRef.current;
      confirmRef.current = null;
      setConfirmRequest(null);
      void pluginConfirmReply(pending.sessionId, pending.callId, false).catch(() => undefined);
    }
    // The session is over, whatever ended it: a hide, an escape, a finish or
    // a failure. A tree that arrives after that is late output and must not
    // paint a plugin view into what comes next.
    if (sessionIdRef.current) retireSession(sessionIdRef.current);
    // A text that is waiting to be dispatched belongs to the session that
    // just ended.
    pluginSearch.drop();
    applyMode("root");
    sessionIdRef.current = null;
    setSessionId(null);
    setTree(null);
    setTreeGeneration((value) => value + 1);
    setQuery("");
    setSubviewSelected(0);
    clearQuickLink();
    // A subview that was on screen goes away with everything it held: the
    // clipboard content must not survive a hide into the next show, and an
    // answer of the file search that is still on its way must not paint
    // itself into what comes next.
    subviewRequest.current += 1;
    landedSearchId.current = Number.MAX_SAFE_INTEGER;
    setClips([]);
    clearFilePaging();
    setSnippets([]);
    setSubviewBusy(false);
    setSubviewError(null);
  }, [applyMode, clearFilePaging, clearQuickLink, pluginSearch, retireSession]);

  const openSettings = useCallback(
    (section: SettingsSection = "general", extensionId?: string) => {
      setSettingsSection(section);
      void settingsOpen(section, extensionId).catch(() => {
        applyMode("settings");
      });
    },
    [applyMode],
  );

  const refreshHistory = useCallback(async () => {
    try {
      setHistory(await historyList(8));
    } catch {
      setHistory([]);
    }
  }, []);

  // The machine is only read while a page shows it. The panel asks every two
  // seconds and stops asking as soon as the page is left, so nothing is
  // sampled in the background.
  useEffect(() => {
    if (mode !== "processes") {
      setMetrics(null);
      setMetricsError(null);
      return;
    }
    let alive = true;
    const read = () => {
      void systemMetrics()
        .then((value) => {
          if (!alive) return;
          setMetrics(value);
          setMetricsError(null);
        })
        .catch((error: unknown) => {
          if (!alive) return;
          setMetricsError(errorMessage(error));
        });
    };
    read();
    const timer = window.setInterval(read, 2000);
    return () => {
      alive = false;
      window.clearInterval(timer);
    };
  }, [mode]);

  const focusInput = useCallback(() => {
    inputRef.current?.focus();
  }, []);

  // The panel must survive a focus loss while it is in use. The native side
  // hides the panel when the focus goes away, so the web view has to say
  // when that loss is not a dismissal.
  const keepAlive = shouldKeepAlive(mode, textEntryFocused);
  const keepAliveRef = useRef(keepAlive);
  keepAliveRef.current = keepAlive;
  const wasKeepAlive = useRef(keepAlive);

  useEffect(() => {
    void setKeepAlive(keepAlive).catch(() => undefined);
    // The panel stayed on screen because it was busy. When the busy state
    // ends while the panel is already in the background, the panel has
    // served its purpose and goes away.
    if (wasKeepAlive.current && !keepAlive && !document.hasFocus()) {
      void hideWindow().catch(() => undefined);
    }
    wasKeepAlive.current = keepAlive;
  }, [keepAlive]);

  useEffect(() => {
    let timer = 0;
    const update = () => {
      window.clearTimeout(timer);
      // The focus moves in two steps: the old field gives it up, the new
      // one takes it. Reading the active element right away would see the
      // gap and report "no text entry" for a moment.
      timer = window.setTimeout(() => {
        setTextEntryFocused(isTextEntryElement(document.activeElement));
      }, 30);
    };
    document.addEventListener("focusin", update);
    document.addEventListener("focusout", update);
    update();
    return () => {
      window.clearTimeout(timer);
      document.removeEventListener("focusin", update);
      document.removeEventListener("focusout", update);
    };
  }, []);

  // Application icons are only asked for when a row is about to be seen.
  // The icon is cached for as long as the index is current, the backend
  // keeps its own copy as well.
  //
  // The requests wait until the panel reported the input ready: extracting
  // and decoding icons is work that must not compete with the moment the
  // panel becomes usable.
  //
  // A rescan invalidates the icon cache of the backend and publishes a new
  // index. The epoch of the front end follows it: the icons that are on
  // screen are dropped, the queued requests die, and the rows ask again, so
  // an application that changed its icon is never shown with the old one.
  const cachedIcons = useRef(new Map<string, string>());
  const iconsReady = useRef(false);
  const pendingIcons = useRef<{ id: string; at: number }[]>([]);
  // Bumped whenever the epoch changes. `requestIcon` is part of the identity
  // of the observer effect of the list, so a new epoch makes the list look
  // at the visible rows again and ask for their icons a second time.
  const [iconVersion, setIconVersion] = useState(0);
  // The last show this view has handled. A show number is handled once, no
  // matter whether it came from the event or from the catch-up query.
  const shownHandled = useRef(0);
  const hiddenAtRef = useRef(0);

  // Drops the requests that wait for the panel to be ready again, and lets
  // them be queued a second time. Without releasing the marks they would
  // stay "requested" forever and their icons would never arrive.
  const dropPendingIcons = useCallback(() => {
    for (const pending of pendingIcons.current) iconEpoch.release(pending.id, pending.at);
    pendingIcons.current = [];
  }, [iconEpoch]);

  // Invalidates everything the icon layer holds. A rescan already dropped
  // the cache of the backend; without this the panel keeps painting the
  // icons it fetched before, and a request that was in flight would write
  // its late answer back.
  const invalidateIcons = useCallback(() => {
    dropPendingIcons();
    iconEpoch.bump();
    cachedIcons.current.clear();
    setIcons((current) => (Object.keys(current).length === 0 ? current : {}));
    setIconVersion((value) => value + 1);
  }, [dropPendingIcons, iconEpoch]);

  const iconFrame = useRef<number | null>(null);
  useEffect(() => () => {
    if (iconFrame.current !== null) cancelAnimationFrame(iconFrame.current);
    iconFrame.current = null;
  }, []);
  const inFlight = useRef(0);
  const flushIcons = useCallback(function pump() {
    while (iconsReady.current && inFlight.current < 4 && pendingIcons.current.length) {
      const request = pendingIcons.current.shift();
      if (!request) break;
      const { id, at } = request;
      inFlight.current++;
      void commandIcon(id).then(icon => {
        if (at !== iconEpoch.epoch()) return;
        const cache = cachedIcons.current;
        cache.set(id, iconEpoch.accept(id, at, icon) ?? "");
        if (cache.size > 256) {
          const oldest = cache.keys().next().value;
          if (oldest !== undefined) {
            cache.delete(oldest);
            iconEpoch.release(oldest, at);
          }
        }
        if (iconFrame.current === null) {
          iconFrame.current = requestAnimationFrame(() => {
            iconFrame.current = null;
            setIcons(Object.fromEntries(cache));
          });
        }
      }).catch(() => iconEpoch.release(id, at)).finally(() => {
        inFlight.current--;
        pump();
      });
    }
  }, [iconEpoch]);

  const requestIcon = useCallback((near: SearchResult[]) => {
    void iconVersion;
    // Discard queued work that has already scrolled away, including negative lookups.
    dropPendingIcons();
    for (const result of near) {
      if (result.kind !== "app" || !iconEpoch.request(result.id)) continue;
      pendingIcons.current.push({ id: result.id, at: iconEpoch.epoch() });
    }
    flushIcons();
  }, [dropPendingIcons, flushIcons, iconEpoch, iconVersion]);

  // Theme: "auto" follows the system, the choice is persisted as a setting.
  useEffect(() => {
    const media = window.matchMedia("(prefers-color-scheme: dark)");
    const apply = () => {
      const resolved = resolveTheme(theme, media.matches);
      setResolvedTheme(resolved);
      document.documentElement.dataset.theme = resolved;
      applyThemePreset(resolved, lightThemePreset, darkThemePreset);
    };
    apply();
    media.addEventListener("change", apply);
    return () => media.removeEventListener("change", apply);
  }, [theme, lightThemePreset, darkThemePreset]);

  // The material decides whether the panel is frosted glass or a solid
  // surface. It is independent of the light and dark theme.
  //
  // A system that asks for less transparency gets the solid panel, even when
  // the glass was chosen.
  useEffect(() => {
    if (!materialKnown) return;
    const media = window.matchMedia("(prefers-reduced-transparency: reduce)");
    const apply = () => {
      const reduced = media.matches;
      const wanted = reduced ? "solid" : material;
      // The material is applied, not stored: the choice of the user stays.
      void panelMaterialApply(
        wanted,
        themeBackgroundColor(resolvedTheme, lightThemePreset, darkThemePreset),
      )
        .then((status) => {
          setMaterialStatus(status);
          setMaterialEffective(status.effective);
          document.documentElement.dataset.material = status.effective;
        })
        .catch(() => undefined);
    };
    apply();
    media.addEventListener("change", apply);
    return () => media.removeEventListener("change", apply);
  }, [material, materialKnown, resolvedTheme, lightThemePreset, darkThemePreset]);

  useEffect(() => {
    void Promise.all([
      settingsGet(THEME_SETTING),
      settingsGet(LIGHT_THEME_SETTING),
      settingsGet(DARK_THEME_SETTING),
      settingsGet(HISTORY_SETTING),
      settingsGet(MATERIAL_SETTING),
      settingsGet(ESCAPE_BEHAVIOR_SETTING),
      settingsGet(EMOJI_SKIN_TONE_SETTING),
      settingsGet(EMOJI_PRIMARY_ACTION_SETTING),
      settingsGet(EMOJI_PINNED_SETTING),
      settingsGet(EMOJI_RECENT_SETTING),
    ])
      .then(
        ([
          storedTheme,
          storedLightPreset,
          storedDarkPreset,
          storedHistory,
          storedMaterial,
          storedEscapeBehavior,
          storedEmojiSkinTone,
          storedEmojiPrimaryAction,
          storedEmojiPinned,
          storedEmojiRecent,
        ]) => {
        if (storedTheme === "light" || storedTheme === "dark" || storedTheme === "auto") {
          setTheme(storedTheme);
        }
        setLightThemePreset(parseLightThemePreset(storedLightPreset));
        setDarkThemePreset(parseDarkThemePreset(storedDarkPreset));
        setHistoryEnabled(storedHistory !== "false");
        if (storedMaterial === "glass" || storedMaterial === "solid") {
          setMaterial(storedMaterial);
        }
        setEscapeBehavior(parseEscapeBehavior(storedEscapeBehavior));
        setEmojiSkinTone(parseEmojiSkinTone(storedEmojiSkinTone));
        setEmojiPrimaryAction(parseEmojiPrimaryAction(storedEmojiPrimaryAction));
        setEmojiPinned(parseEmojiList(storedEmojiPinned, 64));
        setEmojiRecent(parseEmojiList(storedEmojiRecent, 48));
        },
      )
      .catch(() => undefined);
    void diagnostics()
      .then((info) => setPlatform(info.platform))
      .catch(() => undefined);
    void panelMaterial()
      .then((status) => {
        // The backend decides what is really in effect. When the system
        // cannot show the material the panel stays solid.
        setMaterialStatus(status);
        setMaterialEffective(status.effective);
        setMaterialKnown(true);
      })
      .catch(() => setMaterialKnown(true));
  }, []);

  useEffect(() => {
    const POP_TO_ROOT_TIMEOUT_MS = 90_000;
    const handleShown = (payload: ShownPayload) => {
      // The event and the catch-up query both deliver a show number, and a
      // show must be handled exactly once: a second focus, a second ready
      // report and a second history refresh would all be wrong.
      const handled = nextShownGeneration(shownHandled.current, payload.generation);
      if (handled === null) return;
      replyPendingConfirm(false);
      shownHandled.current = handled;
      generationRef.current = handled;
      visibleSignaled.current = true;
      visibleRef.current = true;
      setComposing(false);
      setStatus("");
      setHasFocusedInput(Boolean(payload.inputFocused));
      setPreviousAppName(
        typeof payload.previousAppName === "string" && payload.previousAppName.trim().length > 0
          ? payload.previousAppName.trim()
          : null,
      );
      const preserve =
        hiddenAtRef.current > 0 &&
        Date.now() - hiddenAtRef.current <= POP_TO_ROOT_TIMEOUT_MS &&
        modeRef.current !== "clipboard" &&
        modeRef.current !== "plugin";
      hiddenAtRef.current = 0;
      if (!preserve) {
        backToRoot();
        // Whatever is still in flight belongs to the previous show. The panel
        // is empty from here on, and the search of this show is the only one
        // that may fill it.
        applyResultsMeta({ sequence: searchSequence.current(), generation: 0 });
        setSnapshot(null);
        setHomeCursor(null);
        // The index may have finished scanning while the panel was hidden.
        setIndexVersion((value) => value + 1);
      } else {
        setIndexVersion(value => value + 1);
        // Revalidate preserved rows under the new show generation.
        applyResultsMeta({
          sequence: resultsMetaRef.current.sequence,
          generation: handled,
        });
      }
      const input = inputRef.current;
      input?.focus();
      // On macOS the native window can become key ~18 ms after `launcher://shown`,
      // so a single synchronous focus() may land too early for arrow keys to work.
      requestAnimationFrame(() => {
        if (visibleRef.current) {
          inputRef.current?.focus();
        }
      });
      window.setTimeout(() => {
        if (visibleRef.current) {
          inputRef.current?.focus();
        }
      }, 40);
      // The native side starts every show with the normal rule that a focus
      // loss dismisses the panel, so the state of this show has to be sent
      // again.
      void setKeepAlive(keepAliveRef.current).catch(() => undefined);
      // Measure from the shortcut press until the input is painted *and*
      // owns keyboard focus. A frame counter alone is not evidence: the
      // checks below are what makes the sample meaningful.
      //
      // The window usually becomes key ~18 ms after the shortcut, but a rAF
      // poll would not notice until the next 60 Hz frame (~17 ms later). The
      // `focus` event fires the instant the web view gains focus, so we probe
      // on it and keep a rAF loop only as a fallback for platforms that do
      // not deliver it.
      readyProbe.current?.cancel();
      iconsReady.current = false;
      let frame = 0;
      const facts = (): InputFacts => {
        const element = inputRef.current;
        return {
          present: element !== null,
          disabled: element?.disabled ?? true,
          readOnly: element?.readOnly ?? true,
          detached: element === null || element.offsetParent === null,
          documentFocused: document.hasFocus(),
          activeElement: element !== null && document.activeElement === element,
        };
      };
      // The probe walks on two paths — the focus event and the frame loop —
      // over one state, so neither can report twice.
      const probeState: { current: ReadyProbeState } = { current: startProbe(handled) };
      let probe: ReadyProbe | null = null;
      // `cancelled` is a probe that was given up on by a hide or by a newer
      // show. It still reports, so the sample is not lost, but it must not
      // release the icon queue: the panel is gone, or the show that took
      // over decides when its own icons may be asked for.
      const finish = (ready: boolean, cancelled = false) => {
        window.removeEventListener("focus", onFocus);
        if (frame) window.cancelAnimationFrame(frame);
        if (readyProbe.current === probe) readyProbe.current = null;
        void reportReady(handled, ready).catch(() => undefined);
        if (cancelled) return;
        iconsReady.current = true;
        flushIcons();
      };
      const advance = (report: boolean | null) => {
        if (report === null) return;
        finish(report);
      };
      const step = (facts: InputFacts): boolean | null => {
        const next = stepProbe(probeState.current, facts);
        probeState.current = next.next;
        return next.report;
      };
      function onFocus() {
        advance(step(facts()));
      }
      probe = {
        cancel: () => {
          const cancelled = cancelProbe(probeState.current);
          probeState.current = cancelled.next;
          if (cancelled.report === null) return;
          finish(false, true);
        },
      };
      readyProbe.current = probe;
      const tick = () => {
        const report = step(facts());
        if (report !== null) {
          finish(report);
          return;
        }
        frame = window.requestAnimationFrame(tick);
      };
      window.addEventListener("focus", onFocus);
      const first = step(facts());
      if (first !== null) {
        finish(first);
      } else {
        frame = window.requestAnimationFrame(tick);
      }
      void refreshHistory();
      if (!hotkeyWarningShown.current) {
        hotkeyWarningShown.current = true;
        void diagnostics()
          .then((info) => {
            if (info.hotkeyError) {
              pushToast({
                style: "warning",
                title: t("launcher.hotkeyUnavailable"),
                message: info.hotkeyError,
              });
            }
          })
          .catch(() => undefined);
      }
    };
    const subscriptions = [
      onEvent<ShownPayload>("launcher://shown", handleShown),
      onEvent<InputFocusPayload>("launcher://input-focus", (payload) => {
        if (payload.generation === generationRef.current) {
          setHasFocusedInput(Boolean(payload.focused));
        }
      }),
      onEvent<SystemConfirmation>("launcher://system-confirm", (payload) => {
        presentSystemConfirmation(payload, generationRef.current, (callbacks) => requestConfirm({
          title: t("system.confirm.title", { name: translateText(payload.title) }),
          message: t("system.confirm.message"),
          primaryLabel: t("system.confirm.run"),
          ...callbacks,
        }), (ticket, confirmed) => {
          void systemConfirmReply(ticket, confirmed).catch((err: unknown) =>
            pushToast({ style: "error", title: errorMessage(err), message: "" }));
        });
      }),
      onEvent("launcher://hidden", () => {
        replyPendingConfirm(false);
        setComposing(false);
        setHasFocusedInput(false);
        setPreviousAppName(null);
        // Reset while the window is still hidden so showing it again is just
        // a paint of an already empty panel.
        readyProbe.current?.cancel();
        iconsReady.current = false;
        dropPendingIcons();
        clearQuickLink();
        searchSequence.next();
        // Clipboard content and stopped plugin sessions must never linger across
        // a hide. Safe views stay intact briefly (Raycast-style Pop to Root).
        if (modeRef.current === "clipboard" || modeRef.current === "plugin") {
          hiddenAtRef.current = 0;
          backToRoot();
          applyResultsMeta({ sequence: 0, generation: 0 });
          setSnapshot(null);
          setHomeCursor(null);
        } else {
          hiddenAtRef.current = Date.now();
          setClips([]);
        }
        // From here on nothing may land: a search that was in flight when
        // the panel went away must not paint itself into the next show, and
        // the rows that are still in the state must not be executed by a key
        // that was already on its way.
        visibleSignaled.current = true;
        visibleRef.current = false;
        generationRef.current = 0;
        setSearching(false);
      }),
      onEvent("launcher://history-cleared", () => {
        void refreshHistory();
      }),
      onEvent("launcher://index-updated", () => {
        setIndexVersion((value) => value + 1);
        // The backend dropped its icon cache for the new index: an
        // application may have changed its icon, and a command that
        // disappeared must never answer from the front end copy either.
        invalidateIcons();
      }),
      onEvent<RenderPayload>("plugin://render", (payload) => {
        // A tree of an older session must not replace the current one, and a
        // tree that arrives while the panel is hidden must not paint a plugin
        // view into the next show.
        if (
          !acceptPluginRender({
            sessionId: payload.sessionId,
            currentSessionId: sessionIdRef.current,
            retired: retiredSessions.current,
            visible: isVisible(),
          })
        ) {
          return;
        }
        setTree(payload.tree);
        sessionIdRef.current = payload.sessionId;
        setSessionId(payload.sessionId);
        applyMode("plugin");
        setSubviewSelected(0);
        // The rows changed, so a repeat of the previous action is allowed
        // again: the guard only stops a repeat of the same tree.
        renderCount.current += 1;
        setTreeGeneration((value) => value + 1);
      }),
      onEvent<SessionPayload>("plugin://finished", () => {
        backToRoot();
      }),
      onEvent<SessionPayload>("plugin://failed", (payload) => {
        backToRoot();
        pushToast({
          style: "error",
          title: t("launcher.pluginFailed"),
          message: translateText(payload.message ?? ""),
        });
      }),
      onEvent<SessionPayload>("plugin://closed", () => {
        backToRoot();
      }),
      onEvent<ToastPayload>("plugin://toast", (payload) => {
        // The plugin runtime sends stable keys for the wording it owns; a
        // plugin that writes its own text is passed through unchanged.
        pushToast({
          ...payload,
          title: translateText(payload.title),
          message: translateText(payload.message ?? ""),
        });
      }),
      onEvent<ConfirmRequest>("plugin://confirm", (payload) => {
        if (pendingConfirmRef.current || !payload.sessionId || payload.sessionId !== sessionIdRef.current) {
          void pluginConfirmReply(payload.sessionId, payload.callId, false).catch(() => undefined);
          return;
        }
        if (confirmRef.current) {
          const previous = confirmRef.current;
          void pluginConfirmReply(previous.sessionId, previous.callId, false).catch(() => undefined);
        }
        confirmRef.current = payload;
        setConfirmRequest(payload);
      }),
      onEvent<{ title: string }>("plugin://hud", (payload) => {
        pushToast({ style: "info", title: translateText(payload.title), message: "" });
      }),
      onEvent<{ code: string; detail: string }>("launcher://notice", (payload) => {
        pushToast({
          style: "warning",
          title: translateText(payload.code),
          message: payload.detail,
        });
      }),
      onEvent("launcher://settings", () => {
        openSettings();
      }),
    ];
    // A show that happens while this page is still loading would be lost:
    // the event is emitted before the listeners above exist, and the panel
    // would stay open without focus. Once the listeners are installed, ask
    // the backend whether a show is already running and handle it too.
    void Promise.all(subscriptions)
      .then(() => shownGeneration())
      .then((current) => {
        if (current !== null) handleShown({ generation: current });
      })
      .catch(() => undefined);
    return () => {
      readyProbe.current?.cancel();
      for (const subscription of subscriptions) {
        subscription.then((unlisten) => unlisten()).catch(() => undefined);
      }
    };
  }, [
    applyMode,
    applyResultsMeta,
    backToRoot,
    clearQuickLink,
    dropPendingIcons,
    flushIcons,
    invalidateIcons,
    isVisible,
    openSettings,
    pushToast,
    refreshHistory,
    replyPendingConfirm,
    requestConfirm,
    searchSequence,
  ]);

  useEffect(() => {
    if (mode !== "root") return;
    if (!isVisible()) return;
    const sequence = searchSequence.next();
    const generation = generationRef.current;
    setSearching(true);
    homeFilesRef.current = null;
    homeFilesErrorRef.current = null;
    setHomeFilesHasMore(false);
    setHomeFilesLoadingMore(false);
    setHomeFilesError(null);
    // Keep both sources in this request only. Files may finish first or last.
    let files: SearchResult[] = [];
    const land = (response: SearchResponse<SearchResult>) => {
      const decision = landSearchResponse(response, {
        sequence: searchSequence.current(), generation: generationRef.current,
        visible: isVisible() && modeRef.current === "root",
      });
      if (!decision.settle) return;
      setSearching(false);
      if (!decision.accept) {
        if (decision.error !== undefined) {
          setSnapshot({ query, version: indexVersion, sequence, commands: [], files: [], error: decision.error });
        }
        return;
      }
      setSnapshot({ query, version: indexVersion, sequence,
        commands: decision.items ?? [], files });
      applyResultsMeta({ sequence, generation });
      setStatus("");
    };
    void search(query).then(
      items => land({ sequence, generation, ok: true, items }),
      error => land({ sequence, generation, ok: false, error: errorMessage(error) }),
    );
    if (isDirectPathQuery(query) || query.trim().length >= 2) {
      void fileSearch(query, "preview").then(page => {
        if (modeRef.current !== "root" || !isVisible() || sequence !== searchSequence.current()
          || generationRef.current !== generation || page.stale || !page.rows.length) return;
        files = fileResults(page.rows, true);
        setSnapshot(current => current?.sequence === sequence ? { ...current, files } : current);
      }).catch(() => undefined);
    }
    return () => { searchSequence.next(); };
  }, [applyResultsMeta, indexVersion, isVisible, mode, query, searchSequence]);

  const resultsQuery = snapshot?.query ?? "";
  const stale = mode === "root" && (!snapshot || snapshot.query !== query ||
    snapshot.version !== indexVersion);
  const searchError = !stale && !searching ? snapshot?.error : undefined;
  homeFilesRequestRef.current = (state, append) => {
    const { sequence, query: term } = state;
    void fileSearch(term, "all", undefined, state.cursor ?? undefined, FILE_PAGE_SIZE)
      .then((page) => {
        if (modeRef.current !== "root" || sequence !== searchSequence.current() ||
            homeFilesRef.current !== state) return;
        if (isStalePage(page, state.revision)) {
          if (!state.retried) {
            state.retried = true;
            state.cursor = null;
            state.revision = null;
            state.loading = true;
            setSnapshot((current) =>
              current?.sequence === sequence
                ? { ...current, files: [], filesExpanded: false }
                : current,
            );
            setHomeFilesHasMore(false);
            setHomeFilesLoadingMore(true);
            homeFilesErrorRef.current = null;
            setHomeFilesError(null);
            homeFilesRequestRef.current(state, false);
            return;
          }
          const message = errorMessage("error.files.index_unavailable");
          state.loading = false;
          homeFilesRef.current = null;
          setHomeFilesLoadingMore(false);
          setHomeFilesHasMore(false);
          homeFilesErrorRef.current = null;
          setHomeFilesError(null);
          notify(message, "error");
          return;
        }
        state.cursor = page.nextCursor;
        state.revision = page.revision;
        state.loading = false;
        if (append) {
          setSnapshot((current) => {
            if (!current || current.sequence !== sequence) return current;
            const seen = new Set(current.files.map((item) => item.id));
            const incoming = fileResults(page.rows, false).filter((item) => {
              if (seen.has(item.id)) return false;
              seen.add(item.id);
              return true;
            });
            return { ...current, files: [...current.files, ...incoming] };
          });
        } else {
          setSnapshot((current) =>
            current?.sequence === sequence
              ? { ...current, files: fileResults(page.rows, false), filesExpanded: true }
              : current,
          );
        }
        setHomeFilesHasMore(page.nextCursor !== null);
        setHomeFilesLoadingMore(false);
        homeFilesErrorRef.current = null;
        setHomeFilesError(null);
      })
      .catch((error: unknown) => {
        if (modeRef.current !== "root" || sequence !== searchSequence.current() ||
            homeFilesRef.current !== state) return;
        const message = errorMessage(error);
        state.loading = false;
        setHomeFilesLoadingMore(false);
        if (append) {
          homeFilesErrorRef.current = message;
          setHomeFilesError(message);
        } else {
          homeFilesRef.current = null;
          homeFilesErrorRef.current = null;
          setHomeFilesHasMore(false);
          setHomeFilesError(null);
          notify(message, "error");
        }
      });
  };
  // Expanding a preview belongs to this query only. Keep other matches and the selected ID.
  const continueFiles = !stale && snapshot?.files.length && !snapshot.filesExpanded ? () => {
    const { sequence, query: term } = snapshot;
    const existing = homeFilesRef.current;
    if (existing && existing.sequence === sequence && existing.loading) return;
    const state: HomeFilesSession = {
      sequence,
      query: term,
      cursor: null,
      revision: null,
      loading: true,
      retried: false,
    };
    homeFilesRef.current = state;
    homeFilesErrorRef.current = null;
    setHomeFilesLoadingMore(true);
    setHomeFilesError(null);
    homeFilesRequestRef.current(state, false);
  } : undefined;
  const requestMoreHomeFiles = useCallback((retry = false) => {
    if (modeRef.current !== "root") return;
    const state = homeFilesRef.current;
    if (!state || !state.cursor || state.loading) return;
    if (state.sequence !== searchSequence.current()) return;
    if (homeFilesErrorRef.current && !retry) return;
    state.loading = true;
    setHomeFilesLoadingMore(true);
    if (retry) {
      homeFilesErrorRef.current = null;
      setHomeFilesError(null);
    }
    homeFilesRequestRef.current(state, true);
  }, [searchSequence]);
  const loadMoreHomeFiles = useCallback(
    () => requestMoreHomeFiles(false),
    [requestMoreHomeFiles],
  );
  const retryLoadMoreHomeFiles = useCallback(
    () => requestMoreHomeFiles(true),
    [requestMoreHomeFiles],
  );
  const results = useMemo<SearchResult[]>(() => {
    if (!snapshot || snapshot.error !== undefined) return [];
    const { commands, files, query: term } = snapshot;
    const mixed = snippetIndex.length && term.trim()
      ? mergeSnippetResults(commands, snippetIndex, term) : commands;
    void historyVersion;
    const base = mixed[0]?.kind === "calculator" ? mergeCalcHistoryResults(mixed) : mixed;
    const merged = !files.length ? base : isDirectPathQuery(term)
      ? [...files, ...base] : [...base, ...files];
    return withFallbackResults(merged, term);
  }, [snapshot, snippetIndex, historyVersion]);

  const positions = useMemo(() => {
    const map = new Map<string, number>();
    results.forEach((item, index) => map.set(item.id, index));
    return map;
  }, [results]);
  const selected = desktopMode ? desktopSearch.selected : mode !== "root" ? subviewSelected : homeCursor === null
    ? (results.length ? 0 : -1) : positions.get(homeCursor) ?? -1;
  const selectHome = useCallback((index: number) => {
    if (!stale && results[index]) setHomeCursor(results[index].id);
  }, [results, stale]);
  useEffect(() => { setHomeCursor(null); }, [query]);
  useEffect(() => {
    const first = results[0];
    if (!stale && first && !isFallbackResult(first)) setHomeCursor(current => current ?? first.id);
    if (!stale && quickLinkTarget && !positions.has(quickLinkTarget.id)) clearQuickLink();
  }, [clearQuickLink, positions, quickLinkTarget, results, stale]);

  // The snippets are loaded when the root view is entered, so a keyword that
  // is typed into the main search field can answer with a snippet. The list
  // is read again every time the view is entered, because the user may have
  // changed a snippet while the panel was open.
  useEffect(() => {
    if (mode !== "root") return;
    let cancelled = false;
    void snippetList()
      .then((rows) => {
        if (cancelled) return;
        snippetIndexRef.current = rows;
        setSnippetIndex(rows);
      })
      .catch(() => undefined);
    void favoritesList()
      .then((ids) => {
        if (cancelled) return;
        setFavoriteIds(ids);
      })
      .catch(() => undefined);
    return () => {
      cancelled = true;
    };
  }, [mode]);

  const toggleFavorite = useCallback(
    (id: string, currentlyFavorite: boolean) => {
      void favoriteToggle(id)
        .then((next) => {
          setFavoriteIds(next);
          setIndexVersion((value) => value + 1);
          notify(
            t(currentlyFavorite ? "notice.favoriteRemoved" : "notice.favoriteAdded"),
            "success",
          );
        })
        .catch((error) => notify(errorMessage(error), "error"));
    },
    [notify],
  );

  const reorderFavorites = useCallback(
    (orderedIds: string[]) => {
      setFavoriteIds(orderedIds);
      void favoritesReorder(orderedIds)
        .then((saved) => {
          setFavoriteIds(saved);
          setIndexVersion((value) => value + 1);
        })
        .catch((error) => {
          void favoritesList()
            .then((ids) => setFavoriteIds(ids))
            .catch(() => undefined);
          notify(errorMessage(error), "error");
        });
    },
    [notify],
  );

  // A snippet whose keyword is typed into the search field expands right
  // there: the field takes the text of the snippet, so it can be edited and
  // copied. The expansion is done by the backend, so the placeholders are
  // filled exactly the way they are filled when the snippet is copied.
  useEffect(() => {
    if (mode !== "root") return;
    // An input method is still writing: the text in the field is not the
    // word the user meant yet.
    if (composing) return;
    // A quick link asks for its own text in its own field.
    if (quickLinkTarget) return;
    const armed = inlineSnippet.current;
    // The field already holds the expansion: expanding it again would
    // swallow the text that is on screen.
    if (armed && armed.text === query) return;
    const snippet = exactSnippetTrigger(snippetIndexRef.current, query);
    if (!snippet) {
      inlineSnippet.current = null;
      return;
    }
    let cancelled = false;
    void snippetExpand(snippet.keyword, false)
      .then((expansion) => {
        if (cancelled) return;
        const text = expansion?.text ?? "";
        if (text === "") {
          inlineSnippet.current = null;
          return;
        }
        inlineSnippet.current = {
          keyword: snippet.keyword,
          name: snippet.name || snippet.keyword,
          text,
        };
        setQuery(text);
        notify(t("launcher.snippetExpanded", { name: snippet.name || snippet.keyword }), "success");
        // The caret goes where the body asks for it, so the user can type
        // right there.
        const offset = caretOffset(text, expansion?.cursor ?? null);
        window.requestAnimationFrame(() => {
          const input = inputRef.current;
          if (!input) return;
          input.focus();
          input.setSelectionRange(offset, offset);
        });
      })
      .catch((error: unknown) => {
        if (cancelled) return;
        inlineSnippet.current = null;
        notify(errorMessage(error), "error");
      });
    return () => {
      cancelled = true;
    };
  }, [composing, mode, notify, query, quickLinkTarget, snippetIndex]);

  // The file page searches on every keystroke. Only the newest request may
  // land: a late answer of an earlier keystroke would replace what the user
  // already reads, and an Enter right after it would run a row of a query
  // that is no longer in the field. Pages after the first stay on the same
  // snapshot lease and append to the accumulated rows.
  useEffect(() => {
    if (mode !== "files") return;
    if (!isVisible()) return;
    const filter = recentFileFilter(fileKindFilter);
    const sessionKey = `${subviewRequest.current}\u0000${query}\u0000${JSON.stringify(filter ?? null)}`;
    if (fileSessionKeyRef.current !== sessionKey) {
      fileSessionKeyRef.current = sessionKey;
      fileStaleRetryRef.current = 1;
      fileNextCursorRef.current = null;
      fileRevisionRef.current = null;
      fileLoadingMoreRef.current = false;
      fileLoadMoreErrorRef.current = null;
      fileSeenRef.current = new Set();
      setFileEntries([]);
      setFileNextCursor(null);
      setFileTotal(null);
      setFileLoadingMore(false);
      setFileLoadMoreError(null);
    }
    const requestId = ++subviewSearchId.current;
    const visit = subviewRequest.current;
    fileSessionRef.current = { requestId, visit, query, filter };
    setSubviewBusy(true);
    setSubviewError(null);
    const land = (
      page: {
        rows: FileRow[];
        total: number | null;
        nextCursor: string | null;
        revision: number;
        stale: boolean;
      } | null,
      error: string | null,
    ) => {
      // A page that is gone, or a request that has been overtaken by a newer
      // keystroke, drops the answer.
      if (modeRef.current !== "files" || subviewRequest.current !== visit ||
          subviewSearchId.current !== requestId) return;
      if (!acceptRows(landedSearchId.current, requestId)) {
        return;
      }
      if (error !== null || page === null) {
        landedSearchId.current = requestId;
        setSubviewBusy(false);
        setSubviewError(error);
        return;
      }
      if (isStalePage(page, null)) {
        if (fileStaleRetryRef.current > 0) {
          fileStaleRetryRef.current -= 1;
          setFileReloadToken((value) => value + 1);
          return;
        }
        landedSearchId.current = requestId;
        setSubviewBusy(false);
        setSubviewError(errorMessage("error.files.index_unavailable"));
        return;
      }
      landedSearchId.current = requestId;
      setSubviewBusy(false);
      setSubviewError(null);
      const fresh = acceptFileRows(fileSeenRef.current, page.rows);
      fileRevisionRef.current = page.revision;
      fileNextCursorRef.current = page.nextCursor;
      fileLoadingMoreRef.current = false;
      fileLoadMoreErrorRef.current = null;
      setFileEntries(fresh);
      setFileNextCursor(page.nextCursor);
      setFileTotal(page.total);
      setFileLoadingMore(false);
      setFileLoadMoreError(null);
      setSubviewSelected((current) => clampClipSelection(current, fresh.length));
    };
    void fileSearch(query, undefined, filter, undefined, FILE_PAGE_SIZE)
      .then((page) => land(page, null))
      .catch((error: unknown) => land(null, errorMessage(error)));
  }, [fileKindFilter, fileReloadToken, isVisible, mode, query]);

  const requestMoreFiles = useCallback((retry = false) => {
    if (modeRef.current !== "files") return;
    if (fileLoadingMoreRef.current) return;
    if (fileLoadMoreErrorRef.current && !retry) return;
    const session = fileSessionRef.current;
    const cursor = fileNextCursorRef.current;
    if (!session || !cursor) return;
    if (subviewRequest.current !== session.visit ||
        subviewSearchId.current !== session.requestId ||
        fileRevisionRef.current === null) return;
    fileLoadingMoreRef.current = true;
    setFileLoadingMore(true);
    if (retry) {
      fileLoadMoreErrorRef.current = null;
      setFileLoadMoreError(null);
    }
    const expectedRevision = fileRevisionRef.current;
    void fileSearch(session.query, undefined, session.filter, cursor, FILE_PAGE_SIZE)
      .then((page) => {
        if (modeRef.current !== "files" ||
            subviewRequest.current !== session.visit ||
            subviewSearchId.current !== session.requestId) return;
        if (isStalePage(page, expectedRevision)) {
          if (fileStaleRetryRef.current > 0) {
            fileStaleRetryRef.current -= 1;
            fileSeenRef.current = new Set();
            fileNextCursorRef.current = null;
            fileRevisionRef.current = null;
            fileLoadingMoreRef.current = false;
            fileLoadMoreErrorRef.current = null;
            setFileEntries([]);
            setFileNextCursor(null);
            setFileTotal(null);
            setFileLoadingMore(false);
            setFileLoadMoreError(null);
            setFileReloadToken((value) => value + 1);
            return;
          }
          fileLoadingMoreRef.current = false;
          setFileLoadingMore(false);
          setSubviewError(errorMessage("error.files.index_unavailable"));
          return;
        }
        const fresh = acceptFileRows(fileSeenRef.current, page.rows);
        fileRevisionRef.current = page.revision;
        fileNextCursorRef.current = page.nextCursor;
        fileLoadingMoreRef.current = false;
        fileLoadMoreErrorRef.current = null;
        setFileEntries((current) => (fresh.length ? [...current, ...fresh] : current));
        setFileNextCursor(page.nextCursor);
        setFileTotal(page.total);
        setFileLoadingMore(false);
        setFileLoadMoreError(null);
      })
      .catch((error: unknown) => {
        if (modeRef.current !== "files" ||
            subviewRequest.current !== session.visit ||
            subviewSearchId.current !== session.requestId) return;
        fileLoadingMoreRef.current = false;
        const message = errorMessage(error);
        fileLoadMoreErrorRef.current = message;
        setFileLoadingMore(false);
        setFileLoadMoreError(message);
      });
  }, []);
  const loadMoreFiles = useCallback(() => requestMoreFiles(false), [requestMoreFiles]);
  const retryLoadMoreFiles = useCallback(() => requestMoreFiles(true), [requestMoreFiles]);

  const screen = tree ? activeScreen(tree) : null;
  const root = rootComponent(screen);
  const items = useMemo(() => {
    const all = collectItems(root);
    return filtersLocally(root) ? all.filter((item) => matchesFilter(item, query)) : all;
  }, [root, query]);

  // The rows of a subview are derived from the raw answers and the query by
  // the very functions the components render with, never by a second copy
  // here: a keyboard action must always act on the row the user can see, and
  // a selection must never point past the end of it.
  const clipList = useMemo(
    () => clipRows(clips, query, clipTypeFilter),
    [clips, query, clipTypeFilter],
  );
  const fileVisible = useMemo(() => partitionRows(fileEntries).displayable, [fileEntries]);
  const snippetVisible = useMemo(() => snippetRows(snippets, query), [snippets, query]);
  const noteVisible = useMemo(
    () => noteRows(noteEntries, query, noteFilter),
    [noteEntries, query, noteFilter],
  );
  const layoutVisiblePresets = useMemo(
    () => filterLayoutPresets(layoutPresets(), query, layoutGroupFilter),
    [query, layoutGroupFilter],
  );
  const bookmarkBrowserOptions = useMemo(
    () => bookmarkBrowsers(bookmarkEntries),
    [bookmarkEntries],
  );
  const bookmarkVisibleEntries = useMemo(
    () => filterBookmarksByBrowser(bookmarkEntries, bookmarkBrowserFilter),
    [bookmarkEntries, bookmarkBrowserFilter],
  );
  selectedRef.current = selected;
  clipListRef.current = clipList;
  fileVisibleRef.current = fileVisible;
  snippetListRef.current = snippetVisible;

  const layoutPreviewEnabled = (tools?.layouts?.length ?? 0) > 0;
  const [emojiCatalog, setEmojiCatalog] = useState<EmojiEntry[] | null>(null);
  const inEmoji = mode === "emoji";
  useEffect(() => {
    if (emojiCatalog !== null) return;
    let cancelled = false;
    const load = () => {
      void import("../lib/emojis").then(
        ({ EMOJI_CATALOG }) => {
          if (!cancelled) setEmojiCatalog(EMOJI_CATALOG);
        },
        () => {
          if (!cancelled && inEmoji) setSubviewError(t("errorBoundary.view.title"));
        },
      );
    };
    // Keep catalog evaluation off the initial launcher render. A direct
    // shortcut can still start loading before the idle callback runs.
    let cancelPreload: (() => void) | undefined;
    if (inEmoji) {
      load();
    } else if (typeof window.requestIdleCallback === "function") {
      const handle = window.requestIdleCallback(load);
      cancelPreload = () => window.cancelIdleCallback(handle);
    } else {
      const handle = window.setTimeout(load, 500);
      cancelPreload = () => window.clearTimeout(handle);
    }
    return () => {
      cancelled = true;
      cancelPreload?.();
    };
  }, [inEmoji, emojiCatalog]);
  const emojiLoading = inEmoji && emojiCatalog === null && !subviewError;
  const emojiSections = useMemo(
    () =>
      mode === "emoji" && emojiCatalog
        ? buildEmojiSections(emojiCatalog, query, emojiFilter, emojiPinned, emojiRecent)
        : [],
    [mode, emojiCatalog, query, emojiFilter, emojiPinned, emojiRecent],
  );
  const emojiEntries = useMemo(() => flattenEmojiSections(emojiSections), [emojiSections]);
  const appleShortcutFolderOptions = useMemo(
    () => appleShortcutFolders(appleShortcutsRaw),
    [appleShortcutsRaw],
  );
  const appleShortcutEntries = useMemo(
    () =>
      mode === "apple-shortcuts"
        ? filterAppleShortcuts(appleShortcutsRaw, query, appleShortcutFilter)
        : [],
    [mode, appleShortcutsRaw, query, appleShortcutFilter],
  );
  useEffect(() => {
    if (mode !== "emoji") return;
    setSubviewSelected((current) =>
      emojiEntries.length === 0 ? 0 : Math.min(current, emojiEntries.length - 1),
    );
  }, [mode, emojiEntries.length]);
  const processEntries = useMemo(() => {
    if (mode !== "processes") return [];
    const needle = query.trim().toLowerCase();
    if (!needle) return processes;
    return processes.filter((row) => processMatchesQuery(row, needle));
  }, [mode, processes, query]);
  const processGroups = useMemo(() => {
    if (mode !== "processes") return [];
    return sortProcessGroups(groupProcesses(processEntries), processSort);
  }, [mode, processEntries, processSort]);
  const uninstallEntries = useMemo(() => {
    if (mode !== "uninstall") return [];
    const needle = query.trim().toLowerCase();
    if (!needle) return uninstallable;
    return uninstallable.filter(
      (row) =>
        row.name.toLowerCase().includes(needle) || row.location.toLowerCase().includes(needle),
    );
  }, [mode, uninstallable, query]);
  const packageEntries = useMemo(() => {
    if (mode !== "packages") return [];
    const byProvider =
      packageFilter === "all" || packageFilter === "duplicate"
        ? packageRows
        : packageRows.filter((row) => row.provider === packageFilter);
    const scoped =
      packageFilter === "duplicate" ? byProvider.filter((row) => row.duplicate) : byProvider;
    const needle = query.trim().toLowerCase();
    if (!needle) return scoped;
    return scoped.filter(
      (row) =>
        row.name.toLowerCase().includes(needle) ||
        row.id.toLowerCase().includes(needle) ||
        row.provider.toLowerCase().includes(needle),
    );
  }, [mode, packageFilter, packageRows, query]);
  const rowCount =
    desktopMode ? desktopSearch.rows.length :
    mode === "root"
      ? results.length
      : mode === "clipboard"
        ? clipList.length
        : mode === "files"
          ? fileVisible.length
          : mode === "snippets"
            ? snippetVisible.length
            : mode === "notes"
              ? noteVisible.length
            : mode === "window-layout"
              ? layoutPreviewEnabled
                ? layoutVisiblePresets.length
                : 0
              : mode === "bookmarks"
                ? bookmarkVisibleEntries.length
              : mode === "browser"
                ? browserTabEntries.length
              : mode === "emoji"
                ? emojiEntries.length
              : mode === "apple-shortcuts"
                ? appleShortcutEntries.length
              : mode === "powertoys"
                ? 0
              : mode === "processes"
                ? processGroups.length
              : mode === "uninstall"
                ? uninstallEntries.length
              : mode === "packages"
                ? packageEntries.length
              : mode === "store"
                ? storeRowCount
              : items.length;


  const move = useCallback(
    (delta: number) => {
      if (rowCount === 0) return;
      if (desktopMode) {
        const index = selected < 0 ? (delta > 0 ? 0 : rowCount - 1) : nextIndex(selected, delta, rowCount);
        const row = desktopSearch.rows[index];
        if (row) desktopSearch.select(row.id);
        setNavigation((value) => value + 1);
        return;
      }
      if (mode === "root") {
        if (stale || searching) return;
        setHomeCursor(current => {
          const index = current === null ? 0 : positions.get(current) ?? -1;
          return results[nextIndex(index < 0 ? (delta > 0 ? -1 : 0) : index, delta, rowCount)].id;
        });
        setNavigation(n => n + 1);
      } else {
        setSubviewSelected((current) => nextIndex(current, delta, rowCount));
        setNavigation((n) => n + 1);
      }
    },
    [desktopMode, desktopSearch, mode, positions, results, rowCount, searching, selected, stale],
  );

  /**
   * Runs one action against the clipboard and keeps the list in step with it.
   *
   * The answer of the backend is the whole list, so a failed action leaves
   * what is on screen alone. A page load error stays in the list area; every
   * action result goes through the shared toast queue.
   */
  const runClip = useCallback(async (action: ClipAction): Promise<boolean> => {
    const ticket = subviewRequest.current;
    setSubviewBusy(true);
    try {
      const rows = await clipHistory(action);
      if (subviewRequest.current !== ticket) return false;
      setClips(rows);
      setSubviewError(null);
      setSubviewSelected((current) => clampClipSelection(current, rows.length));
      return true;
    } catch (error: unknown) {
      if (subviewRequest.current !== ticket) return false;
      if (action.op === "list") {
        setSubviewError(errorMessage(error));
      } else {
        notify(errorMessage(error), "error");
      }
      return false;
    } finally {
      if (subviewRequest.current === ticket) setSubviewBusy(false);
    }
  }, [notify]);

  /** Opens a subview: the panel stays up, the list changes, the query clears. */
  const openSubview = useCallback(
    (view: Subview) => {
      // The page starts with a fresh request numbering, so an answer of the
      // previous visit — which was retired with a maximum id — cannot land.
      subviewRequest.current += 1;
      subviewSearchId.current = 0;
      landedSearchId.current = 0;
      applyMode(view);
      setQuery("");
      setSubviewSelected(0);
      setSubviewError(null);
      clearFilePaging();
      setStatus("");
      setClips([]);
      setSnippets([]);
      setBookmarkEntries([]);
      setProcesses([]);
      setUninstallable([]);
      setStoreRowCount(0);
      storePrimaryRef.current = null;
      if (view === "emoji") {
        setEmojiFilter("all");
      }
      if (view === "clipboard") {
        setClipTypeFilter("all");
        void runClip({ op: "list" });
      }
      if (view === "window-layout") {
        const ticket = subviewRequest.current;
        void windowLayoutScreens()
          .then((screens) => {
            if (subviewRequest.current !== ticket) return;
            if (screens.length > 0) setLayoutScreens(screens);
          })
          .catch(() => undefined);
      }
      if (view === "search-windows") {
        setWindowScope(WINDOW_SCOPE_ALL);
      }
      if (view === "processes") {
        const ticket = subviewRequest.current;
        setSubviewBusy(true);
        void processList()
          .then((rows) => {
            if (subviewRequest.current !== ticket) return;
            setProcesses(rows);
            setSubviewError(null);
          })
          .catch((error) => {
            if (subviewRequest.current !== ticket) return;
            setSubviewError(errorMessage(error));
          })
          .finally(() => {
            if (subviewRequest.current === ticket) setSubviewBusy(false);
          });
      }
      if (view === "uninstall") {
        const ticket = subviewRequest.current;
        setSubviewBusy(true);
        void uninstallList()
          .then((rows) => {
            if (subviewRequest.current !== ticket) return;
            setUninstallable(rows);
            setSubviewError(null);
          })
          .catch((error) => {
            if (subviewRequest.current !== ticket) return;
            setSubviewError(errorMessage(error));
          })
          .finally(() => {
            if (subviewRequest.current === ticket) setSubviewBusy(false);
          });
      }
      if (view === "packages") {
        const ticket = subviewRequest.current;
        setSubviewBusy(true);
        void packagesTasks()
          .then((tasks) => setPackageTasks(tasks))
          .catch(() => undefined);
        void packagesSnapshot()
          .then((snapshot) => {
            if (subviewRequest.current !== ticket) return;
            setPackageRows(snapshot.rows);
            setPackageManagers(snapshot.providers);
            setPackageCleanup(snapshot.cleanupBytes);
            setSubviewError(null);
          })
          .catch((error) => {
            if (subviewRequest.current !== ticket) return;
            setSubviewError(errorMessage(error));
          })
          .finally(() => {
            if (subviewRequest.current === ticket) setSubviewBusy(false);
          });
      }
      if (view === "apple-shortcuts") {
        const ticket = subviewRequest.current;
        setSubviewBusy(true);
        setSubviewError(null);
        void appleShortcutsList()
          .then((rows) => {
            if (subviewRequest.current !== ticket) return;
            setAppleShortcutsRaw(rows);
            setSubviewError(null);
          })
          .catch((error) => {
            if (subviewRequest.current !== ticket) return;
            setSubviewError(errorMessage(error));
          })
          .finally(() => {
            if (subviewRequest.current === ticket) setSubviewBusy(false);
          });
      }
      if (view === "powertoys") {
        const ticket = subviewRequest.current;
        setSubviewBusy(true);
        setSubviewError(null);
        void powertoysStatus()
          .then(async (nextStatus) => {
            if (subviewRequest.current !== ticket) return;
            setPowerToysStatusState(nextStatus);
            if (!nextStatus.supported || !nextStatus.installed) {
              setPowerToysModulesState([]);
              return;
            }
            const [modulesRaw, lsRaw] = await Promise.all([
              nextStatus.hasSettingsCli ? powertoysModules().catch(() => "[]") : Promise.resolve("[]"),
              nextStatus.hasLightSwitchCli
                ? powertoysLightSwitchStatus().catch(() => "{}")
                : Promise.resolve("{}"),
            ]);
            if (subviewRequest.current !== ticket) return;
            setPowerToysModulesState(parsePowerToysModules(modulesRaw));
            setPowerToysLightSwitchState(parseLightSwitchStatus(lsRaw));
          })
          .catch((error) => {
            if (subviewRequest.current !== ticket) return;
            setSubviewError(errorMessage(error));
          })
          .finally(() => {
            if (subviewRequest.current === ticket) setSubviewBusy(false);
          });
      }
      if (view === "bookmarks") {
        const ticket = subviewRequest.current;
        setSubviewBusy(true);
        void bookmarksSearch("")
          .then((rows) => {
            if (subviewRequest.current !== ticket) return;
            setBookmarkEntries(rows);
            setSubviewError(null);
          })
          .catch((error) => {
            if (subviewRequest.current !== ticket) return;
            setSubviewError(errorMessage(error));
          })
          .finally(() => {
            if (subviewRequest.current === ticket) setSubviewBusy(false);
          });
      }
      if (view === "browser") {
        const ticket = subviewRequest.current;
        setSubviewBusy(true);
        setSubviewError(null);
        void browserTabsSearch("", true)
          .then((rows) => {
            if (subviewRequest.current !== ticket) return;
            setBrowserTabEntries(rows);
            setSubviewError(null);
          })
          .catch((error) => {
            if (subviewRequest.current !== ticket) return;
            setBrowserTabEntries([]);
            setSubviewError(errorMessage(error));
          })
          .finally(() => {
            if (subviewRequest.current === ticket) setSubviewBusy(false);
          });
      }
      if (view === "snippets") {
        const ticket = subviewRequest.current;
        setSubviewBusy(true);
        void snippetList()
          .then((rows) => {
            if (subviewRequest.current !== ticket) return;
            setSnippets(rows);
            setSubviewError(null);
          })
          .catch((error) => {
            if (subviewRequest.current !== ticket) return;
            setSubviewError(errorMessage(error));
          })
          .finally(() => {
            if (subviewRequest.current === ticket) setSubviewBusy(false);
          });
      }
      if (view === "notes") {
        const ticket = subviewRequest.current;
        setSubviewBusy(true);
        void notesList()
          .then((rows) => {
            if (subviewRequest.current !== ticket) return;
            setNoteEntries(rows);
            setSubviewError(null);
          })
          .catch((error) => {
            if (subviewRequest.current !== ticket) return;
            setSubviewError(errorMessage(error));
          })
          .finally(() => {
            if (subviewRequest.current === ticket) setSubviewBusy(false);
          });
      }
      void toolsStatus()
        .then(setTools)
        .catch(() => setTools(null));
      focusInput();
    },
    [applyMode, clearFilePaging, focusInput, runClip],
  );

  /** Leaves a subview and drops everything it held. */
  const closeSubview = useCallback(() => {
    // An answer that is still on its way belongs to the page that is gone.
    subviewRequest.current += 1;
    landedSearchId.current = Number.MAX_SAFE_INTEGER;
    applyMode("root");
    setClips([]);
    clearFilePaging();
    setSnippets([]);
    setStoreRowCount(0);
    storePrimaryRef.current = null;
    setQuery("");
    setSubviewSelected(0);
    setSubviewError(null);
    setSubviewBusy(false);
    setStatus("");
    focusInput();
    void refreshHistory();
  }, [applyMode, clearFilePaging, focusInput, refreshHistory]);

  /**
   * The clipboard actions. Each one reads the row that is on screen the moment
   * it runs, through the very list the component renders from, so an index can
   * never address an entry the user does not see. `index` defaults to the
   * keyboard selection; a pointer row passes its own.
   */
  const restoreClipAt = useCallback(
    async (index: number) => {
      const clip = clipListRef.current[index]?.clip;
      if (!clip) return;
      // A second Enter before the first answer arrives would restore twice.
      const token = `${clip.id}:${clipList.length}:${index}`;
      if (!activationGuard.start(clip.id, token)) return;
      try {
        if (tools?.simulatedClipboard) {
          if (await runClip({ op: "restore", id: clip.id })) {
            notify(t("launcher.clipRestored"), "success");
          }
        } else {
          await clipRestoreAndPaste(clip.id);
        }
      } catch (error: unknown) {
        notify(errorMessage(error), "error");
      } finally {
        activationGuard.finish();
      }
    },
    [activationGuard, clipList.length, notify, runClip, tools?.simulatedClipboard],
  );

  const pinClipAt = useCallback(
    (index: number) => {
      const clip = clipListRef.current[index]?.clip;
      if (!clip) return;
      void runClip({ op: "pin", id: clip.id, pinned: !clip.pinned });
    },
    [runClip],
  );

  const removeClipAt = useCallback(
    (index: number) => {
      const clip = clipListRef.current[index]?.clip;
      if (!clip) return;
      void runClip({ op: "remove", id: clip.id });
    },
    [runClip],
  );

  /**
   * The pointer path to the same two actions. A row button hands over the
   * entry it drew, and the index is looked up in the list that is on screen:
   * a row the pointer went down on may already have moved.
   */
  const pinClip = useCallback(
    (clip: Clip) => pinClipAt(clipListRef.current.findIndex((row) => row.clip.id === clip.id)),
    [pinClipAt],
  );

  const removeClip = useCallback(
    (clip: Clip) => removeClipAt(clipListRef.current.findIndex((row) => row.clip.id === clip.id)),
    [removeClipAt],
  );

  const clearUnpinnedClips = useCallback(() => {
    void runClip({ op: "clear" });
  }, [runClip]);

  /**
   * Enter on the file page. A file is never opened from here: the injected
   * listing only says what exists, and opening a real file is a later,
   * explicitly allowed step. The row is resolved against the list on screen,
   * so a late answer that replaced the rows cannot preview a different path.
   */
  const previewFileAt = useCallback((index: number) => {
    const chosen = fileActivation(fileVisibleRef.current, index);
    if (!chosen) return;
    const row = chosen.row;
    setStatus(row.isDir ? t("launcher.dirPrefix", { path: row.path }) : row.path);
  }, []);

  const openFileAt = useCallback(
    (index: number) => {
      const chosen = fileActivation(fileVisibleRef.current, index);
      if (!chosen) return;
      const row = chosen.row;
      setStatus(row.isDir ? t("launcher.dirPrefix", { path: row.path }) : row.path);
      void fileOpen(row.path).catch((error: unknown) => {
        notify(errorMessage(error), "error");
      });
    },
    [notify],
  );

  const setLayoutDraft = useCallback((commandId: string, shortcut: string) => {
    setLayoutDrafts((prev) => ({ ...prev, [commandId]: shortcut }));
  }, []);

  const applyLayoutCommand = useCallback(
    (commandId: string, options?: { dryRun?: boolean }) => {
      if (!layoutPreviewEnabled) return;
      const dryRun = options?.dryRun ?? true;
      void windowLayoutApply({
        commandId,
        currentRect: { x: 0, y: 0, width: 800, height: 600 },
        screens: [],
        dryRun,
      }).catch((error) => notify(errorMessage(error), "error"));
    },
    [layoutPreviewEnabled, notify],
  );

  const previewLayoutCommand = useCallback(
    (commandId: string) => applyLayoutCommand(commandId, { dryRun: true }),
    [applyLayoutCommand],
  );

  const applyLayoutRealCommand = useCallback(
    (commandId: string) => applyLayoutCommand(commandId, { dryRun: false }),
    [applyLayoutCommand],
  );

  const expandSnippetAt = useCallback((index: number) => {
    const list = snippetListRef.current;
    if (list.length === 0) return;
    const chosen = list[clampSnippetSelection(index, list.length)];
    if (!chosen) return;
    void snippetExpand(chosen.snippet.keyword, true)
      .then(() => {
        notify(t("launcher.snippetCopied", { name: chosen.snippet.name }), "success");
      })
      .catch((error: unknown) => {
        notify(errorMessage(error), "error");
      });
  }, [notify]);

  const pinSelectedClip = useCallback(() => {
    if (modeRef.current !== "clipboard") return;
    pinClipAt(selectedRef.current);
  }, [pinClipAt]);

  const removeSelectedClip = useCallback(() => {
    if (modeRef.current !== "clipboard") return;
    removeClipAt(selectedRef.current);
  }, [removeClipAt]);

  useEffect(() => {
    if (mode !== "bookmarks") return;
    const ticket = ++subviewRequest.current;
    const timer = window.setTimeout(() => {
      setSubviewBusy(true);
      void bookmarksSearch(query)
        .then((rows) => {
          if (subviewRequest.current !== ticket) return;
          setBookmarkEntries(rows);
          setSubviewSelected(0);
          setSubviewError(null);
        })
        .catch((error) => {
          if (subviewRequest.current !== ticket) return;
          setSubviewError(errorMessage(error));
        })
        .finally(() => {
          if (subviewRequest.current === ticket) setSubviewBusy(false);
        });
    }, 80);
    return () => window.clearTimeout(timer);
  }, [mode, query]);

  useEffect(() => {
    if (mode !== "browser") return;
    const ticket = ++subviewRequest.current;
    const timer = window.setTimeout(() => {
      setSubviewBusy(true);
      void browserTabsSearch(query, false)
        .then((rows) => {
          if (subviewRequest.current !== ticket) return;
          setBrowserTabEntries(rows);
          setSubviewSelected(0);
          setSubviewError(null);
        })
        .catch((error) => {
          if (subviewRequest.current !== ticket) return;
          setBrowserTabEntries([]);
          setSubviewError(errorMessage(error));
        })
        .finally(() => {
          if (subviewRequest.current === ticket) setSubviewBusy(false);
        });
    }, 80);
    return () => window.clearTimeout(timer);
  }, [mode, query]);

  // The backend answers an activation of a builtin subview with an event, the
  // same way it does for the settings page. The listener lives here rather
  // than with the others because it needs the callbacks above.
  const recordEmojiUsed = useCallback(
    (char: string) => {
      const next = recordRecentEmoji(emojiRecent, char);
      setEmojiRecent(next);
      void settingsSet(EMOJI_RECENT_SETTING, JSON.stringify(next)).catch(() => undefined);
    },
    [emojiRecent],
  );

  const pasteEmojiAt = useCallback(
    (entry: EmojiEntry) => {
      const rendered = applySkinTone(entry.char, emojiSkinTone, entry.supportsSkinTone);
      recordEmojiUsed(entry.char);
      void clipWriteAndPaste(rendered)
        .then(() => {
          notify(t("emoji.pasted", { emoji: rendered }), "success");
        })
        .catch((error) => notify(errorMessage(error), "error"));
    },
    [emojiSkinTone, notify, recordEmojiUsed],
  );

  const copyEmojiAt = useCallback(
    (entry: EmojiEntry) => {
      const rendered = applySkinTone(entry.char, emojiSkinTone, entry.supportsSkinTone);
      recordEmojiUsed(entry.char);
      void clipWrite(rendered)
        .then(() => {
          notify(t("emoji.copied", { emoji: rendered }), "success");
          void hideWindow().catch(() => undefined);
        })
        .catch(() => {
          if (!navigator.clipboard?.writeText) {
            notify(t("emoji.copyFailed"), "error");
            return;
          }
          void navigator.clipboard
            .writeText(rendered)
            .then(() => {
              notify(t("emoji.copied", { emoji: rendered }), "success");
              void hideWindow().catch(() => undefined);
            })
            .catch(() => notify(t("emoji.copyFailed"), "error"));
        });
    },
    [emojiSkinTone, notify, recordEmojiUsed],
  );

  const activateEmojiAt = useCallback(
    (entry: EmojiEntry) => {
      if (emojiPrimaryAction === "copy") {
        copyEmojiAt(entry);
      } else {
        pasteEmojiAt(entry);
      }
    },
    [copyEmojiAt, emojiPrimaryAction, pasteEmojiAt],
  );

  const togglePinEmoji = useCallback(
    (entry: EmojiEntry) => {
      const wasPinned = emojiPinned.includes(entry.char);
      const next = togglePinnedEmoji(emojiPinned, entry.char);
      setEmojiPinned(next);
      void settingsSet(EMOJI_PINNED_SETTING, JSON.stringify(next)).catch(() => undefined);
      const rendered = applySkinTone(entry.char, emojiSkinTone, entry.supportsSkinTone);
      notify(t(wasPinned ? "emoji.unpinned" : "emoji.pinned", { emoji: rendered }), "success");
    },
    [emojiPinned, emojiSkinTone, notify],
  );

  const updateEmojiSkinTone = useCallback((tone: EmojiSkinTone) => {
    setEmojiSkinTone(tone);
    void settingsSet(EMOJI_SKIN_TONE_SETTING, tone).catch(() => undefined);
  }, []);

  const {
    killProcessAt, requestKillProcess, uninstallAppById, uninstallAppAt, requestUninstallApp,
  } = useSystemActions({
    processGroups, uninstallable, setProcesses, setUninstallable, notify, requestConfirm,
  });

  const readPackages = useCallback(() => {
    const ticket = subviewRequest.current;
    setSubviewBusy(true);
    void packagesTasks()
      .then((tasks) => setPackageTasks(tasks))
      .catch(() => undefined);
    void packagesSnapshot()
      .then((snapshot) => {
        if (subviewRequest.current !== ticket) return;
        setPackageRows(snapshot.rows);
        setPackageManagers(snapshot.providers);
        setPackageCleanup(snapshot.cleanupBytes);
        setSubviewError(null);
      })
      .catch((error) => {
        if (subviewRequest.current !== ticket) return;
        setSubviewError(errorMessage(error));
      })
      .finally(() => {
        if (subviewRequest.current === ticket) setSubviewBusy(false);
      });
  }, []);

  const buildPackageNotifyTemplates = useCallback(
    (): PackageNotifyTemplates => ({
      failedTitle: t("packages.notify.failedTitle"),
      failedBody: t("packages.notify.failedBody"),
      interactiveBody: t("packages.notify.interactiveBody"),
      batchDoneTitle: t("packages.notify.batchDoneTitle"),
      batchDoneBody: t("packages.notify.batchDoneBody"),
      batchPartialBody: t("packages.notify.batchPartialBody"),
    }),
    [],
  );

  const upgradePackageAt = useCallback(
    (entry: PackageRow) => {
      void packagesStart(
        "upgrade",
        entry.provider,
        entry.id,
        entry.name,
        entry.kind,
        entry.state,
        buildPackageNotifyTemplates(),
      )
        .then(() => {
          notify(t("packages.task.queuedNotice", { name: entry.name }), "info");
        })
        .catch((error) => notify(errorMessage(error), "error"));
    },
    [buildPackageNotifyTemplates, notify],
  );

  const upgradePackageInTerminal = useCallback(
    (entry: PackageRow) => {
      void packagesAction("upgrade", entry.provider, entry.id, entry.kind, entry.state)
        .then(() => {
          notify(t("packages.terminalOpened", { name: entry.name }), "info");
        })
        .catch((error) => notify(errorMessage(error), "error"));
    },
    [notify],
  );

  const upgradeAllPackages = useCallback(
    (provider: string) => {
      void packagesStart(
        "upgradeAll",
        provider,
        undefined,
        undefined,
        undefined,
        undefined,
        buildPackageNotifyTemplates(),
      )
        .then(() => {
          notify(t("packages.task.queuedAllNotice", { provider }), "info");
        })
        .catch((error) => notify(errorMessage(error), "error"));
    },
    [buildPackageNotifyTemplates, notify],
  );

  const cancelPackageTask = useCallback(
    (taskId: number) => {
      void packagesCancel(taskId).catch((error) => notify(errorMessage(error), "error"));
    },
    [notify],
  );

  const dismissPackageTask = useCallback(
    (taskId: number) => {
      void packagesDismissTask(taskId).catch((error) => notify(errorMessage(error), "error"));
    },
    [notify],
  );

  const diagnosePackages = useCallback(
    (provider: string) => {
      void packagesAction("diagnostics", provider)
        .then(() => {
          notify(t("packages.terminalOpenedCheck", { provider }), "info");
        })
        .catch((error) => notify(errorMessage(error), "error"));
    },
    [notify],
  );

  useEffect(() => {
    const subscriptions = [
      onEvent("launcher://clipboard-history", () => openSubview("clipboard")),
      onEvent("launcher://file-search", () => openSubview("files")),
      onEvent("launcher://file-contents", () => openSubview("file-contents")),
      onEvent("launcher://screenshots", () => openSubview("screenshots")),
      onEvent("launcher://search-windows", () => openSubview("search-windows")),
      onEvent("launcher://workspaces", () => openSubview("workspaces")),
      onEvent("launcher://snippets", () => openSubview("snippets")),
      onEvent("launcher://notes", () => openSubview("notes")),
      onEvent("notes://changed", () => {
        void notesList()
          .then((rows) => setNoteEntries(rows))
          .catch(() => undefined);
      }),
      onEvent("launcher://window-layout", () => openSubview("window-layout")),
      onEvent("launcher://bookmarks", () => openSubview("bookmarks")),
      onEvent("launcher://browser", () => openSubview("browser")),
      onEvent("launcher://settings-browser", () => openSettings("general")),
      onEvent("launcher://emoji", () => openSubview("emoji")),
      onEvent("launcher://apple-shortcuts", () => openSubview("apple-shortcuts")),
      onEvent("launcher://powertoys", () => openSubview("powertoys")),
      onEvent("launcher://kill-process", () => openSubview("processes")),
      onEvent("launcher://system-monitor", () => openSubview("processes")),
      onEvent("launcher://uninstall-app", () => openSubview("uninstall")),
      onEvent("launcher://packages", () => openSubview("packages")),
      onEvent<PackageTask[]>("packages://tasks", (tasks) => {
        setPackageTasks(tasks);
      }),
      onEvent<PackageTask>("packages://task-done", (task) => {
        if (task.status === "succeeded") {
          notify(t("packages.task.succeeded", { name: task.name }), "info");
          if (modeRef.current === "packages") {
            readPackages();
          }
        } else if (task.status === "failed") {
          notify(errorMessage(task.error ?? "error.packages.upgrade_failed"), "error");
        }
      }),
      onEvent("launcher://store", () => openSubview("store")),
      onEvent<SettingsSection>("launcher://settings-section", (section) =>
        openSettings(section),
      ),
      // A plugin asked for its preferences. The settings view opens on the
      // page that holds the plugin manager, and the manager opens the
      // preferences of the extension that asked.
      onEvent<{ extensionId: string }>("launcher://plugin-preferences", (payload) => {
        requestPluginPreferences(payload.extensionId);
        void settingsOpen("extension", payload.extensionId).catch(() => {
          openSettings("extensions");
        });
      }),
      onEvent<{ sessionId: string; clearSearchBar?: boolean }>(
        "launcher://pop-to-root",
        (payload) => {
          void pluginStop(payload.sessionId).catch(() => undefined);
          backToRoot();
          if (payload.clearSearchBar) {
            setQuery("");
          }
        },
      ),
      onEvent<{ key: string; value: string }>("settings://changed", (payload) => {
        if (
          payload.key === THEME_SETTING &&
          (payload.value === "auto" || payload.value === "light" || payload.value === "dark")
        ) {
          setTheme(payload.value);
        } else if (payload.key === LIGHT_THEME_SETTING) {
          setLightThemePreset(parseLightThemePreset(payload.value));
        } else if (payload.key === DARK_THEME_SETTING) {
          setDarkThemePreset(parseDarkThemePreset(payload.value));
        } else if (payload.key === HISTORY_SETTING) {
          setHistoryEnabled(payload.value !== "false");
        } else if (payload.key === ESCAPE_BEHAVIOR_SETTING) {
          setEscapeBehavior(parseEscapeBehavior(payload.value));
        } else if (payload.key === EMOJI_SKIN_TONE_SETTING) {
          setEmojiSkinTone(parseEmojiSkinTone(payload.value));
        } else if (payload.key === EMOJI_PRIMARY_ACTION_SETTING) {
          setEmojiPrimaryAction(parseEmojiPrimaryAction(payload.value));
        } else if (payload.key === EMOJI_PINNED_SETTING) {
          setEmojiPinned(parseEmojiList(payload.value, 64));
        } else if (payload.key === EMOJI_RECENT_SETTING) {
          setEmojiRecent(parseEmojiList(payload.value, 48));
        }
      }),
      onEvent<MaterialStatus>("settings://material-changed", (status) => {
        setMaterialStatus(status);
        setMaterial(status.effective);
        setMaterialEffective(status.effective);
        document.documentElement.dataset.material = status.effective;
      }),
    ];
    return () => {
      for (const subscription of subscriptions) {
        subscription.then((unlisten) => unlisten()).catch(() => undefined);
      }
    };
  }, [backToRoot, notify, openSubview, openSettings, readPackages]);

  const runResult = useCallback(
    async (result: SearchResult, via: ActivationVia = "pointer") => {
      // The row must still be part of what is on screen, and the panel must
      // still be the one that was shown. A key that was already on its way
      // when the panel went away, or a click on a row that a late answer has
      // replaced since the pointer went down, runs nothing.
      if (stale || searching || modeRef.current !== "root" || snapshot?.sequence !== searchSequence.current()) return;
      const resolved =
        via === "pointer"
          ? resolvePointerActivation(
              {
                results,
                visible: isVisible(),
                generation: generationRef.current,
                resultsGeneration: resultsMetaRef.current.generation,
              },
              result,
            )
          : resolveRootActivation({
              results,
              selected,
              query,
              resultsQuery,
              searching,
              visible: isVisible(),
              generation: generationRef.current,
              resultsGeneration: resultsMetaRef.current.generation,
              via: "keyboard",
            });
      if (!resolved || resolved.id !== result.id) return;
      if (via === "pointer") setHomeCursor(resolved.id);
      const generation = generationRef.current;
      const token = `${resultsMetaRef.current.sequence}:${generation}`;
      if (!activationGuard.start(resolved.id, token)) return;
      try {
        if (isFallbackResult(resolved)) {
          const directUrl = directUrlForResult(resolved);
          if (directUrl) {
            await bookmarkOpen(directUrl)
              .then(() => {
                setQuery("");
                setSubviewSelected(0);
                void hideWindow().catch(() => undefined);
              })
              .catch((error) => notify(errorMessage(error), "error"));
            return;
          }
          const subview = fallbackSubviewForId(resolved.id);
          if (subview) {
            const savedQuery = query;
            openSubview(subview);
            setQuery(savedQuery);
          }
          return;
        }
        if (resolved.id.startsWith(CALC_HISTORY_ID_PREFIX)) {
          const answer = parseCalculatorAnswer(resolved.title);
          if (resolved.subtitle) {
            recordCalcHistory(resolved.subtitle, answer);
            setHistoryVersion(value => value + 1);
          }
          await clipWriteAndPasteIfFocused(answer)
            .then((pasted) => {
              if (!pasted) {
                notify(t("action.resultCopied"), "success");
              }
            })
            .catch(() => {
              void clipWrite(answer)
                .then(() => notify(t("action.resultCopied"), "success"))
                .catch(() => {
                  if (!navigator.clipboard?.writeText) return;
                  void navigator.clipboard
                    .writeText(answer)
                    .then(() => notify(t("action.resultCopied"), "success"))
                    .catch((error: unknown) => notify(errorMessage(error), "error"));
                });
            });
          return;
        }
        if (isParameterizedQuickLink(resolved)) {
          activateQuickLink(resolved);
          return;
        }
        if (quickLinkTargetRef.current) {
          clearQuickLink();
        }
        // A snippet answers a search with its own text: the keyword is
        // expanded and written to the clipboard. The body of the snippet is
        // never part of the row, so nothing but the keyword travels here.
        if (resolved.kind === "snippet") {
          const keyword = resolved.subtitle ?? "";
          if (keyword.trim() === "") return;
          await snippetExpand(keyword, true)
            .then(() => {
              notify(t("launcher.snippetCopied", { name: resolved.title }), "success");
            })
            .catch((error: unknown) => {
              notify(errorMessage(error), "error");
            });
          return;
        }
        if (resolved.kind === "file") {
          const filePath = resolved.id.startsWith("file:") ? resolved.id.slice(5) : resolved.id;
          if (filePath.trim() === "") return;
          await fileOpen(filePath);
          return;
        }
        if (resolved.kind === "calculator" && resolved.subtitle) {
          recordCalcHistory(resolved.subtitle, parseCalculatorAnswer(resolved.title));
        }
        // The query travels with the command: the backend decides whether it
        // belongs in the history.
        const activation = await activate(resolved.id, query);
        if (activation.kind === "confirmation") return;
        if (activation.sessionId) {
          // Whatever was waiting for the previous session is not this one.
          pluginSearch.drop();
          sessionIdRef.current = activation.sessionId;
          setSessionId(activation.sessionId);
          applyMode("plugin");
          setQuery("");
          setSubviewSelected(0);
        } else if (activation.kind === "calculator" && !activation.hidden) {
          notify(t("action.resultCopied"), "success");
        } else if (!activation.hidden) {
          setQuery("");
          setSubviewSelected(0);
          void refreshHistory();
        }
      } catch (error: unknown) {
        if (isVisible() && generationRef.current === generation && modeRef.current === "root") {
          notify(errorMessage(error), "error");
        }
      } finally {
        activationGuard.finish();
      }
    },
    [
      activateQuickLink,
      activationGuard,
      applyMode,
      clearQuickLink,
      isVisible,
      notify,
      openSubview,
      pluginSearch,
      query,
      refreshHistory,
      results,
      resultsQuery,
      snapshot,
      searchSequence,
      stale,
      searching,
      selected,
    ],
  );

  /**
   * Opens the quick link whose parameter input is filled in. This is the one
   * place that turns the template and the typed value into a URL: Enter, the
   * footer and the panel's first item all end up here, so they open exactly
   * what the "copy URL" action copies.
   */
  const submitQuickLink = useCallback(async () => {
    const target = quickLinkTarget;
    if (!target || !target.subtitle) return;
    if (!isVisible() || stale || searching || results[selected]?.id !== target.id) return;
    if (!activationGuard.start(target.id, resultsMetaRef.current.sequence)) return;
    const targetUrl = applyQuickLinkPlaceholder(target.subtitle, quickLinkArg);
    try {
      await bookmarkOpen(targetUrl);
      clearQuickLink();
      setQuery("");
      setSubviewSelected(0);
      void refreshHistory();
    } catch (error: unknown) {
      notify(errorMessage(error), "error");
    } finally {
      activationGuard.finish();
    }
  }, [
    activationGuard,
    clearQuickLink,
    isVisible,
    notify,
    quickLinkArg,
    quickLinkTarget,
    refreshHistory,
    results,
    searching,
    selected,
    stale,
  ]);

  const runPrimary = useCallback(async () => {
    if (mode === "root") {
      if (quickLinkTarget && quickLinkTarget.subtitle) {
        await submitQuickLink();
        return;
      }
      // A snippet that was expanded into the search field owns the key: the
      // text in the field *is* the snippet, so Enter copies what the user
      // sees instead of running a row of the list.
      const armed = inlineSnippet.current;
      if (armed && armed.text === query) {
        void clipWrite(query)
          .then(() => {
            notify(t("launcher.snippetCopied", { name: armed.name }), "success");
          })
          .catch((error: unknown) => {
            notify(errorMessage(error), "error");
          });
        return;
      }
      // Never run a result that belongs to an older query: fast typing plus
      // Enter used to launch whatever was selected before the search settled.
      // The decision itself is made by `runResult`, which knows whether the
      // highlighted row may still be executed.
      const result = results[selected];
      if (!result) return;
      await runResult(result, "keyboard");
      return;
    }

    if (desktopMode) {
      const entry = desktopSearch.rows[selected];
      if (entry) await desktopSearch.run(entry.id);
      return;
    }

    if (mode === "clipboard") {
      await restoreClipAt(selectedRef.current);
      return;
    }

    if (mode === "files") {
      openFileAt(selectedRef.current);
      return;
    }

    if (mode === "snippets") {
      expandSnippetAt(selectedRef.current);
      return;
    }

    if (mode === "notes") {
      const entry = noteVisible[selectedRef.current];
      if (entry) {
        void noteOpen(entry.id).catch((error) =>
          notify(errorMessage(error), "error"),
        );
      } else {
        void noteCreate("")
          .then((created) => noteOpen(created.id))
          .catch((error) => notify(errorMessage(error), "error"));
      }
      return;
    }

    if (mode === "window-layout") {
      if (!layoutPreviewEnabled) return;
      const preset = layoutVisiblePresets[selectedRef.current];
      if (preset) {
        applyLayoutCommand(preset.id, { dryRun: true });
      }
      return;
    }

    if (mode === "bookmarks") {
      const entry = bookmarkVisibleEntries[selectedRef.current];
      if (entry) {
        void bookmarkOpen(entry.bookmark.url).catch((error) =>
          notify(errorMessage(error), "error"),
        );
      }
      return;
    }

    if (mode === "browser") {
      const entry = browserTabEntries[selectedRef.current];
      if (entry) {
        void browserTabActivate(entry.hostId, entry.id).catch((error) =>
          notify(errorMessage(error), "error"),
        );
      }
      return;
    }

    if (mode === "emoji") {
      const entry = emojiEntries[selectedRef.current];
      if (entry) {
        activateEmojiAt(entry);
      }
      return;
    }

    if (mode === "apple-shortcuts") {
      const entry = appleShortcutEntries[selectedRef.current];
      if (entry) {
        void appleShortcutsRun(entry.name)
          .then(() => {
            notify(t("appleShortcuts.runStarted", { name: entry.name }), "success");
            void hideWindow();
          })
          .catch((error) => notify(errorMessage(error), "error"));
      }
      return;
    }

    if (mode === "processes") {
      const entry = processGroups[selectedRef.current];
      if (entry) {
        requestKillProcess(entry, false);
      }
      return;
    }

    if (mode === "uninstall") {
      const entry = uninstallEntries[selectedRef.current];
      if (entry) {
        requestUninstallApp(entry);
      }
      return;
    }

    if (mode === "packages") {
      const entry = packageEntries[selectedRef.current];
      if (entry) {
        upgradePackageAt(entry);
      }
      return;
    }

    if (mode === "store") {
      storePrimaryRef.current?.();
      return;
    }

    if (!sessionId) return;
    // A hidden panel dispatches nothing: the session was stopped with the
    // hide, and its items are a snapshot of the past.
    const item = resolvePluginActivation({ items, selected, visible: isVisible() });
    const action = item ? primaryAction(item) : null;
    const handler = action ? handlerOf(action, "onAction") : null;
    if (!handler) return;
    // The token is the tree that is on screen, so a double Enter on the same
    // row dispatches once.
    if (!activationGuard.start(handler, renderCount.current)) return;
    try {
      await pluginDispatch(sessionId, handler, []);
    } catch (error: unknown) {
      if (isVisible() && sessionIdRef.current === sessionId) notify(errorMessage(error), "error");
    } finally {
      activationGuard.finish();
    }
  }, [
    activationGuard,
    activateEmojiAt,
    applyLayoutCommand,
    bookmarkVisibleEntries,
    browserTabEntries,
    desktopMode,
    desktopSearch,
    emojiEntries,
    expandSnippetAt,
    isVisible,
    items,
    layoutPreviewEnabled,
    layoutVisiblePresets,
    mode,
    noteVisible,
    notify,
    openFileAt,
    packageEntries,
    appleShortcutEntries,
    processGroups,
    query,
    quickLinkTarget,
    restoreClipAt,
    results,
    runResult,
    selected,
    sessionId,
    submitQuickLink,
    requestKillProcess,
    requestUninstallApp,
    uninstallEntries,
    upgradePackageAt,
  ]);

  const escape = useCallback(async () => {
    const resolution = resolveEscapeAction({
      behavior: escapeBehavior,
      hasQuery: query.length > 0,
      hasQuickLinkTarget: Boolean(quickLinkTarget),
      mode,
      pluginDepth: tree ? navigationDepth(tree) : 0,
    });
    if (resolution === "cancel-quick-link") {
      cancelQuickLink();
      return;
    }
    if (resolution === "exit-settings") {
      applyMode("root");
      setStatus("");
      focusInput();
      return;
    }
    if (resolution === "clear-query") {
      setQuery("");
      if (desktopMode) setDesktopVisit((value) => value + 1);
      setSubviewSelected(0);
      focusInput();
      return;
    }
    if (resolution === "close-subview") {
      closeSubview();
      return;
    }
    if (resolution === "plugin-pop" && sessionId) {
      await pluginPop(sessionId).catch(() => undefined);
      return;
    }
    if (resolution === "plugin-back" && sessionId) {
      await pluginStop(sessionId).catch(() => undefined);
      backToRoot();
      return;
    }
    if (resolution === "plugin-close" && sessionId) {
      await pluginStop(sessionId).catch(() => undefined);
    }
    await hideWindow().catch(() => undefined);
  }, [
    applyMode,
    backToRoot,
    cancelQuickLink,
    closeSubview,
    desktopMode,
    escapeBehavior,
    focusInput,
    mode,
    query.length,
    quickLinkTarget,
    sessionId,
    tree,
  ]);

  const navigateBack = useCallback(async () => {
    if (quickLinkTarget) {
      cancelQuickLink();
      return;
    }
    if (mode === "settings") {
      applyMode("root");
      setStatus("");
      focusInput();
      return;
    }
    if (isSubview(mode)) {
      closeSubview();
      return;
    }
    if (mode === "plugin" && sessionId) {
      const depth = tree ? navigationDepth(tree) : 0;
      if (depth > 1) {
        await pluginPop(sessionId).catch(() => undefined);
        return;
      }
      await pluginStop(sessionId).catch(() => undefined);
      backToRoot();
    }
  }, [
    applyMode,
    backToRoot,
    cancelQuickLink,
    closeSubview,
    focusInput,
    mode,
    quickLinkTarget,
    sessionId,
    tree,
  ]);

  const onKeyDown = useCallback(
    (event: PanelKeyEvent) => {
      if (
        (event.metaKey || event.ctrlKey) &&
        !event.shiftKey &&
        !event.altKey &&
        !event.repeat &&
        !isComposingEvent(event) &&
        event.key === ","
      ) {
        event.preventDefault();
        if (mode === "settings") {
          applyMode("root");
        } else {
          // The settings live in their own window. The in-panel view stays
          // as the fallback for when that window cannot be opened.
          openSettings();
        }
        return;
      }
      if (mode === "settings") {
        // Escape must not cancel an IME candidate window.
        if (event.key === "Escape" && !isComposingEvent(event)) {
          event.preventDefault();
          void escape();
        }
        return;
      }
      if (
        event.key === "Backspace" &&
        !event.metaKey &&
        !event.ctrlKey &&
        !event.altKey &&
        !event.shiftKey &&
        !composing &&
        !isComposingEvent(event)
      ) {
        const target = event.target;
        const inOtherEditable =
          target instanceof HTMLElement &&
          target !== inputRef.current &&
          (target.tagName === "INPUT" ||
            target.tagName === "TEXTAREA" ||
            target.tagName === "SELECT" ||
            target.isContentEditable);
        const backAction = resolveEmptyBackspaceAction({
          mode,
          hasQuery: query.length > 0,
          pluginDepth: tree ? navigationDepth(tree) : 0,
          inOtherEditable,
        });
        if (backAction === "close-subview") {
          event.preventDefault();
          closeSubview();
          return;
        }
        if (backAction === "plugin-pop" || backAction === "plugin-back") {
          event.preventDefault();
          void navigateBack();
          return;
        }
      }
      if (isSubview(mode)) {
        // An IME candidate window owns the key while it is open.
        if (composing || isComposingEvent(event)) return;
        if (
          mode === "files" &&
          (event.metaKey || event.ctrlKey) &&
          !event.shiftKey &&
          !event.altKey &&
          !event.repeat &&
          event.key === "Enter"
        ) {
          const chosen = fileActivation(fileVisibleRef.current, selectedRef.current);
          if (chosen) {
            event.preventDefault();
            void fileReveal(chosen.row.path).catch((error: unknown) => {
              notify(errorMessage(error), "error");
            });
            return;
          }
        }
        if (
          mode === "files" &&
          (event.metaKey || event.ctrlKey) &&
          event.shiftKey &&
          !event.altKey &&
          !event.repeat &&
          event.key.toLowerCase() === "c"
        ) {
          const chosen = fileActivation(fileVisibleRef.current, selectedRef.current);
          if (chosen) {
            event.preventDefault();
            void clipWrite(chosen.row.path)
              .then(() => notify(t("files.action.pathCopied"), "success"))
              .catch((error: unknown) => notify(errorMessage(error), "error"));
            return;
          }
        }
        if (
          mode === "emoji" &&
          event.key === "ArrowLeft" &&
          !event.metaKey &&
          !event.ctrlKey &&
          !event.altKey &&
          !event.shiftKey
        ) {
          event.preventDefault();
          setSubviewSelected((current) => moveEmojiGridSelection(emojiSections, current, "left"));
          setNavigation((n) => n + 1);
          return;
        }
        if (
          mode === "emoji" &&
          event.key === "ArrowRight" &&
          !event.metaKey &&
          !event.ctrlKey &&
          !event.altKey &&
          !event.shiftKey
        ) {
          event.preventDefault();
          setSubviewSelected((current) => moveEmojiGridSelection(emojiSections, current, "right"));
          setNavigation((n) => n + 1);
          return;
        }
        const shortcut = subviewKeyAction(mode, event);
        if (shortcut === "pin") {
          event.preventDefault();
          pinSelectedClip();
          return;
        }
        if (shortcut === "remove") {
          event.preventDefault();
          removeSelectedClip();
          return;
        }
      }
      if (mode === "root" && !stale && !searching && event.key === "Tab" && !composing && !isComposingEvent(event)) {
        if (quickLinkTarget) {
          event.preventDefault();
          if (event.shiftKey) {
            cancelQuickLink();
          }
          return;
        }
        if (!event.shiftKey) {
          const activeRow = results[selected] ?? null;
          if (isParameterizedQuickLink(activeRow)) {
            event.preventDefault();
            activateQuickLink(activeRow);
            return;
          }
        }
      }
      if ((mode === "root" || desktopMode) && !quickLinkTarget && !composing && !isComposingEvent(event)
        && !event.ctrlKey && !event.metaKey && !event.shiftKey && !event.altKey
        && (desktopMode || (!stale && !searching)) && rowCount > 0
        && (event.key === "PageDown" || event.key === "PageUp" ||
            (!query && (event.key === "Home" || event.key === "End")))) {
        event.preventDefault();
        const page = Math.max(1, Math.floor(((listRef.current?.clientHeight ?? 400) - 56) / 39));
        const index = event.key === "Home" ? 0 : event.key === "End" ? rowCount - 1
          : Math.min(rowCount - 1, Math.max(0, selected + (event.key === "PageDown" ? page : -page)));
        if (desktopMode) {
          const row = desktopSearch.rows[index];
          if (row) desktopSearch.select(row.id);
        } else {
          selectHome(index);
        }
        setNavigation(n => n + 1);
        return;
      }
      const action = keyAction(
        {
          key: event.key,
          keyCode: (event as { keyCode?: number }).keyCode ?? 0,
          metaKey: event.metaKey,
          ctrlKey: event.ctrlKey,
          shiftKey: event.shiftKey,
          altKey: event.altKey,
          repeat: event.repeat,
          nativeEvent: { isComposing: isComposingEvent(event) },
        },
        composing,
      );
      if (action === "move-down") {
        if (mode === "root" && quickLinkTarget) {
          if (quickLinkArg.length > 0) return;
          event.preventDefault();
          cancelQuickLink();
          move(1);
          return;
        }
        event.preventDefault();
        if (mode === "emoji") {
          setSubviewSelected((current) => moveEmojiGridSelection(emojiSections, current, "down"));
          setNavigation((n) => n + 1);
          return;
        }
        move(1);
      } else if (action === "move-up") {
        if (mode === "root" && quickLinkTarget) {
          if (quickLinkArg.length > 0) return;
          event.preventDefault();
          cancelQuickLink();
          move(-1);
          return;
        }
        event.preventDefault();
        if (mode === "emoji") {
          setSubviewSelected((current) => moveEmojiGridSelection(emojiSections, current, "up"));
          setNavigation((n) => n + 1);
          return;
        }
        move(-1);
      } else if (action === "run") {
        event.preventDefault();
        void runPrimary();
      } else if (action === "escape") {
        event.preventDefault();
        void escape();
      }
    },
    [
      activateQuickLink,
      applyMode,
      cancelQuickLink,
      closeSubview,
      composing,
      desktopMode,
      desktopSearch,
      emojiSections,
      escape,
      mode,
      move,
      navigateBack,
      notify,
      openSettings,
      pinSelectedClip,
      query, rowCount, searching, selectHome, stale,

      quickLinkArg.length,
      quickLinkTarget,
      removeSelectedClip,
      results,
      runPrimary,
      selected,
      tree,
    ],
  );

  const dispatchPluginSearch = useCallback((id: string, handler: string, value: string) => {
    const send = (text: string) => {
      void pluginDispatch(id, handler, [text])
        .catch(() => undefined)
        .then(() => {
          // The session may have ended while the dispatch was on its way: a
          // waiting value must not be sent to a runtime that is gone.
          if (sessionIdRef.current !== id) {
            pluginSearch.drop();
            return;
          }
          const next = pluginSearch.settle();
          if (next !== null) send(next);
        });
    };
    send(value);
  }, [pluginSearch]);

  const setQueryValue = useCallback(
    (value: string) => {
      if (quickLinkTargetRef.current) {
        clearQuickLink();
      }
      setQuery(value);
      if (desktopMode) setDesktopVisit((version) => version + 1);
      setSubviewSelected(0);
      if (mode === "plugin" && sessionId) {
        const handler = searchHandler(root);
        if (!handler) return;
        const send = pluginSearch.submit(value);
        if (send === null) return;
        dispatchPluginSearch(sessionId, handler, send);
      }
    },
    [clearQuickLink, desktopMode, dispatchPluginSearch, mode, pluginSearch, root, sessionId],
  );

  const openPackagesView = useCallback(
    (initialQuery = "") => {
      openSubview("packages");
      if (initialQuery) setQueryValue(initialQuery);
    },
    [openSubview, setQueryValue],
  );

  const closeSettings = useCallback(() => {
    applyMode("root");
    setStatus("");
    void refreshHistory();
    focusInput();
  }, [applyMode, focusInput, refreshHistory]);

  const changeTheme = useCallback((value: Theme) => {
    setTheme(value);
  }, []);

  const changeHistoryEnabled = useCallback((enabled: boolean) => {
    setHistoryEnabled(enabled);
  }, []);

  const changeMaterial = useCallback(
    (value: Material) => {
      setMaterial(value);
      void panelMaterialSet(
        value,
        themeBackgroundColor(resolvedTheme, lightThemePreset, darkThemePreset),
      )
        .then((status) => {
          // The backend may fall back to the solid panel.
          setMaterialStatus(status);
          setMaterialEffective(status.effective);
          document.documentElement.dataset.material = status.effective;
        })
        .catch(() => setMaterialEffective("solid"));
    },
    [resolvedTheme, lightThemePreset, darkThemePreset],
  );

  const placeholder =
    desktopMode ? t(DESKTOP_SEARCH_VIEWS[desktopMode].placeholder) :
    mode === "plugin" && root
      ? textProp(root, "searchBarPlaceholder") || t("launcher.placeholder.plugin")
      : mode === "clipboard"
        ? t("launcher.placeholder.clipboard")
        : mode === "files"
          ? t("launcher.placeholder.files")
          : mode === "snippets"
            ? t("launcher.placeholder.snippets")
            : mode === "notes"
              ? t("launcher.placeholder.notes")
            : mode === "window-layout"
              ? t("launcher.placeholder.windowLayout")
              : mode === "bookmarks"
                ? t("launcher.placeholder.bookmarks")
              : mode === "browser"
                ? t("launcher.placeholder.browser")
              : mode === "emoji"
                ? t("launcher.placeholder.emoji")
              : mode === "processes"
                ? t("launcher.placeholder.processes")
              : mode === "uninstall"
                ? t("launcher.placeholder.uninstall")
              : mode === "packages"
                ? t("launcher.placeholder.packages")
              : mode === "store"
                ? t("launcher.placeholder.store")
              : t("launcher.placeholder.root");

  const removeCalcHistoryEntry = useCallback((expression: string) => {
    removeCalcHistory(expression);
    setHistoryVersion(value => value + 1);
    setHomeCursor(null);
  }, []);

  const clearCalcHistoryEntries = useCallback(() => {
    clearCalcHistory();
    setHistoryVersion(value => value + 1);
    setHomeCursor(null);
  }, []);

  const visibleFavorites = useMemo(() => !resultsQuery.trim()
    ? results.filter(item => item.favorite).map(item => item.id) : [], [results, resultsQuery]);
  const reorderHome = useCallback((ids: string[]) => {
    const next = reorderVisible(favoriteIds, ids);
    if (next !== favoriteIds && !stale) reorderFavorites(next);
  }, [favoriteIds, reorderFavorites, stale]);

  return {
    mode,
    desktopSearch,
    openDesktopSearch: openSubview,
    windowScope,
    setWindowScope,
    navigation,
    continueFiles,
    openFileSearch: (path) => {
      openSubview("files");
      setQuery(path);
    },
    query,
    results,
    resultsQuery,
    searching,
    searchError,
    retrySearch: () => setIndexVersion((version) => version + 1),
    stale,
    selected,
    rowCount,
    icons,
    items,
    pluginRoot: root,
    tree,
    treeGeneration,
    sessionId,
    toasts,
    hasFocusedInput,
    previousAppName,
    confirmRequest,
    replyConfirm,
    pendingConfirm,
    replyPendingConfirm,
    history,
    historyEnabled,
    theme,
    material,
    materialEffective,
    materialStatus,
    platform,
    settingsSection,
    status,
    clipEntries: clips,
    clipTypeFilter,
    setClipTypeFilter,
    fileEntries: fileVisible,
    fileKindFilter,
    setFileKindFilter: changeFileKindFilter,
    fileHasMore: fileNextCursor !== null,
    fileLoadingMore,
    fileTotal,
    fileLoadMoreError,
    loadMoreFiles,
    retryLoadMoreFiles,
    homeFilesHasMore,
    homeFilesLoadingMore,
    homeFilesError,
    loadMoreHomeFiles,
    retryLoadMoreHomeFiles,
    snippetEntries: snippets,
    noteEntries,
    noteVisible,
    noteFilter,
    setNoteFilter,
    openNoteAt: (id?: string) => {
      void noteOpen(id).catch((error) => notify(errorMessage(error), "error"));
    },
    createNote: () => {
      void noteCreate("")
        .then((created) => noteOpen(created.id))
        .catch((error) => notify(errorMessage(error), "error"));
    },
    createDailyNote: () => {
      void noteCreateDaily(todayLocalDate())
        .then((created) => noteOpen(created.id))
        .catch((error) => notify(errorMessage(error), "error"));
    },
    togglePinNote: (id: string, pinned: boolean) => {
      void noteSetPinned(id, !pinned)
        .then((updated) => {
          setNoteEntries((prev) => {
            const next = prev.map((item) => (item.id === updated.id ? updated : item));
            next.sort((a, b) => Number(b.pinned) - Number(a.pinned) || b.updatedAt - a.updatedAt);
            return next;
          });
        })
        .catch((error) => notify(errorMessage(error), "error"));
    },
    deleteNote: (id: string) => {
      void noteDelete(id)
        .then(() => {
          setNoteEntries((prev) => prev.filter((item) => item.id !== id));
          notify(t("notes.notice.deleted"), "success");
        })
        .catch((error) => notify(errorMessage(error), "error"));
    },
    bookmarkEntries: bookmarkVisibleEntries,
    bookmarkBrowserFilter,
    setBookmarkBrowserFilter,
    bookmarkBrowserOptions,
    browserTabEntries,
    activateBrowserTab: (tab: BrowserTabMatch) => {
      void browserTabActivate(tab.hostId, tab.id).catch((error) =>
        notify(errorMessage(error), "error"),
      );
    },
    closeBrowserTab: (tab: BrowserTabMatch) => {
      void browserTabClose(tab.hostId, tab.id)
        .then(() => {
          setBrowserTabEntries((prev) =>
            prev.filter((item) => !(item.hostId === tab.hostId && item.id === tab.id)),
          );
        })
        .catch((error) => notify(errorMessage(error), "error"));
    },
    emojiSections,
    emojiEntries,
    emojiLoading,
    emojiFilter,
    setEmojiFilter,
    emojiSkinTone,
    setEmojiSkinTone: updateEmojiSkinTone,
    emojiPrimaryAction,
    emojiPinned,
    activateEmojiAt,
    pasteEmojiAt,
    copyEmojiAt,
    togglePinEmoji,
    appleShortcutEntries,
    appleShortcutFolderOptions,
    appleShortcutFilter,
    setAppleShortcutFilter,
    runAppleShortcut: (name: string) => {
      void appleShortcutsRun(name)
        .then(() => {
          notify(t("appleShortcuts.runStarted", { name }), "success");
          void hideWindow();
        })
        .catch((error) => notify(errorMessage(error), "error"));
    },
    viewAppleShortcut: (name: string) => {
      void appleShortcutsView(name)
        .then(() => void hideWindow())
        .catch((error) => notify(errorMessage(error), "error"));
    },
    powerToysStatus: powerToysStatusState,
    powerToysLightSwitch: powerToysLightSwitchState,
    powerToysModules: powerToysModulesState,
    powerToysBusyId,
    refreshPowerToys: () => {
      void powertoysStatus()
        .then(async (nextStatus) => {
          setPowerToysStatusState(nextStatus);
          if (!nextStatus.supported || !nextStatus.installed) {
            setPowerToysModulesState([]);
            return;
          }
          const [modulesRaw, lsRaw] = await Promise.all([
            nextStatus.hasSettingsCli ? powertoysModules().catch(() => "[]") : Promise.resolve("[]"),
            nextStatus.hasLightSwitchCli
              ? powertoysLightSwitchStatus().catch(() => "{}")
              : Promise.resolve("{}"),
          ]);
          setPowerToysModulesState(parsePowerToysModules(modulesRaw));
          setPowerToysLightSwitchState(parseLightSwitchStatus(lsRaw));
        })
        .catch((error) => notify(errorMessage(error), "error"));
    },
    openPowerToysDownload: (url: string) => {
      void bookmarkOpen(url).catch((error) => notify(errorMessage(error), "error"));
    },
    togglePowerToysLightSwitch: () => {
      setPowerToysBusyId("light-switch-toggle");
      void powertoysLightSwitchToggle()
        .then(async () => {
          notify(t("powertoys.lightSwitch.toggled"), "success");
          const lsRaw = await powertoysLightSwitchStatus().catch(() => "{}");
          setPowerToysLightSwitchState(parseLightSwitchStatus(lsRaw));
        })
        .catch((error) => notify(errorMessage(error), "error"))
        .finally(() => setPowerToysBusyId(null));
    },
    setPowerToysLightSwitchMode: (nextMode: PowerToysLightSwitchMode) => {
      setPowerToysBusyId("light-switch-mode");
      setPowerToysLightSwitchState((prev) => ({
        ...prev,
        mode: nextMode,
        enabled: nextMode !== "Off",
      }));
      void powertoysLightSwitchSetMode(nextMode)
        .then(() => notify(t("powertoys.lightSwitch.modeUpdated"), "success"))
        .catch((error) => notify(errorMessage(error), "error"))
        .finally(() => setPowerToysBusyId(null));
    },
    togglePowerToysModule: (moduleId: string, enabled: boolean) => {
      setPowerToysBusyId(moduleId);
      setPowerToysModulesState((prev) =>
        prev.map((mod) => (mod.id === moduleId ? { ...mod, enabled } : mod)),
      );
      void powertoysSetModuleEnabled(moduleId, enabled)
        .then(() => notify(t("powertoys.modules.updated"), "success"))
        .catch((error) => {
          setPowerToysModulesState((prev) =>
            prev.map((mod) => (mod.id === moduleId ? { ...mod, enabled: !enabled } : mod)),
          );
          notify(errorMessage(error), "error");
        })
        .finally(() => setPowerToysBusyId(null));
    },
    processGroups,
    processSort,
    setProcessSort,
    killProcessAt,
    requestKillProcess,
    metrics,
    metricsError,
    uninstallEntries,
    uninstallAppAt,
    uninstallAppById,
    requestUninstallApp,
    packageEntries,
    allPackageRows: packageRows,
    favoriteIds: visibleFavorites,
    toggleFavorite,
    reorderFavorites: reorderHome,
    packageProviders: packageManagers,
    packageCleanupBytes: packageCleanup,
    packageTasks,
    refreshPackages: readPackages,
    openPackagesView,
    packageFilter,
    setPackageFilter,
    upgradePackageAt,
    upgradePackageInTerminal,
    upgradeAllPackages,
    cancelPackageTask,
    dismissPackageTask,
    diagnosePackages,
    layoutPreviewEnabled,
    layoutGroupFilter,
    setLayoutGroupFilter,
    layoutVisiblePresets,
    layoutScreens,
    applyLayoutCommand,
    previewLayoutCommand,
    applyLayoutRealCommand,
    layoutDrafts,
    setLayoutDraft,
    expandSnippetAt,
    fileRequestId: subviewSearchId.current,
    subviewBusy,
    subviewError,
    subviewIndexed: tools?.files ?? 0,
    fileAuthorizedRoots: tools?.authorizedRoots,
    fileTruncated: Boolean(tools?.truncated),
    subviewMemory: tools?.memory ?? false,
    restoreClipAt,
    pinClip,
    removeClip,
    clearUnpinnedClips,
    previewFileAt,
    openFileAt,
    inputRef,
    listRef,
    quickLinkTarget,
    quickLinkArg,
    quickLinkInputRef,
    setQuickLinkArg,
    submitQuickLink,
    activateQuickLink,
    cancelQuickLink,
    setQueryValue,
    setSelected: mode === "root" ? selectHome : setSubviewSelected,
    move,
    runResult,
    runPrimary,
    removeCalcHistoryEntry,
    clearCalcHistoryEntries,
    escape,
    navigateBack,
    storeRowCount,
    registerStoreBridge,
    onKeyDown,
    onCompositionStart: () => setComposing(true),
    onCompositionEnd: () => setComposing(false),
    requestIcon,
    notify,
    pushToast,
    refreshHistory,
    openSettings,
    closeSettings,
    changeTheme,
    changeHistoryEnabled,
    changeMaterial,
    focusInput,
    placeholder,
  };
}
