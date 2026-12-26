import { t, translateText } from "../i18n/i18n";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { CSSProperties, ReactNode } from "react";
import type { MessageKey } from "../locales";

import { pluginDispatch } from "../ipc";
import { EmptyState } from "./ui/EmptyState";
import { isComposing, keyAction } from "../launcher/keyboard";
import { isActionShortcut, isSettingsShortcut } from "../interaction/contract";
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
} from "../plugin/pluginActions";
import {
  actionsOf, actionSourcesOf, fieldOptions, fieldValue, formArguments, formProblems,
  handlerOf, iconOf, itemSubtitle, itemTitle, markdownBlocks, nodeProp, primaryAction,
  textProp, formKeyDecision, formScope, iconGlyph, submitPlan, translatePluginText,
  type FormDraft, type SubmitPlan,
  type MarkdownNode, type PluginActionRow, type PluginIcon,
} from "../plugin/pluginTree";
import type { RenderNode, RenderValue } from "../types";

import { errorMessage } from "../i18n/i18n";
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
  /**
   * Opens a link of a plugin document. The launcher owns this: the runtime
   * already refused every scheme but `http`, `https`, `mailto` and `tel`, and
   * the host applies its own rules before anything is opened. Without it a link
   * is shown as text, and clicking it reports that opening is not wired.
   */
  onOpenLink?: (href: string) => void;
}

const REJECTION_MESSAGE: Record<ActionRejection, MessageKey> = {
  "no-session": "plugin.action.noSession",
  "stale-session": "plugin.action.staleSession",
  "stale-tree": "plugin.action.staleTree",
  "not-runnable": "plugin.action.notRunnable",
  empty: "plugin.action.empty",
};

/**
 * The screens the panel knows how to draw.
 *
 * A tree of another shape is not drawn as if it were one of these: the
 * panel says that the view is not supported instead of showing a list of
 * rows that belong to something else.
 */
const SUPPORTED_ROOTS = new Set(["Form", "Detail", "List", "Grid"]);

/**
 * The submission of a form.
 *
 * The handler is the one the plugin declared: the action of the panel that
 * submits, or the form itself. The plan says which values travel with the
 * call, or why the submission is refused. Both are computed here, away from
 * the markup, so the rule can be tested without a window.
 */
export function formSubmission(
  root: RenderNode | null,
  draft: FormDraft,
  inFlight = false,
): { handler: string | null; plan: SubmitPlan } {
  const submit = root
    ? actionsOf(root).find((action) => action.props.submitForm === true)
    : undefined;
  const handler = (submit && handlerOf(submit, "onAction")) ?? (root ? handlerOf(root, "onSubmit") : null);
  return { handler, plan: submitPlan(root, handler, draft, inFlight) };
}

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


//! A plugin document.
const mdStyle: CSSProperties = {
  color: "var(--text-dim)",
  fontSize: "var(--font-sm)",
  overflowWrap: "anywhere",
};

const mdParagraphStyle: CSSProperties = { margin: "0 0 var(--space-2)" };
const mdHeadingStyle: CSSProperties = {
  margin: "var(--space-3) 0 var(--space-2)",
  fontSize: "var(--font-md)",
  fontWeight: 600,
  color: "var(--text)",
};
const mdCodeStyle: CSSProperties = { fontFamily: "var(--font-mono, monospace)" };
const mdPreStyle: CSSProperties = {
  margin: "0 0 var(--space-2)",
  padding: "var(--space-2)",
  background: "var(--bg-elevated)",
  border: "1px solid var(--border)",
  borderRadius: "var(--radius-xs)",
  whiteSpace: "pre-wrap",
  fontFamily: "var(--font-mono, monospace)",
  fontSize: "var(--font-xs)",
};
const mdQuoteStyle: CSSProperties = {
  margin: "0 0 var(--space-2)",
  paddingLeft: "var(--space-3)",
  borderLeft: "2px solid var(--border-strong)",
};
const mdDividerStyle: CSSProperties = {
  margin: "var(--space-3) 0",
  border: "none",
  borderTop: "1px solid var(--border)",
};
const mdLinkStyle: CSSProperties = {
  border: "none",
  background: "transparent",
  padding: 0,
  color: "var(--accent)",
  cursor: "default",
  font: "inherit",
};
const mdImageStyle: CSSProperties = { display: "inline-flex", alignItems: "center", gap: 6 };
//! A link the runtime refused (an unallowed scheme) reads as text, not as a link
//! the panel would pretend to open.
const mdBlockedStyle: CSSProperties = { textDecoration: "line-through", color: "var(--text-faint)" };

const formFieldStyle: CSSProperties = {
  display: "grid",
  gap: 6,
  marginBottom: 12,
};
const formLabelStyle: CSSProperties = { fontSize: "var(--font-sm)" };
const requiredStyle: CSSProperties = { color: "var(--danger)" };
const formControlStyle: CSSProperties = { display: "flex", gap: "var(--space-2)", minWidth: 0 };
const formErrorStyle: CSSProperties = { color: "var(--danger)", fontSize: "var(--font-xs)" };
const formInfoStyle: CSSProperties = { color: "var(--text-faint)", fontSize: "var(--font-xs)" };

const gridTileStyle: CSSProperties = {
  display: "flex",
  alignItems: "center",
  justifyContent: "center",
  gap: "var(--space-2)",
  minHeight: 44,
  padding: "var(--space-2) 0",
};
const gridContentStyle: CSSProperties = { overflowWrap: "anywhere" };

//! How a row of the panel reads: a disabled row is dimmed, a destructive one
//! wears the danger colour.
function rowStyleOf(disabled: boolean, destructive: boolean): CSSProperties | undefined {
  if (disabled) return { opacity: 0.5 };
  if (destructive) return { color: "var(--danger)" };
  return undefined;
}

//! The picture of a grid tile. Raycast spells it `content`; Flickdash keeps a
//! descriptor there, so either prop may carry the icon.
function gridIcon(entry: RenderNode): PluginIcon {
  const icon = iconOf(entry);
  return icon.kind === "none" ? iconOf(entry, "content") : icon;
}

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
    metaKey: event.metaKey,
    ctrlKey: event.ctrlKey,
    repeat: event.repeat,
    nativeEvent: { isComposing: event.isComposing },
  };
}

/** A React key event in the shape `pluginTree.ts` reads, so one rule covers
 * both listeners. */
function syntheticKey(event: React.KeyboardEvent) {
  return {
    key: event.key,
    keyCode: event.keyCode,
    metaKey: event.metaKey,
    ctrlKey: event.ctrlKey,
    repeat: event.repeat,
    nativeEvent: { isComposing: event.nativeEvent?.isComposing === true },
  };
}

//! A glyph the panel draws for a plugin icon lives in `pluginTree.ts`, next to
//! the icon descriptor it resolves, so the mapping is testable without a window.

//! Styles of the plugin surface. Inline, so the panel does not depend on the
//! shared stylesheet knowing about markdown, grid tiles or form fields.
const tileStyle: CSSProperties = {
  display: "inline-flex",
  alignItems: "center",
  justifyContent: "center",
  flex: "none",
  width: "var(--row-icon)",
  height: "var(--row-icon)",
  borderRadius: 8,
  border: "1px solid var(--border)",
  background: "var(--bg-elevated)",
  fontSize: "var(--font-base)",
  lineHeight: 1,
};

/**
//! The icon tile of one item.
//!
//! `label` is the accessible name, so a screen reader says what the tile stands
//! for instead of a glyph. A blocked source reports its reason in the title, so
//! the refusal is visible rather than silent.
*/
function IconTile({ icon, label }: { icon: PluginIcon; label: string }) {
  if (icon.kind === "none") return null;
  const style: CSSProperties = {
    ...tileStyle,
    ...(icon.kind === "symbol" && icon.tint ? { color: icon.tint, borderColor: icon.tint } : {}),
    ...(icon.kind === "symbol" && icon.mask === "circle" ? { borderRadius: "50%" } : {}),
    ...(icon.kind === "blocked" ? { color: "var(--text-faint)" } : {}),
  };
  const title =
    icon.kind === "blocked"
      ? t("plugin.icon.blocked", { reason: icon.reason })
      : icon.kind === "symbol"
        ? icon.name
        : undefined;
  return (
    <span className="row-icon plugin-icon" style={style} role="img" aria-label={label} title={title}>
      {iconGlyph(icon)}
    </span>
  );
}

//! One inline run of a whitelisted markdown document.
function inlineNodes(nodes: readonly MarkdownNode[], onOpen: (href: string) => void): ReactNode[] {
  return nodes.map((node, index) => {
    const key = `${node.type}-${index}`;
    switch (node.type) {
      case "text":
        return <span key={key}>{node.text}</span>;
      case "strong":
        return <strong key={key}>{inlineNodes(node.children ?? [], onOpen)}</strong>;
      case "emphasis":
        return <em key={key}>{inlineNodes(node.children ?? [], onOpen)}</em>;
      case "strike":
        return <s key={key}>{inlineNodes(node.children ?? [], onOpen)}</s>;
      case "code":
        return <code key={key} className="md-code" style={mdCodeStyle}>{node.text}</code>;
      case "link": {
        const children = inlineNodes(node.children ?? [], onOpen);
        // A link whose scheme was refused keeps its text and loses its target.
        const href = typeof node.href === "string" ? node.href : null;
        if (!href) return <span key={key} className="md-blocked" style={mdBlockedStyle}>{children}</span>;
        return (
          <button key={key} type="button" className="md-link" style={mdLinkStyle} title={href}
            onClick={() => onOpen(href)}>
            {children}
          </button>
        );
      }
      case "image": {
        // Never an <img>: a remote source was refused by the runtime, and a
        // local asset needs a host capability the panel does not have. The alt
        // text stands in, so the document still reads.
        const icon: PluginIcon = typeof node.asset === "string"
          ? { kind: "asset", path: node.asset, tint: node.tint ?? null, mask: node.mask ?? null }
          : { kind: "blocked", reason: node.blocked ?? "no-source" };
        return (
          <span key={key} className="md-image" style={mdImageStyle} title={node.alt || undefined}>
            <IconTile icon={icon} label={node.alt || t("plugin.image.alt")} />
            {node.alt ? <span className="md-image-alt">{node.alt}</span> : null}
          </span>
        );
      }
      default:
        return null;
    }
  });
}

const HEADING_TAG = { 1: "h1", 2: "h2", 3: "h3", 4: "h4", 5: "h5", 6: "h6" } as const;

//! A whitelisted markdown document, rendered as elements the panel knows.
function Markdown({ blocks, onOpen }: { blocks: readonly MarkdownNode[]; onOpen: (href: string) => void }) {
  if (blocks.length === 0) return null;
  return (
    <div className="markdown" style={mdStyle}>
      {blocks.map((block, index) => {
        const key = `${block.type}-${index}`;
        switch (block.type) {
          case "heading": {
            const Tag = HEADING_TAG[(block.level ?? 1) as keyof typeof HEADING_TAG] ?? "h3";
            return (
              <Tag key={key} className={`md-h md-h${block.level ?? 1}`} style={mdHeadingStyle}>
                {inlineNodes(block.children ?? [], onOpen)}
              </Tag>
            );
          }
          case "paragraph":
            return <p key={key} className="md-p" style={mdParagraphStyle}>
              {inlineNodes(block.children ?? [], onOpen)}
            </p>;
          case "code":
            return (
              <pre key={key} className="md-pre" style={mdPreStyle}>
                <code>{block.text}</code>
              </pre>
            );
          case "quote":
            return (
              <blockquote key={key} className="md-quote" style={mdQuoteStyle}>
                <Markdown blocks={block.children ?? []} onOpen={onOpen} />
              </blockquote>
            );
          case "divider":
            return <hr key={key} className="md-divider" style={mdDividerStyle} />;
          case "list": {
            const seen = new Map<string, number>();
            const items = (block.items ?? []).map((item) => {
              const signature = (item.children ?? [])
                .map((child) => child.text ?? child.href ?? child.type)
                .join("");
              const count = seen.get(signature) ?? 0;
              seen.set(signature, count + 1);
              return <li key={`li-${signature}-${count}`}>{inlineNodes(item.children ?? [], onOpen)}</li>;
            });
            return block.ordered ? <ol key={key} className="md-list">{items}</ol> : <ul key={key} className="md-list">{items}</ul>;
          }
          default:
            return null;
        }
      })}
    </div>
  );
}

function detailBody(
  node: RenderNode,
  renderLink: (field: RenderNode) => ReactNode,
  openDocument: (href: string) => void,
) {
  return (
    <div className="detail" style={{ minWidth: 0, overflowWrap: "anywhere" }}>
      <div className="detail-title">{textProp(node, "title")}</div>
      <Markdown blocks={markdownBlocks(node)} onOpen={openDocument} />
      <div className="detail-metadata">
        {nodeProp(node, "metadata")?.children.map((entry) =>
          entry.type.endsWith(".Separator") ? <hr key={entry.id} /> :
            entry.type.endsWith(".TagList") ? (
              // A tag list is a list of tags, not a sentence: every tag is
              // its own entry, so a document with two tags shows two.
              <p key={entry.id} className="detail-tags">
                {textProp(entry, "title") === "" ? null : <strong>{textProp(entry, "title")}</strong>}
                {entry.children.map((tag) => (
                  <span key={tag.id} className="detail-tag">{textProp(tag, "text")}</span>
                ))}
              </p>
            ) : (
              <p key={entry.id}>
                {textProp(entry, "title") === "" ? null : <strong>{textProp(entry, "title")}</strong>}
                {textProp(entry, "title") === "" ? null : " "}
                {entry.type.endsWith(".Link") ? renderLink(entry) :
                  textProp(entry, "text") || textProp(entry, "value")}
              </p>
            ))}
      </div>
    </div>
  );
}

//! One control of a form field.
//!
//! `composing` reports the IME: while a composition is running the form must
//! not treat Enter as a submit, and the launcher must not treat it as a key.
function fieldControl(
  field: RenderNode,
  value: RenderValue,
  change: (next: RenderValue) => void,
  composing?: (next: boolean) => void,
) {
  const text = typeof value === "string" ? value : "";
  const common = {
    placeholder: textProp(field, "placeholder"),
    autoFocus: field.props.autoFocus === true,
    disabled: field.props.disabled === true,
    required: field.props.required === true,
    ...(composing
      ? {
        onCompositionStart: () => composing(true),
        onCompositionEnd: () => composing(false),
      }
      : {}),
  };
  switch (field.type) {
    case "Form.Checkbox":
      return <span><input {...common} type="checkbox" checked={value === true}
        onChange={(event) => change(event.target.checked)} />
        {textProp(field, "title") === "" ? textProp(field, "label") : null}</span>;
    case "Form.TextArea":
      return <textarea {...common} aria-invalid={field.props.error ? true : undefined}
        value={text} onChange={(event) => change(event.target.value)} />;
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
      return <select {...common} aria-label={textProp(field, "title") || common.placeholder || t("plugin.select.aria")}
        multiple={field.type === "Form.TagPicker"}
        value={Array.isArray(value) ? value.map(String) : text}
        onChange={({ target }) => change(target.multiple
          ? Array.from(target.selectedOptions, (option) => option.value) : target.value)}>
        {fieldOptions(field).map((option) =>
          <option key={option.id} value={textProp(option, "value")}>{itemTitle(option)}</option>)}
      </select>;
    case "Form.TextField":
    case "Form.PasswordField": {
      // A password is never echoed anywhere but the control itself: it stays out
      // of the tree (the runtime redacts it), out of the panel and out of any
      // message, and `autoComplete="new-password"` keeps a browser from
      // offering to fill one in.
      const secret = field.type === "Form.PasswordField";
      return <input {...common} type={secret ? "password" : "text"}
        aria-invalid={field.props.error ? true : undefined}
        autoComplete={secret ? "new-password" : "off"}
        value={text} onChange={(event) => change(event.target.value)} />;
    }
    default:
      // A field the panel does not know is not drawn as a text field: the
      // user is told that the field is not supported instead of getting a
      // control that would never report a value.
      return (
        <span className="form-unsupported" title={field.type}>
          {t("plugin.form.unsupported")} · {field.type}
        </span>
      );
  }
}

export function PluginView(props: Props) {
  // One mount per session and per root node: the draft of a form is component
  // state, so a new session — or a screen the plugin replaced — starts empty.
  // That is what keeps session A's draft out of session B's fields.
  return <PluginScreen key={formScope(props.sessionId ?? null, props.root)} {...props} />;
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
  onOpenLink,
}: Props) {
  const item = items[selected] ?? null;
  // A Detail screen has no items but carries its own action panel, and a list
  // with no item at all may still offer actions of the screen itself.
  const empty = !item && root?.children.find((child) => child.type.endsWith(".EmptyView"));
  const actionSource = item ?? (empty && nodeProp(empty, "actions") ? empty : root);
  const [draft, setDraft] = useState<FormDraft>({});
  const formRef = useRef<HTMLFormElement>(null);
  //! True while a submission is on its way, so a doubled Enter sends once.
  const submitting = useRef(false);
  const send = (handler: string | null, args: unknown[]) => {
    if (handler && sessionId) {
      void pluginDispatch(sessionId, handler, args).catch(() => onNotice?.(t("plugin.error.dispatchFailed")));
    }
  };
  //! Opens a link of a plugin document. Without the launcher wiring it, the
  //! click says so instead of doing nothing at all.
  const openDocument = (href: string) => {
    if (onOpenLink) {
      onOpenLink(href);
      return;
    }
    onNotice?.(t("plugin.error.openLinkHost"));
  };
  const renderLink = (field: RenderNode) => (
    <button type="button" title={textProp(field, "target")}
      onClick={() => send(handlerOf(field, "onOpen"), [])}>
      {textProp(field, "text") || textProp(field, "target")}
    </button>
  );
  /**
   * The value a control shows.
   *
   * A password is only ever the one the user typed: a value that
   * came with the tree is never drawn, so a secret cannot end up in the
   * markup of the panel.
   */
  const controlValue = (field: RenderNode): RenderValue => {
    if (field.type === "Form.PasswordField") {
      return Object.hasOwn(draft, field.id) ? draft[field.id] : "";
    }
    return fieldValue(field, draft);
  };
  const composingRef = useRef(false);
  const control = (field: RenderNode) => field.type === "Form.LinkAccessory" ?
    renderLink(field) : fieldControl(field, controlValue(field), (next) => {
    setDraft((previous) => ({ ...previous, [field.id]: next }));
    // A value the plugin declared as a secret is reported as "changed" only:
    // the handler belongs to the session, which already has the value.
    send(handlerOf(field, "onChange"), field.props.secret === true ? [] : [next]);
  }, (next) => { composingRef.current = next; });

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
  const restoreFocus = useRef<Element | null>(null);
  const runAction = useRef(onRunAction);
  runAction.current = onRunAction;
  const notice = useRef(onNotice);
  notice.current = onNotice;

  //! The plugin rows of the panel that is open, by the id the panel uses.
  //!
  //! `pluginActions.ts` models the rows it was given; the two flags the view
  //! paints — `disabled` and `destructive` — are read back from the tree nodes
  //! the rows came from, so no shared model has to change for them.
  const rowFlags = useRef(new Map<string, PluginActionRow>());

  const snapshotFor = useCallback(
    (target: RenderNode | null): ActionPanelSnapshot => {
      const sources = actionSourcesOf(target, t("plugin.action.heading"));
      rowFlags.current = new Map(sources.map((row) => [`plugin:${row.id}`, row]));
      return buildActionPanel({
        sources,
        context: contextRef.current,
        builtins: builtinActions,
        platform,
      });
    },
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
      notice.current?.(t(REJECTION_MESSAGE[effect.rejection]));
    }
  }, [actionSource, apply, snapshotFor]);

  // A run is started once: the row is marked as in flight before the call
  // leaves the view, so a held or doubled Enter cannot execute twice.
  const startRun = useCallback(
    (effect: PanelEffect) => {
      const { run, rejection } = effect;
      if (rejection) {
        notice.current?.(t(REJECTION_MESSAGE[rejection]));
        // A refusal means the rows were captured from a session or a tree that
        // is gone, so nothing may be rebuilt from it either.
        if (rejection !== "empty") sourceRef.current = null;
        return;
      }
      if (!run) return;
      // A row the plugin declared disabled may not run, whatever key was
      // pressed. The panel keeps its state so the user can pick another row.
      if (rowFlags.current.get(run.actionId)?.disabled) {
        notice.current?.(t("plugin.action.unavailable"));
        return;
      }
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
            notice.current?.(errorMessage(error));
            finish(false);
          });
        return;
      }
      void Promise.resolve()
        .then(() => handler(run))
        .then((ok) => finish(ok !== false))
        .catch((error: unknown) => {
          notice.current?.(errorMessage(error));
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
      const toggles = isActionShortcut(event);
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
          // A held Enter submits once, and a composition never submits: the rule
          // is the one the form itself applies, so both paths agree.
          if (formKeyDecision(asLauncherKey(event), composingRef.current,
            { inFlight: submitting.current }) === "submit") {
            formRef.current.requestSubmit();
          }
        }
        return;
      }
      const action = keyAction(asLauncherKey(event), composingRef.current);
      if (action === "none") {
        // While the menu is open it owns the keyboard: a launcher level
        // shortcut must not switch the view away from under the menu.
        if (isSettingsShortcut(event)) {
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
  // A tree that moved on is a new form: the submission of the old one is over,
  // and the draft belongs to the fields of that tree.
  useEffect(() => {
    submitting.current = false;
  }, [root]);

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
      notice.current?.(t(REJECTION_MESSAGE[effect.rejection]));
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
    <div className="action-panel" style={overlayStyle} role="dialog" aria-label={t("plugin.action.heading")}>
      <div style={headStyle}>
        <input
          ref={filterRef}
          style={filterStyle}
          value={panel.query}
          placeholder={
            actionSource
              ? t("plugin.action.filterWithSource", { source: itemTitle(actionSource) })
              : t("plugin.action.filter")
          }
          aria-label={t("plugin.action.filter")}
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
          <EmptyState
            artwork="plugins"
            title={t("plugin.action.noMatch")}
            hint={t("plugin.action.escHint")}
          />
        ) : (
          <ul className="results" role="listbox" aria-label={t("plugin.action.heading")}>
            {groupsOf(rows).map((group) => (
              <li key={`${group.title}:${group.actions[0]?.id ?? "empty"}`} style={groupItemStyle}>
                {group.title ? <div style={groupStyle}>{group.title}</div> : null}
                {group.actions.map((action) => {
                  const index = rowIndex.get(action.id) ?? 0;
                  const active = highlighted?.id === action.id;
                  const flags = rowFlags.current.get(action.id);
                  const disabled = flags?.disabled === true;
                  const destructive = flags?.destructive === true;
                  const classes = [
                    active ? "row selected" : "row",
                    disabled ? "row-disabled" : "",
                    destructive ? "row-destructive" : "",
                  ].filter((name) => name !== "").join(" ");
                  return (
                    <div
                      key={action.id}
                      className={classes}
                      style={rowStyleOf(disabled, destructive)}
                      data-action-index={index}
                      role="option"
                      aria-selected={active}
                      aria-disabled={disabled || undefined}
                      onMouseEnter={() => apply({ type: "select", index })}
                      onClick={() => {
                        apply({ type: "select", index });
                        startRun(apply({ type: "run", context: contextRef.current }));
                      }}
                    >
                      <div className="row-main">
                        <span className="row-title">{translateText(action.title)}</span>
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
    const { handler } = formSubmission(root, draft, submitting.current);
    // The rules the plugin declared, read from the tree. A submission that
    // breaks one is refused here and the reason is shown on the field, so the
    // plugin is never called with a value it said it needs.
    const problems = formProblems(root, draft);
    const problemOf = new Map(problems.map((problem) => [problem.id, problem]));
    body = (
      <form ref={formRef} className="detail" autoComplete="off" noValidate
        onKeyDown={(event) => {
          if (event.key === "Escape") return;
          event.stopPropagation();
          // An IME that is composing owns Enter: it confirms the candidate, not
          // the form.
          if (formKeyDecision(syntheticKey(event), composingRef.current,
            { inFlight: submitting.current }) === "ignore") {
            event.preventDefault();
          }
        }}
        onSubmit={(event) => {
          event.preventDefault();
          const plan = formSubmission(root, draft, submitting.current).plan;
          if (plan.refusal === "invalid") {
            const first = plan.problems[0];
            notice.current?.(`${first.label}：${first.message}`);
            return;
          }
          if (plan.refusal !== null || plan.args === null) return;
          // One submit at a time: a doubled Enter or a held button sends the
          // values once, and the next tree clears the flag.
          submitting.current = true;
          send(handler, plan.args);
        }}>
        {root.children.map((field) => {
          if (field.type === "Form.Separator") return <hr key={field.id} className="form-divider" />;
          if (field.type === "Form.Description") {
            return <p key={field.id} className="form-description">{textProp(field, "text")}</p>;
          }
          const accessory = nodeProp(field, "accessory");
          const problem = problemOf.get(field.id);
          return (
            <label key={field.id} className="form-field" style={formFieldStyle}
              data-invalid={problem ? "true" : undefined}>
              <span className="form-label" style={formLabelStyle}>
                {textProp(field, "title")}
                {field.props.required === true ? (
                  <span className="form-required" style={requiredStyle}> *</span>
                ) : null}
              </span>
              <span className="form-control" style={formControlStyle}>
                {control(field)}
                {accessory && control(accessory)}
              </span>
              {problem ? (
                <small className="form-error" style={formErrorStyle} role="alert">
                  {problem.label}：{problem.message}
                </small>
              ) : null}
              <small className="form-info" style={formInfoStyle}>
                {translatePluginText(textProp(field, "error"), field) ||
                  translatePluginText(textProp(field, "info"), field)}
              </small>
            </label>
          );
        })}
        {handler ? (
          <button type="submit" disabled={problems.length > 0}>
            {submit ? itemTitle(submit) : t("plugin.form.submit")}
          </button>
        ) : null}
      </form>
    );
  } else if (root.type === "Detail") {
    body = detailBody(root, renderLink, openDocument);
  } else if (!SUPPORTED_ROOTS.has(root.type)) {
    // A screen of a shape the panel does not draw is not drawn as a list:
    // the plugin is told that its view is not supported, so nothing of it
    // can be run by accident.
    body = (
      <EmptyState
        artwork="plugins"
        title={t("plugin.view.unsupported")}
        hint={root.type}
      />
    );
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
              {!grid && <IconTile icon={iconOf(entry)} label={itemTitle(entry)} />}
              {grid && <span className="grid-tile" style={gridTileStyle}>
                <IconTile icon={gridIcon(entry)} label={itemTitle(entry)} />
                {content && <span className="grid-content" style={gridContentStyle}>{content}</span>}
              </span>}
              <div className="row-main">
                <span className="row-title">{itemTitle(entry)}</span>
                {itemSubtitle(entry) ? (
                  <span className="row-subtitle">{itemSubtitle(entry)}</span>
                ) : null}
              </div>
              {action ? (
                      <span className="row-action">{translateText(textProp(action, "title"))}</span>
                    ) : null}
            </li>
          ];
        })}
      </ul>
      {detail && detailBody(detail, renderLink, openDocument)}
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
