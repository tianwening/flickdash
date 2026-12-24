//! The controller of the launcher panel.
//!
//! Everything that is not a view lives here: the search, the session of a
//! plugin, the window events and the keyboard handling. The views receive
//! the state and the actions through properties, so a different view can be
//! used without touching the logic.

import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { RefObject } from "react";

import { errorMessage, t, translateText } from "../i18n/i18n";
import {
  activate,
  bookmarkOpen,
  bookmarksSearch,
  clipHistory,
  commandIcon,
  diagnostics,
  fileSearch,
  historyList,
  hideWindow,
  onEvent,
  panelMaterial,
  panelMaterialApply,
  panelMaterialSet,
  pluginDispatch,
  pluginPop,
  pluginStop,
  pluginConfirmReply,
  reportReady,
  search,
  setKeepAlive,
  settingsGet,
  settingsOpen,
  shownGeneration,
  snippetExpand,
  snippetList,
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
import { keyAction, nextIndex } from "../launcher/keyboard";
import { isTextEntryElement, shouldKeepAlive } from "../launcher/keepAlive";
import { applyQuickLinkPlaceholder, isParameterizedQuickLink } from "../lib/quicklink";
import { mergeSnippetResults } from "../lib/snippetSearch";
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
  HISTORY_SETTING,
  MATERIAL_SETTING,
  PANEL_BACKGROUND,
  THEME_SETTING,
  resolveTheme,
  type Material,
  type Theme,
} from "../settings/settings";
import {
  clampSelection as clampClipSelection,
  clipRows,
} from "../components/ClipboardHistory";
import {
  activation as fileActivation,
  fileRows,
  type FileRow,
} from "../components/FileSearch";
import {
  clampSelection as clampSnippetSelection,
  snippetRows,
} from "../components/SnippetsView";
import { layoutPresets } from "../components/WindowLayoutView";
import type { BookmarkMatchItem } from "../lib/bookmarks";
import { requestPluginPreferences } from "../plugin/pluginPreferencesTarget";
import { acceptRows, subviewKeyAction, type Subview } from "../launcher/subviews";
import { createToastQueue, dismissToast, pushToast as queueToast } from "../launcher/toasts";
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
  preventDefault: () => void;
  /** Set while an input method editor is choosing a candidate. */
  isComposing?: boolean;
  nativeEvent?: { isComposing?: boolean };
}

/** True while an input method editor owns the key. */
export function isComposingEvent(event: PanelKeyEvent): boolean {
  return event.nativeEvent?.isComposing ?? event.isComposing ?? false;
}

/** The pages of the settings view. */
export type SettingsSection =
  | "general"
  | "commands"
  | "extensions"
  | "clipboard"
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

export interface Toast extends ToastPayload {
  id: number;
}

interface ShownPayload {
  generation: number;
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
  searching: boolean;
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
  confirmRequest: ConfirmRequest | null;
  replyConfirm: (confirmed: boolean) => void;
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
  /** The request the file page is waiting for, so a late answer is dropped. */
  fileRequestId: number;
  subviewBusy: boolean;
  subviewError: string | null;
  /** How many files the injected listing holds. */
  subviewIndexed: number;
  /** True when the clipboard runs in memory mode and a history exists. */
  subviewMemory: boolean;
  /** Enter on the clipboard page: back into the in-memory clipboard. */
  restoreClipAt: (index: number) => Promise<void>;
  pinClip: (clip: Clip) => void;
  removeClip: (clip: Clip) => void;
  clearUnpinnedClips: () => void;
  /** Enter on the file page: show the path of the row. A file is never opened. */
  previewFileAt: (index: number) => void;
  snippetEntries: Snippet[];
  bookmarkEntries: BookmarkMatchItem[];
  layoutPreviewEnabled: boolean;
  layoutDrafts: Record<string, string>;
  setLayoutDraft: (commandId: string, shortcut: string) => void;
  expandSnippetAt: (index: number) => void;
  inputRef: RefObject<HTMLInputElement | null>;
  listRef: RefObject<HTMLDivElement | null>;
  quickLinkTarget: SearchResult | null;
  quickLinkArg: string;
  quickLinkInputRef: RefObject<HTMLInputElement | null>;
  setQuickLinkArg: (value: string) => void;
  setQueryValue: (value: string) => void;
  setSelected: (index: number) => void;
  move: (delta: number) => void;
  /**
   * Runs a result row. `via` says how the activation was asked for: the
   * keyboard has to wait for the results of the text that is in the input
   * field, a pointer press aims at a row the user can see.
   */
  runResult: (result: SearchResult, via?: ActivationVia) => Promise<void>;
  runPrimary: () => Promise<void>;
  escape: () => Promise<void>;
  onKeyDown: (event: PanelKeyEvent) => void;
  onCompositionStart: () => void;
  onCompositionEnd: () => void;
  requestIcon: (result: SearchResult) => void;
  notify: (message: string, style?: "info" | "error" | "warning") => void;
  pushToast: (payload: ToastPayload) => void;
  refreshHistory: () => Promise<void>;
  /** Which page of the settings is asked for. */
  settingsSection: SettingsSection;
  openSettings: (section?: SettingsSection) => void;
  closeSettings: () => void;
  changeTheme: (theme: Theme) => void;
  changeHistoryEnabled: (enabled: boolean) => void;
  changeMaterial: (material: Material) => void;
  focusInput: () => void;
  placeholder: string;
}

export function useLauncher(): LauncherController {
  const [query, setQuery] = useState("");
  const [results, setResults] = useState<SearchResult[]>([]);
  const [resultsQuery, setResultsQuery] = useState("");
  // The rows the backend sent, without the snippets that answer the query.
  // The rows on screen are the merge of the two, so the order of the
  // applications and the commands is the one the backend chose.
  const rawResultsRef = useRef<SearchResult[]>([]);
  const resultsQueryRef = useRef("");
  // The snippets the panel knows about. They are loaded when the root view
  // is entered, so a keyword typed into the main search field can answer
  // with a snippet.
  const [snippetIndex, setSnippetIndex] = useState<Snippet[]>([]);
  const snippetIndexRef = useRef<Snippet[]>([]);
  const [searching, setSearching] = useState(false);
  const [indexVersion, setIndexVersion] = useState(0);
  const [selected, setSelected] = useState(0);
  const [quickLinkTarget, setQuickLinkTarget] = useState<SearchResult | null>(null);
  const [quickLinkArg, setQuickLinkArg] = useState("");
  const [mode, setMode] = useState<LauncherMode>("root");
  const [sessionId, setSessionId] = useState<string | null>(null);
  const [tree, setTree] = useState<RenderTree | null>(null);
  // Counts render trees so an action panel can notice that the tree it was
  // built from is gone. It moves with `tree`, never on its own.
  const [treeGeneration, setTreeGeneration] = useState(0);
  const [toasts, setToasts] = useState<Toast[]>([]);
  const [confirmRequest, setConfirmRequest] = useState<ConfirmRequest | null>(null);
  const confirmRef = useRef<ConfirmRequest | null>(null);
  const [history, setHistory] = useState<HistoryView[]>([]);
  const [historyEnabled, setHistoryEnabled] = useState(true);
  const [theme, setTheme] = useState<Theme>("auto");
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
  const [fileEntries, setFileEntries] = useState<FileRow[]>([]);
  const [snippets, setSnippets] = useState<Snippet[]>([]);
  const [bookmarkEntries, setBookmarkEntries] = useState<BookmarkMatchItem[]>([]);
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
  const fileVisibleRef = useRef<ReturnType<typeof fileRows>>([]);
  const snippetListRef = useRef<ReturnType<typeof snippetRows>>([]);
  const inputRef = useRef<HTMLInputElement | null>(null);
  const quickLinkInputRef = useRef<HTMLInputElement | null>(null);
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
  const toastQueue = useRef(createToastQueue()).current;
  const toastList = useRef<Toast[]>([]);
  const toastTimers = useRef(new Map<number, number>());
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

  // The mode is read back by the asynchronous paths, which have to know what
  // is on screen the moment an answer lands, not what was rendered last. One
  // writer keeps the ref and the state together.
  const applyMode = useCallback((next: LauncherMode) => {
    modeRef.current = next;
    setMode(next);
  }, []);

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
        }, toastQueue.timeoutMs),
      );
    },
    [dropToastTimer, toastQueue, writeToasts],
  );

  const notify = useCallback(
    (message: string, style: "info" | "error" | "warning" = "info") => {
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

  const replyConfirm = useCallback((confirmed: boolean) => {
    const current = confirmRef.current;
    confirmRef.current = null;
    setConfirmRequest(null);
    if (!current) return;
    void pluginConfirmReply(current.sessionId, current.callId, confirmed).catch(() => undefined);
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
    setSelected(0);
    // A subview that was on screen goes away with everything it held: the
    // clipboard content must not survive a hide into the next show, and an
    // answer of the file search that is still on its way must not paint
    // itself into what comes next.
    subviewRequest.current += 1;
    landedSearchId.current = Number.MAX_SAFE_INTEGER;
    setClips([]);
    setFileEntries([]);
    setSnippets([]);
    setSubviewBusy(false);
    setSubviewError(null);
  }, [applyMode, pluginSearch, retireSession]);

  const refreshHistory = useCallback(async () => {
    try {
      setHistory(await historyList(8));
    } catch {
      setHistory([]);
    }
  }, []);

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
  const iconsReady = useRef(false);
  const pendingIcons = useRef<{ id: string; at: number }[]>([]);
  // Bumped whenever the epoch changes. `requestIcon` is part of the identity
  // of the observer effect of the list, so a new epoch makes the list look
  // at the visible rows again and ask for their icons a second time.
  const [iconVersion, setIconVersion] = useState(0);
  // The last show this view has handled. A show number is handled once, no
  // matter whether it came from the event or from the catch-up query.
  const shownHandled = useRef(0);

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
    setIcons((current) => (Object.keys(current).length === 0 ? current : {}));
    setIconVersion((value) => value + 1);
  }, [dropPendingIcons, iconEpoch]);

  const loadIcon = useCallback(
    (id: string, at: number) => {
      void commandIcon(id)
        .then((icon) => {
          // An answer of an older epoch never lands, and neither does one
          // that came back empty: the backend woke the waiter with no value
          // because its cache was invalidated in between.
          const accepted = iconEpoch.accept(id, at, icon);
          // An empty answer keeps the mark: an application without an icon
          // must not be asked for on every repaint. The mark is dropped by
          // the next invalidation, which is exactly when a second answer may
          // say something new.
          if (!accepted) return;
          setIcons((current) => (current[id] ? current : { ...current, [id]: accepted }));
        })
        .catch(() => {
          // Allow a later attempt if this one failed outright.
          iconEpoch.release(id, at);
        });
    },
    [iconEpoch],
  );

  const flushIcons = useCallback(() => {
    const pending = pendingIcons.current;
    pendingIcons.current = [];
    for (const item of pending) loadIcon(item.id, item.at);
  }, [loadIcon]);

  const requestIcon = useCallback(
    (result: SearchResult) => {
      if (result.kind !== "app") return;
      // `request` is the dedupe of the current epoch: an id that was already
      // asked for is not asked a second time, but after an invalidation it
      // is, exactly once.
      if (!iconEpoch.request(result.id)) return;
      const at = iconEpoch.epoch();
      if (!iconsReady.current) {
        pendingIcons.current.push({ id: result.id, at });
        return;
      }
      loadIcon(result.id, at);
    },
    // `iconVersion` is not read here: it makes the identity of this callback
    // change with the epoch, so the observer of the list runs again and asks
    // for the icons of the rows that are still visible.
    [iconEpoch, iconVersion, loadIcon],
  );

  // Theme: "auto" follows the system, the choice is persisted as a setting.
  useEffect(() => {
    const media = window.matchMedia("(prefers-color-scheme: dark)");
    const apply = () => {
      const resolved = resolveTheme(theme, media.matches);
      setResolvedTheme(resolved);
      document.documentElement.dataset.theme = resolved;
    };
    apply();
    media.addEventListener("change", apply);
    return () => media.removeEventListener("change", apply);
  }, [theme]);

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
      void panelMaterialApply(wanted, PANEL_BACKGROUND[resolvedTheme])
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
  }, [material, materialKnown, resolvedTheme]);

  useEffect(() => {
    void Promise.all([
      settingsGet(THEME_SETTING),
      settingsGet(HISTORY_SETTING),
      settingsGet(MATERIAL_SETTING),
    ])
      .then(([storedTheme, storedHistory, storedMaterial]) => {
        if (storedTheme === "light" || storedTheme === "dark" || storedTheme === "auto") {
          setTheme(storedTheme);
        }
        setHistoryEnabled(storedHistory !== "false");
        if (storedMaterial === "glass" || storedMaterial === "solid") {
          setMaterial(storedMaterial);
        }
      })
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
    const handleShown = (payload: ShownPayload) => {
      // The event and the catch-up query both deliver a show number, and a
      // show must be handled exactly once: a second focus, a second ready
      // report and a second history refresh would all be wrong.
      const handled = nextShownGeneration(shownHandled.current, payload.generation);
      if (handled === null) return;
      shownHandled.current = handled;
      generationRef.current = handled;
      visibleSignaled.current = true;
      visibleRef.current = true;
      setComposing(false);
      setStatus("");
      // Whatever is still in flight belongs to the previous show. The panel
      // is empty from here on, and the search of this show is the only one
      // that may fill it.
      applyResultsMeta({ sequence: searchSequence.current(), generation: 0 });
      setResults([]);
      setResultsQuery("");
      setSelected(0);
      rawResultsRef.current = [];
      resultsQueryRef.current = "";
      // The index may have finished scanning while the panel was hidden.
      setIndexVersion((value) => value + 1);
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
      const onFocus = () => {
        advance(step(facts()));
      };
      const probe: ReadyProbe = {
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
      onEvent("launcher://hidden", () => {
        setComposing(false);
        // Reset while the window is still hidden so showing it again is just
        // a paint of an already empty panel.
        readyProbe.current?.cancel();
        iconsReady.current = false;
        dropPendingIcons();
        backToRoot();
        // From here on nothing may land: a search that was in flight when
        // the panel went away must not paint itself into the next show, and
        // the rows that are still in the state must not be executed by a key
        // that was already on its way.
        visibleSignaled.current = true;
        visibleRef.current = false;
        generationRef.current = 0;
        applyResultsMeta({ sequence: 0, generation: 0 });
        setResults([]);
        setResultsQuery("");
        rawResultsRef.current = [];
        resultsQueryRef.current = "";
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
        setSelected(0);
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
        if (!payload.sessionId || payload.sessionId !== sessionIdRef.current) {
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
    dropPendingIcons,
    flushIcons,
    invalidateIcons,
    isVisible,
    pushToast,
    refreshHistory,
  ]);

  useEffect(() => {
    if (mode !== "root") return;
    // A hidden panel does not search: the answer would be dropped anyway,
    // and the next show bumps the index version, which runs this effect
    // again.
    if (!isVisible()) {
      setSearching(false);
      return;
    }
    // Every keystroke gets its own number. The answer is checked against the
    // number that is current when it lands, so a late answer of an earlier
    // keystroke can never replace what is on screen — not the results, not
    // the empty list and not the error of a failed search.
    const sequence = searchSequence.next();
    const requestedFor = generationRef.current;
    setSearching(true);
    const land = (response: SearchResponse<SearchResult>) => {
      // A plugin view or the settings page took the screen while the search
      // was on its way. The rows belong to the root list, so they must not
      // disturb what is on screen now.
      if (modeRef.current !== "root") {
        setSearching(false);
        return;
      }
      const decision = landSearchResponse(response, {
        sequence: searchSequence.current(),
        generation: generationRef.current,
        visible: isVisible(),
      });
      if (!decision.settle) return;
      setSearching(false);
      if (!decision.accept) {
        // A late failure is not the failure of the query that is on screen.
        if (decision.error !== undefined) setStatus(decision.error);
        return;
      }
      const items = decision.items ?? [];
      // The rows of the backend and the snippets that answer the query are
      // merged here, so the list on screen and the list the activation
      // guard knows are the same list.
      rawResultsRef.current = items;
      resultsQueryRef.current = query;
      setResults(mergeSnippetResults(items, snippetIndexRef.current, query));
      setResultsQuery(query);
      applyResultsMeta({ sequence: response.sequence, generation: requestedFor });
      setSelected(0);
      setStatus("");
    };
    void search(query)
      .then((items) => {
        land({ sequence, generation: requestedFor, ok: true, items });
      })
      .catch((error: unknown) => {
        land({ sequence, generation: requestedFor, ok: false, error: errorMessage(error) });
      });
  }, [applyResultsMeta, indexVersion, isVisible, mode, query, searchSequence]);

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
    return () => {
      cancelled = true;
    };
  }, [mode]);

  // The rows on screen are the rows of the backend and the snippets that
  // answer the query. When the snippets arrive after the search has settled,
  // the list is built again.
  useEffect(() => {
    if (mode !== "root") return;
    setResults(
      mergeSnippetResults(rawResultsRef.current, snippetIndex, resultsQueryRef.current),
    );
  }, [mode, snippetIndex]);

  // The file page searches on every keystroke. Only the newest request may
  // land: a late answer of an earlier keystroke would replace what the user
  // already reads, and an Enter right after it would run a row of a query
  // that is no longer in the field.
  useEffect(() => {
    if (mode !== "files") return;
    if (!isVisible()) return;
    const requestId = ++subviewSearchId.current;
    setSubviewBusy(true);
    const land = (rows: FileRow[] | null, error: string | null) => {
      // A page that is gone, or a request that has been overtaken by a newer
      // keystroke, drops the answer.
      if (modeRef.current !== "files") return;
      if (!acceptRows(landedSearchId.current, requestId)) {
        return;
      }
      landedSearchId.current = requestId;
      setSubviewBusy(false);
      if (rows === null) {
        setSubviewError(error);
        return;
      }
      setSubviewError(null);
      setFileEntries(rows);
      setSelected((current) => clampClipSelection(current, rows.length));
    };
    fileSearch(query)
      .then((rows) => {
        land(rows, null);
      })
      .catch((error: unknown) => land(null, errorMessage(error)));
  }, [isVisible, mode, query]);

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
  const clipList = useMemo(() => clipRows(clips, query), [clips, query]);
  const fileVisible = useMemo(() => fileRows(fileEntries, query), [fileEntries, query]);
  const snippetVisible = useMemo(() => snippetRows(snippets, query), [snippets, query]);
  selectedRef.current = selected;
  clipListRef.current = clipList;
  fileVisibleRef.current = fileVisible;
  snippetListRef.current = snippetVisible;

  const layoutPreviewEnabled = (tools?.layouts?.length ?? 0) > 0;
  const rowCount =
    mode === "root"
      ? results.length
      : mode === "clipboard"
        ? clipList.length
        : mode === "files"
          ? fileVisible.length
          : mode === "snippets"
            ? snippetVisible.length
            : mode === "window-layout"
              ? layoutPreviewEnabled
                ? layoutPresets().length
                : 0
              : mode === "bookmarks"
                ? bookmarkEntries.length
              : items.length;
  const stale = mode === "root" && resultsQuery !== query;

  const move = useCallback(
    (delta: number) => {
      if (rowCount === 0) return;
      setSelected((current) => nextIndex(current, delta, rowCount));
    },
    [rowCount],
  );

  /**
   * Runs one action against the clipboard and keeps the list in step with it.
   *
   * The answer of the backend is the whole list, so a failed action leaves
   * what is on screen alone; the error goes into the status line and not into
   * the rows, because a row must never show content the action refused.
   */
  const runClip = useCallback(async (action: ClipAction) => {
    setSubviewBusy(true);
    try {
      const rows = await clipHistory(action);
      setClips(rows);
      setSubviewError(null);
      setSelected((current) => clampClipSelection(current, rows.length));
    } catch (error: unknown) {
      setSubviewError(errorMessage(error));
    } finally {
      setSubviewBusy(false);
    }
  }, []);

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
      setSelected(0);
      setSubviewError(null);
      setFileEntries([]);
      setStatus("");
      setClips([]);
      setSnippets([]);
      setBookmarkEntries([]);
      if (view === "clipboard") {
        void runClip({ op: "list" });
      }
      if (view === "bookmarks") {
        const ticket = subviewRequest.current;
        setSubviewBusy(true);
        void bookmarksSearch("", 50)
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
      void toolsStatus()
        .then(setTools)
        .catch(() => setTools(null));
      focusInput();
    },
    [applyMode, focusInput, runClip],
  );

  /** Leaves a subview and drops everything it held. */
  const closeSubview = useCallback(() => {
    // An answer that is still on its way belongs to the page that is gone.
    subviewRequest.current += 1;
    landedSearchId.current = Number.MAX_SAFE_INTEGER;
    applyMode("root");
    setClips([]);
    setFileEntries([]);
    setSnippets([]);
    setQuery("");
    setSelected(0);
    setSubviewError(null);
    setSubviewBusy(false);
    setStatus("");
    focusInput();
    void refreshHistory();
  }, [applyMode, focusInput, refreshHistory]);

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
        await runClip({ op: "restore", id: clip.id });
        setStatus(t("launcher.clipRestored"));
      } finally {
        activationGuard.finish();
      }
    },
    [activationGuard, clipList.length, runClip],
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

  const setLayoutDraft = useCallback((commandId: string, shortcut: string) => {
    setLayoutDrafts((prev) => ({ ...prev, [commandId]: shortcut }));
  }, []);

  const expandSnippetAt = useCallback((index: number) => {
    const list = snippetListRef.current;
    if (list.length === 0) return;
    const chosen = list[clampSnippetSelection(index, list.length)];
    if (!chosen) return;
    void snippetExpand(chosen.snippet.keyword, true)
      .then(() => {
        setStatus(t("launcher.snippetCopied", { name: chosen.snippet.name }));
      })
      .catch((error: unknown) => {
        setSubviewError(errorMessage(error));
      });
  }, []);

  const pinSelectedClip = useCallback(() => {
    if (modeRef.current !== "clipboard") return;
    pinClipAt(selectedRef.current);
  }, [pinClipAt]);

  const removeSelectedClip = useCallback(() => {
    if (modeRef.current !== "clipboard") return;
    removeClipAt(selectedRef.current);
  }, [removeClipAt]);

  const openSettings = useCallback(
    (section: SettingsSection = "general") => {
      setSettingsSection(section);
      void settingsOpen(section).catch(() => {
        applyMode("settings");
      });
    },
    [applyMode],
  );

  useEffect(() => {
    if (mode !== "bookmarks") return;
    const ticket = ++subviewRequest.current;
    const timer = window.setTimeout(() => {
      setSubviewBusy(true);
      void bookmarksSearch(query, 50)
        .then((rows) => {
          if (subviewRequest.current !== ticket) return;
          setBookmarkEntries(rows);
          setSelected(0);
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

  // The backend answers an activation of a builtin subview with an event, the
  // same way it does for the settings page. The listener lives here rather
  // than with the others because it needs the callbacks above.
  useEffect(() => {
    const subscriptions = [
      onEvent("launcher://clipboard-history", () => openSubview("clipboard")),
      onEvent("launcher://file-search", () => openSubview("files")),
      onEvent("launcher://snippets", () => openSubview("snippets")),
      onEvent("launcher://window-layout", () => openSubview("window-layout")),
      onEvent("launcher://bookmarks", () => openSubview("bookmarks")),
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
      onEvent<{ key: string; value: string }>("settings://changed", (payload) => {
        if (
          payload.key === THEME_SETTING &&
          (payload.value === "auto" || payload.value === "light" || payload.value === "dark")
        ) {
          setTheme(payload.value);
        } else if (payload.key === HISTORY_SETTING) {
          setHistoryEnabled(payload.value !== "false");
        }
      }),
      onEvent<MaterialStatus>("settings://material-changed", (status) => {
        setMaterialStatus(status);
        setMaterial(status.effective);
      }),
    ];
    return () => {
      for (const subscription of subscriptions) {
        subscription.then((unlisten) => unlisten()).catch(() => undefined);
      }
    };
  }, [openSubview, openSettings]);

  const runResult = useCallback(
    async (result: SearchResult, via: ActivationVia = "pointer") => {
      // The row must still be part of what is on screen, and the panel must
      // still be the one that was shown. A key that was already on its way
      // when the panel went away, or a click on a row that a late answer has
      // replaced since the pointer went down, runs nothing.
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
      if (!resolved) return;
      if (isParameterizedQuickLink(resolved)) {
        setQuickLinkTarget(resolved);
        setQuickLinkArg("");
        return;
      }
      // A snippet answers a search with its own text: the keyword is
      // expanded and written to the clipboard. The body of the snippet is
      // never part of the row, so nothing but the keyword travels here.
      if (resolved.kind === "snippet") {
        const keyword = resolved.subtitle ?? "";
        if (keyword.trim() === "") return;
        void snippetExpand(keyword, true)
          .then(() => {
            setStatus(t("launcher.snippetCopied", { name: resolved.title }));
          })
          .catch((error: unknown) => {
            setStatus(errorMessage(error));
          });
        return;
      }
      // A second Enter while the first one runs, or an Enter right after the
      // activation ended, would open the same command twice. A row of a newer
      // result set is a different action and is never held back.
      const token = `${resultsMetaRef.current.sequence}:${resultsMetaRef.current.generation}`;
      if (!activationGuard.start(resolved.id, token)) return;
      try {
        // The query travels with the command: the backend decides whether it
        // belongs in the history.
        const activation = await activate(resolved.id, query);
        if (activation.sessionId) {
          // Whatever was waiting for the previous session is not this one.
          pluginSearch.drop();
          sessionIdRef.current = activation.sessionId;
          setSessionId(activation.sessionId);
          applyMode("plugin");
          setQuery("");
          setSelected(0);
        } else if (!activation.hidden) {
          setQuery("");
          setSelected(0);
          void refreshHistory();
        }
      } catch (error: unknown) {
        setStatus(errorMessage(error));
      } finally {
        activationGuard.finish();
      }
    },
    [
      activationGuard,
      applyMode,
      isVisible,
      pluginSearch,
      query,
      refreshHistory,
      results,
      resultsQuery,
      searching,
      selected,
    ],
  );

  const runPrimary = useCallback(async () => {
    if (mode === "root") {
      if (quickLinkTarget && quickLinkTarget.subtitle) {
        const targetUrl = applyQuickLinkPlaceholder(quickLinkTarget.subtitle, quickLinkArg);
        try {
          await bookmarkOpen(targetUrl);
          setQuickLinkTarget(null);
          setQuickLinkArg("");
          setQuery("");
          setSelected(0);
          void refreshHistory();
        } catch (error: unknown) {
          notify(errorMessage(error), "error");
        }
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

    if (mode === "clipboard") {
      await restoreClipAt(selectedRef.current);
      return;
    }

    if (mode === "files") {
      previewFileAt(selectedRef.current);
      return;
    }

    if (mode === "snippets") {
      expandSnippetAt(selectedRef.current);
      return;
    }

    if (mode === "window-layout") {
      return;
    }

    if (mode === "bookmarks") {
      const entry = bookmarkEntries[selectedRef.current];
      if (entry) {
        void bookmarkOpen(entry.bookmark.url).catch((error) =>
          notify(errorMessage(error), "error"),
        );
      }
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
      setStatus(errorMessage(error));
    } finally {
      activationGuard.finish();
    }
  }, [
    activationGuard,
    isVisible,
    items,
    mode,
    notify,
    previewFileAt,
    quickLinkArg,
    quickLinkTarget,
    refreshHistory,
    restoreClipAt,
    results,
    runResult,
    selected,
    sessionId,
  ]);

  const escape = useCallback(async () => {
    if (quickLinkTarget) {
      setQuickLinkTarget(null);
      setQuickLinkArg("");
      focusInput();
      return;
    }
    if (mode === "settings") {
      applyMode("root");
      setStatus("");
      focusInput();
      return;
    }
    if (
      mode === "clipboard" ||
      mode === "files" ||
      mode === "snippets" ||
      mode === "window-layout" ||
      mode === "bookmarks"
    ) {
      closeSubview();
      return;
    }
    if (mode === "plugin" && sessionId) {
      if (tree && navigationDepth(tree) > 1) {
        await pluginPop(sessionId).catch(() => undefined);
        return;
      }
      await pluginStop(sessionId).catch(() => undefined);
      backToRoot();
      return;
    }
    await hideWindow().catch(() => undefined);
  }, [applyMode, backToRoot, closeSubview, focusInput, mode, quickLinkTarget, sessionId, tree]);

  const onKeyDown = useCallback(
    (event: PanelKeyEvent) => {
      if ((event.metaKey || event.ctrlKey) && event.key === ",") {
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
        mode === "clipboard" ||
        mode === "files" ||
        mode === "snippets" ||
        mode === "window-layout" ||
        mode === "bookmarks"
      ) {
        // An IME candidate window owns the key while it is open.
        if (composing || isComposingEvent(event)) return;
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
      const action = keyAction(
        {
          key: event.key,
          keyCode: (event as { keyCode?: number }).keyCode ?? 0,
          nativeEvent: { isComposing: isComposingEvent(event) },
        },
        composing,
      );
      if (action === "move-down") {
        event.preventDefault();
        move(1);
      } else if (action === "move-up") {
        event.preventDefault();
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
      applyMode,
      composing,
      escape,
      mode,
      move,
      openSettings,
      pinSelectedClip,
      removeSelectedClip,
      runPrimary,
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
      setQuery(value);
      setSelected(0);
      if (mode === "plugin" && sessionId) {
        const handler = searchHandler(root);
        if (!handler) return;
        const send = pluginSearch.submit(value);
        if (send === null) return;
        dispatchPluginSearch(sessionId, handler, send);
      }
    },
    [dispatchPluginSearch, mode, pluginSearch, root, sessionId],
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
      void panelMaterialSet(value, PANEL_BACKGROUND[resolvedTheme])
        .then((status) => {
          // The backend may fall back to the solid panel.
          setMaterialStatus(status);
          setMaterialEffective(status.effective);
          document.documentElement.dataset.material = status.effective;
        })
        .catch(() => setMaterialEffective("solid"));
    },
    [resolvedTheme],
  );

  const placeholder =
    mode === "plugin" && root
      ? textProp(root, "searchBarPlaceholder") || t("launcher.placeholder.plugin")
      : mode === "clipboard"
        ? t("launcher.placeholder.clipboard")
        : mode === "files"
          ? t("launcher.placeholder.files")
          : mode === "snippets"
            ? t("launcher.placeholder.snippets")
            : mode === "window-layout"
              ? t("launcher.placeholder.windowLayout")
              : mode === "bookmarks"
                ? t("launcher.placeholder.bookmarks")
              : t("launcher.placeholder.root");

  return {
    mode,
    query,
    results,
    resultsQuery,
    searching,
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
    confirmRequest,
    replyConfirm,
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
    fileEntries,
    snippetEntries: snippets,
    bookmarkEntries,
    layoutPreviewEnabled,
    layoutDrafts,
    setLayoutDraft,
    expandSnippetAt,
    fileRequestId: subviewSearchId.current,
    subviewBusy,
    subviewError,
    subviewIndexed: tools?.files ?? 0,
    subviewMemory: tools?.memory ?? false,
    restoreClipAt,
    pinClip,
    removeClip,
    clearUnpinnedClips,
    previewFileAt,
    inputRef,
    listRef,
    quickLinkTarget,
    quickLinkArg,
    quickLinkInputRef,
    setQuickLinkArg,
    setQueryValue,
    setSelected,
    move,
    runResult,
    runPrimary,
    escape,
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
