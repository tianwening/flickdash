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
import {
  cancelProbe,
  startProbe,
  stepProbe,
  type InputFacts,
  type ReadyProbeState,
} from "../ready";
import {
  acceptPluginRender,
  createIconEpoch,
  createOutbox,
  createSearchSequence,
  landSearchResponse,
  nextShownGeneration,
  panelVisible,
  type SearchResponse,
} from "../searchGuards";
import {
  createActivationGuard,
  resolvePluginActivation,
  resolvePointerActivation,
  resolveRootActivation,
  type ActivationVia,
} from "../selection";
import {
  HISTORY_SETTING,
  MATERIAL_SETTING,
  PANEL_BACKGROUND,
  THEME_SETTING,
  resolveTheme,
  type Material,
  type Theme,
} from "../settings";
import { createToastQueue, dismissToast, pushToast as queueToast } from "../toasts";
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
  /**
   * Runs a result row. `via` says how the activation was asked for: the
   * keyboard has to wait for the results of the text that is in the input
   * field, a pointer press aims at a row the user can see.
   */
  runResult: (result: SearchResult, via?: ActivationVia) => Promise<void>;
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
  // Counts render trees so an action panel can notice that the tree it was
  // built from is gone. It moves with `tree`, never on its own.
  const [treeGeneration, setTreeGeneration] = useState(0);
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

  const backToRoot = useCallback(() => {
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
      setStatus("");
      // Whatever is still in flight belongs to the previous show. The panel
      // is empty from here on, and the search of this show is the only one
      // that may fill it.
      applyResultsMeta({ sequence: searchSequence.current(), generation: 0 });
      setResults([]);
      setResultsQuery("");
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
        applyMode("settings");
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
      setResults(items);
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
        land({ sequence, generation: requestedFor, ok: false, error: String(error) });
      });
  }, [applyResultsMeta, indexVersion, isVisible, mode, query, searchSequence]);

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
        setStatus(String(error));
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
      // Never run a result that belongs to an older query: fast typing plus
      // Enter used to launch whatever was selected before the search settled.
      // The decision itself is made by `runResult`, which knows whether the
      // highlighted row may still be executed.
      const result = results[selected];
      if (!result) return;
      await runResult(result, "keyboard");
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
      setStatus(String(error));
    } finally {
      activationGuard.finish();
    }
  }, [activationGuard, isVisible, items, mode, results, runResult, selected, sessionId]);

  const escape = useCallback(async () => {
    if (mode === "settings") {
      applyMode("root");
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
  }, [applyMode, backToRoot, focusInput, mode, sessionId, tree]);

  const onKeyDown = useCallback(
    (event: KeyboardEvent) => {
      if (event.metaKey && event.key === ",") {
        event.preventDefault();
        applyMode(mode === "settings" ? "root" : "settings");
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
    [applyMode, composing, escape, mode, move, runPrimary],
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

  const openSettings = useCallback(() => {
    applyMode("settings");
  }, [applyMode]);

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
    treeGeneration,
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
