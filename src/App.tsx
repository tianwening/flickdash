import { useCallback, useEffect, useMemo, useRef, useState } from "react";

import { Highlighted } from "./components/Highlighted";
import { PluginView } from "./components/PluginView";
import {
  activate,
  diagnostics,
  hideWindow,
  onEvent,
  pluginDispatch,
  pluginPop,
  pluginStop,
  search,
} from "./ipc";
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
} from "./pluginTree";
import { keyAction, nextIndex } from "./keyboard";
import type {
  RenderPayload,
  RenderTree,
  SearchResult,
  SessionPayload,
  ToastPayload,
} from "./types";

interface Toast extends ToastPayload {
  id: number;
}

const TOAST_TIMEOUT = 3200;

export default function App() {
  const [query, setQuery] = useState("");
  const [results, setResults] = useState<SearchResult[]>([]);
  const [selected, setSelected] = useState(0);
  const [mode, setMode] = useState<"root" | "plugin">("root");
  const [sessionId, setSessionId] = useState<string | null>(null);
  const [tree, setTree] = useState<RenderTree | null>(null);
  const [toasts, setToasts] = useState<Toast[]>([]);
  const [composing, setComposing] = useState(false);
  const [status, setStatus] = useState("");
  const inputRef = useRef<HTMLInputElement>(null);
  const toastId = useRef(0);
  const hotkeyWarningShown = useRef(false);

  const pushToast = useCallback((payload: ToastPayload) => {
    toastId.current += 1;
    const id = toastId.current;
    setToasts((current) => [...current, { ...payload, id }]);
    window.setTimeout(() => {
      setToasts((current) => current.filter((toast) => toast.id !== id));
    }, TOAST_TIMEOUT);
  }, []);

  const backToRoot = useCallback(() => {
    setMode("root");
    setSessionId(null);
    setTree(null);
    setQuery("");
    setSelected(0);
  }, []);

  useEffect(() => {
    const subscriptions = [
      onEvent("launcher://shown", () => {
        backToRoot();
        setStatus("");
        inputRef.current?.focus();
        if (!hotkeyWarningShown.current) {
          hotkeyWarningShown.current = true;
          void diagnostics()
            .then((info) => {
              if (info.hotkeyError) {
                pushToast({
                  style: "warning",
                  title: "Global shortcut unavailable",
                  message: info.hotkeyError,
                });
              }
            })
            .catch(() => undefined);
        }
      }),
      onEvent<RenderPayload>("plugin://render", (payload) => {
        setTree(payload.tree);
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
          title: "Plugin failed",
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
    ];
    return () => {
      for (const subscription of subscriptions) {
        subscription.then((unlisten) => unlisten()).catch(() => undefined);
      }
    };
  }, [backToRoot, pushToast]);

  useEffect(() => {
    if (mode !== "root") return;
    let cancelled = false;
    search(query)
      .then((items) => {
        if (cancelled) return;
        setResults(items);
        setSelected(0);
      })
      .catch((error: unknown) => {
        if (cancelled) return;
        setStatus(String(error));
      });
    return () => {
      cancelled = true;
    };
  }, [query, mode]);

  const screen = tree ? activeScreen(tree) : null;
  const root = rootComponent(screen);
  const items = useMemo(() => {
    const all = collectItems(root);
    return filtersLocally(root) ? all.filter((item) => matchesFilter(item, query)) : all;
  }, [root, query]);

  const rowCount = mode === "root" ? results.length : items.length;

  const move = useCallback(
    (delta: number) => {
      if (rowCount === 0) return;
      setSelected((current) => nextIndex(current, delta, rowCount));
    },
    [rowCount],
  );

  const runPrimary = useCallback(async () => {
    if (mode === "root") {
      const result = results[selected];
      if (!result) return;
      try {
        const activation = await activate(result.id);
        if (activation.sessionId) {
          setSessionId(activation.sessionId);
          setMode("plugin");
          setQuery("");
          setSelected(0);
        } else if (!activation.hidden) {
          setQuery("");
          setSelected(0);
        }
      } catch (error: unknown) {
        setStatus(String(error));
      }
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
  }, [items, mode, results, selected, sessionId]);

  const escape = useCallback(async () => {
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
  }, [backToRoot, mode, sessionId, tree]);

  const onKeyDown = useCallback(
    (event: React.KeyboardEvent) => {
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
    [composing, escape, move, runPrimary],
  );

  const onQueryChange = useCallback(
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

  const placeholder =
    mode === "plugin" && root
      ? textProp(root, "searchBarPlaceholder") || "Search"
      : "Search apps and commands";

  return (
    <div className="panel" onKeyDown={onKeyDown}>
      <div className="search">
        <input
          ref={inputRef}
          autoFocus
          value={query}
          placeholder={placeholder}
          onChange={(event) => onQueryChange(event.target.value)}
          onCompositionStart={() => setComposing(true)}
          onCompositionEnd={() => setComposing(false)}
          spellCheck={false}
          autoComplete="off"
          aria-label="Search"
        />
      </div>

      <div className="body">
        {mode === "root" ? (
          results.length === 0 ? (
            <div className="empty">{query ? "No matches" : "Type to search"}</div>
          ) : (
            <ul className="results">
              {results.map((result, index) => (
                <li
                  key={result.id}
                  className={index === selected ? "row selected" : "row"}
                  data-index={index}
                >
                  <div className="row-main">
                    <span className="row-title">
                      <Highlighted text={result.title} positions={result.positions} />
                    </span>
                    {result.subtitle ? (
                      <span className="row-subtitle">{result.subtitle}</span>
                    ) : null}
                  </div>
                  <span className={`row-kind kind-${result.kind}`}>{result.kind}</span>
                </li>
              ))}
            </ul>
          )
        ) : (
          <PluginView root={root} items={items} selected={selected} emptyText="No items" />
        )}
      </div>

      <div className="footer">
        <span>↑↓ select</span>
        <span>↵ run</span>
        <span>esc {mode === "plugin" ? "back" : "hide"}</span>
        {status ? <span className="status">{status}</span> : null}
      </div>

      <div className="toasts">
        {toasts.map((toast) => (
          <div key={toast.id} className={`toast toast-${toast.style}`}>
            <div className="toast-title">{toast.title}</div>
            {toast.message ? <div className="toast-message">{toast.message}</div> : null}
          </div>
        ))}
      </div>
    </div>
  );
}
