//! The controller of the launcher panel.
//!
//! Everything that is not a view lives here: the search, the session of a
//! plugin, the window events and the keyboard handling. The views receive
//! the state and the actions through properties, so a different view can be
//! used without touching the logic.

import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { KeyboardEvent, RefObject } from "react";

import {
  activate,
  commandIcon,
  diagnostics,
  historyList,
  hideWindow,
  onEvent,
  panelMaterial,
  panelMaterialApply,
  panelMaterialSet,
  pluginDispatch,
  pluginPop,
  pluginStop,
  reportReady,
  search,
  settingsGet,
  shownGeneration,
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
} from "../pluginTree";
import { keyAction, nextIndex } from "../keyboard";
import { createActivationGuard, resolveRootActivation } from "../selection";
import {
  HISTORY_SETTING,
  MATERIAL_SETTING,
  PANEL_BACKGROUND,
  THEME_SETTING,
  resolveTheme,
  type Material,
  type Theme,
} from "../settings";
import type {
  HistoryView,
  MaterialStatus,
  RenderPayload,
  RenderTree,
  SearchResult,
  SessionPayload,
  ToastPayload,
} from "../types";

export type LauncherMode = "root" | "plugin" | "settings";

export interface Toast extends ToastPayload {
  id: number;
}

interface ShownPayload {
  generation: number;
}

const TOAST_TIMEOUT = 3200;
const READY_ATTEMPTS = 12;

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
  sessionId: string | null;
  toasts: Toast[];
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
  inputRef: RefObject<HTMLInputElement | null>;
  listRef: RefObject<HTMLDivElement | null>;
  setQueryValue: (value: string) => void;
  setSelected: (index: number) => void;
  move: (delta: number) => void;
  runResult: (result: SearchResult) => Promise<void>;
  runPrimary: () => Promise<void>;
  escape: () => Promise<void>;
  onKeyDown: (event: KeyboardEvent) => void;
  onCompositionStart: () => void;
  onCompositionEnd: () => void;
  requestIcon: (result: SearchResult) => void;
  notify: (message: string, style?: "info" | "error" | "warning") => void;
  pushToast: (payload: ToastPayload) => void;
  refreshHistory: () => Promise<void>;
  openSettings: () => void;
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
  const [searching, setSearching] = useState(false);
  const [indexVersion, setIndexVersion] = useState(0);
  const [selected, setSelected] = useState(0);
  const [mode, setMode] = useState<LauncherMode>("root");
  const [sessionId, setSessionId] = useState<string | null>(null);
  const [tree, setTree] = useState<RenderTree | null>(null);
  const [toasts, setToasts] = useState<Toast[]>([]);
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
  const [icons, setIcons] = useState<Record<string, string>>({});
  const [composing, setComposing] = useState(false);
  const [status, setStatus] = useState("");
  const inputRef = useRef<HTMLInputElement | null>(null);
  // The session that is on screen. A tree of an older session is ignored.
  const sessionIdRef = useRef<string | null>(null);
  const listRef = useRef<HTMLDivElement | null>(null);
  const toastId = useRef(0);
  const hotkeyWarningShown = useRef(false);
  // Cancels the in-flight readiness probe for the current show when a new
  // show starts, so a stale focus listener or frame callback cannot report
  // against a later generation.
  const readyProbe = useRef<{ cancel: () => void } | null>(null);
  // A second activation while one is running would open the same command
  // twice.
  const activationGuard = useRef(createActivationGuard()).current;

  const pushToast = useCallback((payload: ToastPayload) => {
    toastId.current += 1;
    const id = toastId.current;
    setToasts((current) => [...current, { ...payload, id }]);
    window.setTimeout(() => {
      setToasts((current) => current.filter((toast) => toast.id !== id));
    }, TOAST_TIMEOUT);
  }, []);

  const notify = useCallback(
    (message: string, style: "info" | "error" | "warning" = "info") => {
      pushToast({ style, title: message, message: "" });
    },
    [pushToast],
  );

  const backToRoot = useCallback(() => {
    setMode("root");
    sessionIdRef.current = null;
    setSessionId(null);
    setTree(null);
    setQuery("");
    setSelected(0);
  }, []);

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

  // Application icons are only asked for when a row is about to be seen.
  // The icon is cached for the whole session, the backend keeps its own copy
  // as well.
  //
  // The requests wait until the panel reported the input ready: extracting
  // and decoding icons is work that must not compete with the moment the
  // panel becomes usable.
  const iconRequests = useRef<Set<string>>(new Set());
  const iconsReady = useRef(false);
  const pendingIcons = useRef<string[]>([]);
  // The last show this view has handled. A show number is handled once, no
  // matter whether it came from the event or from the catch-up query.
  const shownHandled = useRef(0);

  // Drops the requests that wait for the panel to be ready again, and lets
  // them be queued a second time. Without releasing the marks they would
  // stay "requested" forever and their icons would never arrive.
  const dropPendingIcons = useCallback(() => {
    for (const id of pendingIcons.current) iconRequests.current.delete(id);
    pendingIcons.current = [];
  }, []);

  const loadIcon = useCallback((id: string) => {
    void commandIcon(id)
      .then((icon) => {
        if (!icon) return;
        setIcons((current) => (current[id] ? current : { ...current, [id]: icon }));
      })
      .catch(() => {
        // Allow a later attempt if this one failed outright.
        iconRequests.current.delete(id);
      });
  }, []);

  const flushIcons = useCallback(() => {
    const pending = pendingIcons.current;
    pendingIcons.current = [];
    for (const id of pending) loadIcon(id);
  }, [loadIcon]);

  const requestIcon = useCallback(
    (result: SearchResult) => {
      if (result.kind !== "app") return;
      if (iconRequests.current.has(result.id)) return;
      iconRequests.current.add(result.id);
      if (!iconsReady.current) {
        pendingIcons.current.push(result.id);
        return;
      }
      loadIcon(result.id);
    },
    [loadIcon],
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
      if (payload.generation <= shownHandled.current) return;
      shownHandled.current = payload.generation;
      setStatus("");
      // The index may have finished scanning while the panel was hidden.
      setIndexVersion((value) => value + 1);
      const input = inputRef.current;
      input?.focus();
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
      let finished = false;
      let frame = 0;
      const isReady = () => {
        const element = inputRef.current;
        return (
          !!element &&
          !element.disabled &&
          !element.readOnly &&
          element.offsetParent !== null &&
          document.hasFocus() &&
          document.activeElement === element
        );
      };
      const finish = (ready: boolean) => {
        if (finished) return;
        finished = true;
        window.removeEventListener("focus", onFocus);
        if (frame) window.cancelAnimationFrame(frame);
        if (readyProbe.current === probe) readyProbe.current = null;
        void reportReady(payload.generation, ready).catch(() => undefined);
        iconsReady.current = true;
        flushIcons();
      };
      const probeReadiness = () => {
        if (finished) return;
        if (isReady()) finish(true);
      };
      const onFocus = () => probeReadiness();
      const probe = { cancel: () => finish(false) };
      readyProbe.current = probe;
      let attempt = 0;
      const tick = () => {
        if (finished) return;
        if (isReady()) {
          finish(true);
          return;
        }
        if (attempt >= READY_ATTEMPTS) {
          finish(false);
          return;
        }
        attempt += 1;
        frame = window.requestAnimationFrame(tick);
      };
      window.addEventListener("focus", onFocus);
      if (isReady()) {
        finish(true);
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
                title: "全局快捷键不可用",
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
        // Reset while the window is still hidden so showing it again is just
        // a paint of an already empty panel.
        readyProbe.current?.cancel();
        iconsReady.current = false;
        dropPendingIcons();
        backToRoot();
        setStatus("");
      }),
      onEvent("launcher://history-cleared", () => {
        void refreshHistory();
      }),
      onEvent("launcher://index-updated", () => {
        setIndexVersion((value) => value + 1);
      }),
      onEvent<RenderPayload>("plugin://render", (payload) => {
        // A tree of an older session must not replace the current one.
        if (sessionIdRef.current && payload.sessionId !== sessionIdRef.current) return;
        setTree(payload.tree);
        sessionIdRef.current = payload.sessionId;
        setSessionId(payload.sessionId);
        setMode("plugin");
        setSelected(0);
      }),
      onEvent<SessionPayload>("plugin://finished", () => {
        backToRoot();
      }),
      onEvent<SessionPayload>("plugin://failed", (payload) => {
        backToRoot();
        pushToast({
          style: "error",
          title: "插件运行失败",
          message: payload.message ?? "",
        });
      }),
      onEvent<SessionPayload>("plugin://closed", () => {
        backToRoot();
      }),
      onEvent<ToastPayload>("plugin://toast", (payload) => {
        pushToast(payload);
      }),
      onEvent<{ title: string }>("plugin://hud", (payload) => {
        pushToast({ style: "info", title: payload.title, message: "" });
      }),
      onEvent<{ title: string; message: string }>("launcher://notice", (payload) => {
        pushToast({ style: "warning", title: payload.title, message: payload.message });
      }),
      onEvent("launcher://settings", () => {
        setMode("settings");
      }),
    ];
    // A show that happens while this page is still loading would be lost:
    // the event is emitted before the listeners above exist, and the panel
    // would stay open without focus. Once the listeners are installed, ask
    // the backend whether a show is already running and handle it too.
    void Promise.all(subscriptions)
      .then(() => shownGeneration())
      .then((generation) => {
        if (generation !== null) handleShown({ generation });
      })
      .catch(() => undefined);
    return () => {
      readyProbe.current?.cancel();
      for (const subscription of subscriptions) {
        subscription.then((unlisten) => unlisten()).catch(() => undefined);
      }
    };
  }, [backToRoot, dropPendingIcons, flushIcons, pushToast, refreshHistory]);

  useEffect(() => {
    if (mode !== "root") return;
    let cancelled = false;
    setSearching(true);
    search(query)
      .then((items) => {
        if (cancelled) return;
        setResults(items);
        setResultsQuery(query);
        setSelected(0);
      })
      .catch((error: unknown) => {
        if (cancelled) return;
        setStatus(String(error));
      })
      .finally(() => {
        if (!cancelled) setSearching(false);
      });
    return () => {
      cancelled = true;
    };
  }, [query, mode, indexVersion]);

  const screen = tree ? activeScreen(tree) : null;
  const root = rootComponent(screen);
  const items = useMemo(() => {
    const all = collectItems(root);
    return filtersLocally(root) ? all.filter((item) => matchesFilter(item, query)) : all;
  }, [root, query]);

  const rowCount = mode === "root" ? results.length : items.length;
  const stale = mode === "root" && resultsQuery !== query;

  const move = useCallback(
    (delta: number) => {
      if (rowCount === 0) return;
      setSelected((current) => nextIndex(current, delta, rowCount));
    },
    [rowCount],
  );

  const runResult = useCallback(
    async (result: SearchResult) => {
      if (!activationGuard.start()) return;
      try {
        // The query travels with the command: the backend decides whether it
        // belongs in the history.
        const activation = await activate(result.id, query);
        if (activation.sessionId) {
          sessionIdRef.current = activation.sessionId;
          setSessionId(activation.sessionId);
          setMode("plugin");
          setQuery("");
          setSelected(0);
        } else if (!activation.hidden) {
          setQuery("");
          setSelected(0);
          void refreshHistory();
        }
      } catch (error: unknown) {
        setStatus(String(error));
      } finally {
        activationGuard.finish();
      }
    },
    [activationGuard, query, refreshHistory],
  );

  const runPrimary = useCallback(async () => {
    if (mode === "root") {
      // Never run a result that belongs to an older query: fast typing plus
      // Enter used to launch whatever was selected before the search settled.
      const result = resolveRootActivation({
        results,
        selected,
        query,
        resultsQuery,
        searching,
      });
      if (!result) return;
      await runResult(result);
      return;
    }

    if (!sessionId) return;
    const item = items[selected];
    const action = item ? primaryAction(item) : null;
    const handler = action ? handlerOf(action, "onAction") : null;
    if (!handler) return;
    try {
      await pluginDispatch(sessionId, handler, []);
    } catch (error: unknown) {
      setStatus(String(error));
    }
  }, [items, mode, query, results, resultsQuery, runResult, searching, selected, sessionId]);

  const escape = useCallback(async () => {
    if (mode === "settings") {
      setMode("root");
      setStatus("");
      focusInput();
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
  }, [backToRoot, focusInput, mode, sessionId, tree]);

  const onKeyDown = useCallback(
    (event: KeyboardEvent) => {
      if (event.metaKey && event.key === ",") {
        event.preventDefault();
        setMode((current) => (current === "settings" ? "root" : "settings"));
        return;
      }
      if (mode === "settings") {
        // Escape must not cancel an IME candidate window.
        if (event.key === "Escape" && !event.nativeEvent.isComposing) {
          event.preventDefault();
          void escape();
        }
        return;
      }
      const action = keyAction(event, composing);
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
    [composing, escape, mode, move, runPrimary],
  );

  const setQueryValue = useCallback(
    (value: string) => {
      setQuery(value);
      setSelected(0);
      if (mode === "plugin" && sessionId) {
        const handler = searchHandler(root);
        if (handler) {
          void pluginDispatch(sessionId, handler, [value]).catch(() => undefined);
        }
      }
    },
    [mode, root, sessionId],
  );

  const openSettings = useCallback(() => {
    setMode("settings");
  }, []);

  const closeSettings = useCallback(() => {
    setMode("root");
    setStatus("");
    void refreshHistory();
    focusInput();
  }, [focusInput, refreshHistory]);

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
      ? textProp(root, "searchBarPlaceholder") || "搜索"
      : "搜索应用、命令或输入计算式";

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
    sessionId,
    toasts,
    history,
    historyEnabled,
    theme,
    material,
    materialEffective,
    materialStatus,
    platform,
    status,
    inputRef,
    listRef,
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
