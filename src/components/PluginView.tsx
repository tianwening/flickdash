import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { CSSProperties, ReactNode } from "react";

import { pluginDispatch } from "../ipc";
import { isComposing, keyAction } from "../keyboard";
import {
  buildActionPanel,
  closedPanel,
  currentAction,
  groupsOf,
  reducePanel,
  visibleActions,
  type ActionPanelSnapshot,
  type ActionPanelState,
  type ActionRejection,
  type ActionRunRequest,
  type BuiltinAction,
  type PanelEffect,
  type PanelEvent,
  type PanelPlatform,
  type SessionContext,
} from "../pluginActions";
import {
  actionsOf, actionSourcesOf, fieldOptions, fieldValue, formArguments, handlerOf,
  itemSubtitle, itemTitle, nodeProp, primaryAction, textProp, type FormDraft,
} from "../pluginTree";
import type { RenderNode, RenderValue } from "../types";

interface Props {
  root: RenderNode | null;
  items: RenderNode[];
  selected: number;
  emptyText: string;
  /** The session that owns the render tree. Without it no row may run. */
  sessionId?: string | null;
  /**
   * The number the controller counts render trees with. When it is left out
   * the view counts the trees it has seen itself, which is enough to notice
   * that the panel was built from a tree that is gone.
   */
  generation?: number;
  platform?: PanelPlatform;
  /** Rows the launcher owns, e.g. pin or copy. The plugin rows come first. */
  builtinActions?: readonly BuiltinAction[];
  /**
   * Runs one row and reports whether it worked. The default sends the handler
   * of the row over `plugin_dispatch`, the same call the controller uses for
   * the primary action of an item.
   */
  onRunAction?: (request: ActionRunRequest) => boolean | Promise<boolean>;
  /** Reports a refused or failed run. */
  onNotice?: (message: string) => void;
}

const REJECTION_MESSAGE: Record<ActionRejection, string> = {
  "no-session": "插件会话已结束，动作面板已关闭",
  "stale-session": "插件会话已切换，动作面板已关闭",
  "stale-tree": "插件视图已更新，动作面板已关闭",
  "not-runnable": "该动作没有可执行的处理器",
  empty: "没有可执行的动作",
};

const overlayStyle: CSSProperties = {
  position: "absolute",
  inset: 0,
  zIndex: 30,
  display: "flex",
  flexDirection: "column",
  background: "var(--bg)",
};

const headStyle: CSSProperties = {
  display: "flex",
  alignItems: "center",
  gap: "var(--space-3)",
  padding: "var(--space-3) var(--space-4)",
  borderBottom: "1px solid var(--border)",
};

const filterStyle: CSSProperties = {
  flex: 1,
  minWidth: 0,
  border: "none",
  outline: "none",
  background: "transparent",
  color: "var(--text)",
  fontSize: "var(--font-md)",
};

const hintStyle: CSSProperties = {
  flex: "none",
  color: "var(--text-faint)",
  fontSize: "var(--font-xs)",
};

const listStyle: CSSProperties = {
  flex: 1,
  overflowY: "auto",
  padding: "var(--space-2)",
};

const groupStyle: CSSProperties = {
  padding: "var(--space-2) var(--space-3) var(--space-1)",
  color: "var(--text-faint)",
  fontSize: "var(--font-xs)",
};

const groupItemStyle: CSSProperties = { listStyle: "none" };

/** The key event of the DOM in the shape `keyboard.ts` reads. */
function asLauncherKey(event: KeyboardEvent) {
  return {
    key: event.key,
    keyCode: event.keyCode,
    nativeEvent: { isComposing: event.isComposing },
  };
}

function detailBody(node: RenderNode, renderLink: (field: RenderNode) => ReactNode) {
  return (
    <div className="detail" style={{ minWidth: 0, overflowWrap: "anywhere" }}>
      <div className="detail-title">{textProp(node, "title")}</div>
      <pre className="detail-body">{textProp(node, "markdown")}</pre>
      {nodeProp(node, "metadata")?.children.map((entry) =>
        entry.type.endsWith(".Separator") ? <hr key={entry.id} /> :
          <p key={entry.id}>
            <strong>{textProp(entry, "title")}</strong>{" "}
            {entry.type.endsWith(".Link") ? renderLink(entry) :
              textProp(entry, "text") || textProp(entry, "value")}
            {entry.children.map((tag) => <span key={tag.id}> {textProp(tag, "text")} </span>)}
          </p>)}
    </div>
  );
}

function fieldControl(field: RenderNode, value: RenderValue, change: (next: RenderValue) => void) {
  const text = typeof value === "string" ? value : "";
  const common = {
    placeholder: textProp(field, "placeholder"),
    autoFocus: field.props.autoFocus === true,
    disabled: field.props.disabled === true,
    required: field.props.required === true,
  };
  switch (field.type) {
    case "Form.Checkbox":
      return <span><input {...common} type="checkbox" checked={value === true}
        onChange={(event) => change(event.target.checked)} />{textProp(field, "label")}</span>;
    case "Form.TextArea":
      return <textarea {...common} value={text} onChange={(event) => change(event.target.value)} />;
    case "Form.DatePicker":
      return <input {...common} type="date" value={text.slice(0, 10)}
        onChange={(event) => change(event.target.value || null)} />;
    case "Form.FilePicker":
      return <span><input {...common} type="file" multiple={field.props.allowMultipleSelection === true}
        onChange={(event) => change(Array.from(event.target.files ?? [], (file) => file.name))} />
        {Array.isArray(value) ? value.join(", ") : ""}</span>;
    case "Form.Dropdown":
    case "Form.TagPicker":
    case "List.Dropdown":
    case "Grid.Dropdown":
      return <select {...common} aria-label={textProp(field, "title") || common.placeholder || "选择"}
        multiple={field.type === "Form.TagPicker"}
        value={Array.isArray(value) ? value.map(String) : text}
        onChange={({ target }) => change(target.multiple
          ? Array.from(target.selectedOptions, (option) => option.value) : target.value)}>
        {fieldOptions(field).map((option) =>
          <option key={option.id} value={textProp(option, "value")}>{itemTitle(option)}</option>)}
      </select>;
    case "Form.TextField":
    case "Form.PasswordField":
      return <input {...common} type={field.type === "Form.PasswordField" ? 'password' : "text"}
        value={text} onChange={(event) => change(event.target.value)} />;
    default:
      return <span>{textProp(field, "text")} {textProp(field, "target")}</span>;
  }
}

export function PluginView(props: Props) {
  return <PluginScreen key={`${props.sessionId}:${props.root?.id}`} {...props} />;
}

function PluginScreen({
  root,
  items,
  selected,
  emptyText,
  sessionId = null,
  generation,
  platform = "macos",
  builtinActions = [],
  onRunAction,
  onNotice,
}: Props) {
  const item = items[selected] ?? null;
  // A Detail screen has no items but carries its own action panel, and a list
  // with no item at all may still offer actions of the screen itself.
  const empty = !item && root?.children.find((child) => child.type.endsWith(".EmptyView"));
  const actionSource = item ?? (empty && nodeProp(empty, "actions") ? empty : root);
  const [draft, setDraft] = useState<FormDraft>({});
  const formRef = useRef<HTMLFormElement>(null);
  const send = (handler: string | null, args: unknown[]) => {
    if (handler && sessionId) {
      void pluginDispatch(sessionId, handler, args).catch(() => onNotice?.("插件操作失败"));
    }
  };
  const renderLink = (field: RenderNode) => (
    <button type="button" title={textProp(field, "target")}
      onClick={() => send(handlerOf(field, "onOpen"), [])}>
      {textProp(field, "text") || textProp(field, "target")}
    </button>
  );
  const control = (field: RenderNode) => field.type === "Form.LinkAccessory" ?
    renderLink(field) : fieldControl(field, fieldValue(field, draft), (next) => {
    setDraft((previous) => ({ ...previous, [field.id]: next }));
    send(handlerOf(field, "onChange"), [next]);
  });

  // The view counts the trees it has seen when the controller does not hand
  // over its own number. A new tree invalidates the handler ids of the old
  // one, so a panel built from it must not survive.
  const seenTrees = useRef(0);
  const seenRoot = useRef<RenderNode | null>(root);
  if (seenRoot.current !== root) {
    seenRoot.current = root;
    seenTrees.current += 1;
  }
  const context: SessionContext = { sessionId, generation: generation ?? seenTrees.current };
  // Without a session there is nothing the rows could call: the handler ids of
  // a render tree are only reachable through the session that produced it. The
  // menu then stays closed and does not even claim the shortcut, so a launcher
  // that has not wired the session behaves exactly as before.
  const panelAvailable = sessionId !== null;

  const [panel, setPanel] = useState<ActionPanelState>(closedPanel);
  const panelRef = useRef(panel);
  panelRef.current = panel;
  const contextRef = useRef(context);
  contextRef.current = context;
  // What the open panel was built from. Both are compared by identity, so a
  // rebuild happens once per change and never feeds itself.
  const sourceRef = useRef<RenderNode | null>(null);
  const filterRef = useRef<HTMLInputElement | null>(null);
  const listRef = useRef<HTMLDivElement | null>(null);
  const composingRef = useRef(false);
  const restoreFocus = useRef<Element | null>(null);
  const runAction = useRef(onRunAction);
  runAction.current = onRunAction;
  const notice = useRef(onNotice);
  notice.current = onNotice;

  const snapshotFor = useCallback(
    (target: RenderNode | null): ActionPanelSnapshot =>
      buildActionPanel({
        sources: actionSourcesOf(target, "动作"),
        context: contextRef.current,
        builtins: builtinActions,
        platform,
      }),
    [builtinActions, platform],
  );

  const commit = useCallback((next: ActionPanelState) => {
    panelRef.current = next;
    setPanel(next);
  }, []);

  const apply = useCallback(
    (event: PanelEvent): PanelEffect => {
      const step = reducePanel(panelRef.current, event);
      commit(step.state);
      return step.effect;
    },
    [commit],
  );

  const returnFocus = useCallback(() => {
    const target = restoreFocus.current;
    restoreFocus.current = null;
    const focusable =
      target && typeof (target as HTMLElement).focus === "function"
        ? (target as HTMLElement)
        : null;
    if (focusable) {
      focusable.focus();
      return;
    }
    // Nothing to give the focus back to: the field of the launcher takes it, so
    // typing after Esc still reaches the search instead of nowhere.
    document.querySelector<HTMLInputElement>(".search input")?.focus();
  }, []);

  const close = useCallback(() => {
    apply({ type: "close" });
    sourceRef.current = null;
    returnFocus();
  }, [apply, returnFocus]);

  const open = useCallback(() => {
    restoreFocus.current = document.activeElement;
    const effect = apply({ type: "open", snapshot: snapshotFor(actionSource) });
    sourceRef.current = panelRef.current.open ? actionSource : null;
    if (!panelRef.current.open && effect.rejection) {
      notice.current?.(REJECTION_MESSAGE[effect.rejection]);
    }
  }, [actionSource, apply, snapshotFor]);

  // A run is started once: the row is marked as in flight before the call
  // leaves the view, so a held or doubled Enter cannot execute twice.
  const startRun = useCallback(
    (effect: PanelEffect) => {
      const { run, rejection } = effect;
      if (rejection) {
        notice.current?.(REJECTION_MESSAGE[rejection]);
        // A refusal means the rows were captured from a session or a tree that
        // is gone, so nothing may be rebuilt from it either.
        if (rejection !== "empty") sourceRef.current = null;
        return;
      }
      if (!run) return;
      const finish = (ok: boolean) => {
        apply({ type: "run-finished", actionId: run.actionId, ok });
        if (ok) {
          sourceRef.current = null;
          returnFocus();
        }
      };
      const handler = runAction.current;
      if (!handler) {
        if (run.handlerId === null || !run.sessionId) {
          // A launcher built-in the caller did not handle, or a row without a
          // handler: there is nothing to wait for.
          finish(true);
          return;
        }
        void pluginDispatch(run.sessionId, run.handlerId, formArguments(root, run.handlerId, draft))
          .then(() => finish(true))
          .catch((error: unknown) => {
            notice.current?.(String(error));
            finish(false);
          });
        return;
      }
      void Promise.resolve()
        .then(() => handler(run))
        .then((ok) => finish(ok !== false))
        .catch((error: unknown) => {
          notice.current?.(String(error));
          finish(false);
        });
    },
    [apply, returnFocus, root, draft],
  );

  // One listener for the whole window, on the capture phase, so the menu sees
  // a key before the launcher does and can keep the list below from moving,
  // running its primary action or hiding the panel while the menu is open.
  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (!panelAvailable) return;
      // Nothing is taken away from an IME that is composing: neither the
      // shortcut that opens the menu, nor Enter or Esc inside it.
      if (isComposing(asLauncherKey(event), composingRef.current)) return;
      const toggles = (event.metaKey || event.ctrlKey) && event.key.toLowerCase() === "k";
      if (toggles) {
        event.preventDefault();
        event.stopPropagation();
        if (panelRef.current.open) close();
        else open();
        return;
      }
      if (!panelRef.current.open) {
        if (formRef.current && event.key === "Enter" &&
            (event.metaKey || event.ctrlKey || event.target instanceof HTMLInputElement &&
              ["text", 'password', "search"].includes(event.target.type))) {
          event.preventDefault();
          event.stopPropagation();
          if (!event.repeat) formRef.current.requestSubmit();
        }
        return;
      }
      const action = keyAction(asLauncherKey(event), composingRef.current);
      if (action === "none") {
        // While the menu is open it owns the keyboard: a launcher level
        // shortcut must not switch the view away from under the menu.
        if ((event.metaKey || event.ctrlKey) && event.key === ",") {
          event.preventDefault();
          event.stopPropagation();
          return;
        }
        // Printable keys belong to the filter field: the rows narrow while the
        // user types, IME composition included.
        if (document.activeElement !== filterRef.current) filterRef.current?.focus();
        return;
      }
      event.preventDefault();
      event.stopPropagation();
      if (action === "move-down") {
        apply({ type: "move", delta: 1 });
      } else if (action === "move-up") {
        apply({ type: "move", delta: -1 });
      } else if (action === "run") {
        startRun(apply({ type: "run", context: contextRef.current }));
      } else if (action === "escape") {
        close();
      }
    };
    window.addEventListener("keydown", onKeyDown, true);
    return () => window.removeEventListener("keydown", onKeyDown, true);
  }, [apply, close, open, panelAvailable, startRun]);

  // The filter field owns the keyboard while the panel is open.
  useEffect(() => {
    if (!panel.open) return;
    filterRef.current?.focus();
    filterRef.current?.select();
  }, [panel.open]);

  // A session that ended, or a tree that moved on, takes the panel with it:
  // its rows point at handler ids that no longer exist.
  useEffect(() => {
    if (!panelRef.current.open) return;
    const effect = apply({
      type: "refresh",
      snapshot: null,
      context: contextRef.current,
    });
    if (effect.rejection) {
      sourceRef.current = null;
      notice.current?.(REJECTION_MESSAGE[effect.rejection]);
    }
  }, [apply, sessionId, context.generation]);

  // The selected item may change without a new tree, for instance through a
  // local filter. The panel follows the item instead of showing the rows of
  // the one that was selected when it opened.
  useEffect(() => {
    if (!panelRef.current.open) return;
    if (sourceRef.current === actionSource) return;
    sourceRef.current = actionSource;
    apply({
      type: "refresh",
      snapshot: snapshotFor(actionSource),
      context: contextRef.current,
    });
  }, [actionSource, apply, snapshotFor]);

  // Keep the highlighted row visible.
  useEffect(() => {
    if (!panel.open) return;
    const row = listRef.current?.querySelector(`[data-action-index="${panel.index}"]`);
    row?.scrollIntoView({ block: "nearest" });
  }, [panel.index, panel.open]);

  const rows = useMemo(() => visibleActions(panel), [panel]);
  const rowIndex = useMemo(() => {
    const index = new Map<string, number>();
    rows.forEach((action, position) => index.set(action.id, position));
    return index;
  }, [rows]);
  const highlighted = panel.open ? currentAction(panel) : null;
  const shortcutHint = platform === "windows" ? "Ctrl+K" : "⌘K";

  const overlay = panel.open ? (
    <div className="action-panel" style={overlayStyle} role="dialog" aria-label="动作">
      <div style={headStyle}>
        <input
          ref={filterRef}
          style={filterStyle}
          value={panel.query}
          placeholder={
            actionSource ? `筛选动作 · ${itemTitle(actionSource)}` : "筛选动作"
          }
          aria-label="筛选动作"
          spellCheck={false}
          autoComplete="off"
          onChange={(event) => apply({ type: "query", value: event.target.value })}
          onCompositionStart={() => {
            composingRef.current = true;
          }}
          onCompositionEnd={() => {
            composingRef.current = false;
          }}
        />
        <span style={hintStyle}>{shortcutHint}</span>
      </div>
      <div style={listStyle} ref={listRef}>
        {rows.length === 0 ? (
          <div className="empty">
            <div className="empty-title">没有匹配的动作</div>
            <div className="empty-hint">按 Esc 返回列表</div>
          </div>
        ) : (
          <ul className="results" role="listbox" aria-label="动作">
            {groupsOf(rows).map((group, groupIndex) => (
              <li key={`${groupIndex}-${group.title}`} style={groupItemStyle}>
                {group.title ? <div style={groupStyle}>{group.title}</div> : null}
                {group.actions.map((action) => {
                  const index = rowIndex.get(action.id) ?? 0;
                  const active = highlighted?.id === action.id;
                  return (
                    <div
                      key={action.id}
                      className={active ? "row selected" : "row"}
                      data-action-index={index}
                      role="option"
                      aria-selected={active}
                      onMouseEnter={() => apply({ type: "select", index })}
                      onClick={() => {
                        apply({ type: "select", index });
                        startRun(apply({ type: "run", context: contextRef.current }));
                      }}
                    >
                      <div className="row-main">
                        <span className="row-title">{action.title}</span>
                        {action.subtitle ? (
                          <span className="row-subtitle">{action.subtitle}</span>
                        ) : null}
                      </div>
                      {action.shortcut ? (
                        <span className="row-action">{action.shortcut}</span>
                      ) : null}
                    </div>
                  );
                })}
              </li>
            ))}
          </ul>
        )}
      </div>
    </div>
  ) : null;

  let body: ReactNode;
  if (!root) {
    body = <div className="empty">{emptyText}</div>;
  } else if (root.type === "Form") {
    const submit = actionsOf(root).find((action) => action.props.submitForm === true);
    const handler = (submit && handlerOf(submit, "onAction")) ?? handlerOf(root, "onSubmit");
    body = (
      <form ref={formRef} className="detail" autoComplete="off"
        onKeyDown={(event) => { if (event.key !== "Escape") event.stopPropagation(); }}
        onSubmit={(event) => {
          event.preventDefault();
          if (handler) send(handler, formArguments(root, handler, draft));
        }}>
        {root.children.map((field) => {
          if (field.type === "Form.Separator") return <hr key={field.id} />;
          const accessory = nodeProp(field, "accessory");
          return <label key={field.id} style={{ display: "grid", gap: 6, marginBottom: 12 }}>
            {textProp(field, "title")}
            {control(field)}
            {accessory && control(accessory)}
            <small>{textProp(field, "error") || textProp(field, "info")}</small>
          </label>;
        })}
        {handler && <button type="submit">{submit ? itemTitle(submit) : "提交"}</button>}
      </form>
    );
  } else if (root.type === "Detail") {
    body = detailBody(root, renderLink);
  } else if (items.length === 0) {
    body = <div className="empty">{empty ? <div>{itemTitle(empty)} {itemSubtitle(empty)}</div> : emptyText}</div>;
  } else {
    const grid = root.type === "Grid";
    const columns = Math.min(12, Math.max(1, Math.floor(Number(root.props.columns) || 4)));
    const detail = item && root.props.isShowingDetail !== false && nodeProp(item, "detail");
    const headings = new Map(root.children.filter((child) => child.type.endsWith(".Section"))
      .map((section) => [section.children.find((child) => items.includes(child)), textProp(section, "title")]));
    body = (
      <div style={detail ? { display: "grid", gridTemplateColumns: "1fr 1fr" } : undefined}>
      <ul className="results" style={grid ? { display: "grid", gap: 6,
        gridTemplateColumns: `repeat(${columns}, minmax(0, 1fr))` } : undefined}>
        {items.flatMap((entry, index) => {
          const action = primaryAction(entry);
          const content = textProp(entry, "content");
          return [
            headings.get(entry) && <li key={`heading-${entry.id}`} style={{ ...groupStyle, gridColumn: "1 / -1" }}>
              {headings.get(entry)}
            </li>,
            <li
              key={entry.id}
              style={grid ? { flexDirection: "column", minWidth: 0 } : undefined}
              className={index === selected ? "row selected" : "row"}
              data-index={index}
            >
              {grid && content && <span style={{ overflowWrap: "anywhere" }}>{content}</span>}
              <div className="row-main">
                <span className="row-title">{itemTitle(entry)}</span>
                {itemSubtitle(entry) ? (
                  <span className="row-subtitle">{itemSubtitle(entry)}</span>
                ) : null}
              </div>
              {action ? <span className="row-action">{textProp(action, "title")}</span> : null}
            </li>
          ];
        })}
      </ul>
      {detail && detailBody(detail, renderLink)}
      </div>
    );
  }

  const accessory = root && nodeProp(root, "searchBarAccessory");
  return (
    <>
      {accessory && <div onKeyDown={(event) => {
        if (event.key !== "Escape") event.stopPropagation();
      }}>{control(accessory)}</div>}
      {body}
      {overlay}
    </>
  );
}
