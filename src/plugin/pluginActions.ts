import { t, translateText } from "../i18n/i18n.ts";
//! The model and the keyboard state machine of the plugin action panel.
//!
//! A plugin item carries an `ActionPanel` in the render tree. `pluginTree.ts`
//! knows how to read it; this module turns what it finds into the rows of the
//! Raycast style action menu and decides what a key press does.
//!
//! Nothing here knows about React, about the backend or about the DOM. The
//! view hands its state to `reducePanel` and does what comes back, so the
//! whole panel — including which action is allowed to run — is testable
//! without a window.

import type { RenderValue } from "../types";

/** The platform decides how a shortcut hint reads. */
export type PanelPlatform = "macos" | "windows";

/**
//! What a row of the panel does.
//!
//! `plugin` rows call a handler of the plugin session. The other kinds are
//! offered by the launcher itself and never carry a plugin handler.
*/
export type ActionKind = "plugin" | "pin" | "clipboard" | "open" | "custom";

/** The session and the tree the panel was built from. */
export interface SessionContext {
  /** The session that owns the render tree, null when no plugin runs. */
  sessionId: string | null;
  /**
   * A number the controller owns. It changes with every render tree that was
   * applied, so a panel that was built from an older tree can be recognised.
   */
  generation: number;
}

/** One row of the action panel. */
export interface PanelAction {
  /** Stable inside a snapshot: plugin rows use the id of the tree node. */
  id: string;
  /** The heading the row is shown under. */
  group: string;
  kind: ActionKind;
  title: string;
  subtitle: string;
  /** The shortcut as shown, already formatted for the platform. */
  shortcut: string;
  /**
   * The handler of the plugin session, or null for a launcher built-in and
   * for a row the plugin declared without an `onAction`.
   */
  handlerId: string | null;
  /** The session and tree the handler belongs to. */
  sessionId: string;
  generation: number;
  /** True when the row was the focused one of the plugin. */
  primary: boolean;
}

/** A heading and the rows below it, in the order of the tree. */
export interface PanelGroup {
  title: string;
  actions: PanelAction[];
}

/** Everything the panel needs, captured from one render tree. */
export interface ActionPanelSnapshot {
  actions: PanelAction[];
  groups: PanelGroup[];
  /** The session and generation the snapshot belongs to. */
  context: SessionContext;
}

/**
//! One action as the tree reader hands it over.
//!
//! Reading props out of a render node is the job of `pluginTree.ts`; the panel
//! only models rows. Keeping this a plain record makes the whole panel — rows,
//! filtering, keys and the session rule — runnable without a renderer.
*/
export interface ActionSource {
  /** The id of the action node inside the tree. */
  id: number;
  /** The heading the plugin put above the action, empty when there is none. */
  group: string;
  title: string;
  subtitle: string;
  /** The raw `shortcut` prop, formatted later for the platform. */
  shortcut?: RenderValue;
  /** The handler of the action, or null when the row has no `onAction`. */
  handlerId: string | null;
  /** True for the action the plugin marked as focused. */
  primary: boolean;
}

/** A row the launcher adds itself, next to the rows of the plugin. */
export interface BuiltinAction {
  id: string;
  kind: Exclude<ActionKind, "plugin">;
  group: string;
  title: string;
  subtitle?: string;
  /** A shortcut already formatted, or a Raycast style shortcut object. */
  shortcut?: RenderValue;
}

/** A request to run one row, ready to be handed to the backend. */
export interface ActionRunRequest {
  actionId: string;
  title: string;
  /** Null for a launcher built-in: those never call a plugin handler. */
  handlerId: string | null;
  kind: ActionKind;
  /** The session the handler was captured in, not the session of now. */
  sessionId: string;
  generation: number;
}

/** Why a run was refused. */
export type ActionRejection = "no-session" | "stale-session" | "stale-tree" | "not-runnable" | "empty";

export interface ActionPanelState {
  open: boolean;
  snapshot: ActionPanelSnapshot | null;
  /** The text typed into the panel, narrowing the rows. */
  query: string;
  /** The highlighted row, counted inside the narrowed rows. */
  index: number;
  /** The id of the row whose run is in flight, null while idle. */
  executing: string | null;
}

export type PanelEvent =
  | { type: "open"; snapshot: ActionPanelSnapshot }
  | { type: "close" }
  | { type: "move"; delta: number }
  | { type: "query"; value: string }
  | { type: "select"; index: number }
  | { type: "run"; context: SessionContext }
  | { type: "run-finished"; actionId: string; ok: boolean }
  | { type: "refresh"; snapshot: ActionPanelSnapshot | null; context: SessionContext };

/** What the view has to do after one event. */
export interface PanelEffect {
  /** The row to run, or null when the event did not start a run. */
  run: ActionRunRequest | null;
  /** Why nothing was run. */
  rejection: ActionRejection | null;
}

export interface PanelStep {
  state: ActionPanelState;
  effect: PanelEffect;
}

/**
//! Wraps a movement inside the rows of the panel.
//!
//! The rule is the one of the result list, `nextIndex` in `keyboard.ts`. It is
//! written out here instead of imported so this module stays runnable by
//! `node --test`: a bare specifier would not resolve, and a type-only import
//! is all the panel needs from the rest of the front end. The test file
//! checks the two against each other.
*/
export function wrapIndex(current: number, delta: number, count: number): number {
  if (count <= 0) return 0;
  return (current + delta + count) % count;
}

/** The state of a closed panel. */
export function closedPanel(): ActionPanelState {
  return { open: false, snapshot: null, query: "", index: 0, executing: null };
}

const MODIFIER_GLYPHS: Record<PanelPlatform, Record<string, string>> = {
  macos: { cmd: "⌘", ctrl: "⌃", opt: "⌥", shift: "⇧", fn: "fn" },
  windows: { cmd: "Ctrl", ctrl: "Ctrl", opt: "Alt", shift: "Shift", fn: "Fn" },
};

const KEY_GLYPHS: Record<string, [string, string]> = {
  return: ["↩", "Enter"],
  enter: ["↩", "Enter"],
  esc: ["⎋", "Esc"],
  escape: ["⎋", "Esc"],
  space: ["␣", "Space"],
  tab: ["⇥", "Tab"],
  delete: ["⌫", "Del"],
  backspace: ["⌫", "Del"],
  up: ["↑", "Up"],
  down: ["↓", "Down"],
  left: ["←", "Left"],
  right: ["→", "Right"],
  home: ["↖", "Home"],
  end: ["↘", "End"],
  pageup: ["⇞", "PgUp"],
  pagedown: ["⇟", "PgDn"],
};

function readKey(value: RenderValue): string {
  if (typeof value === "string") return value.trim().toLowerCase();
  return "";
}

/**
//! Formats one shortcut for the platform.
//!
//! A plugin may hand the shortcut over as the object of the Raycast API, as
//! an array of those, or already as text. Anything else yields no hint, so a
//! malformed prop can never paint garbage next to a row.
*/
export function formatShortcut(value: RenderValue | undefined, platform: PanelPlatform): string {
  if (value === undefined || value === null) return "";
  if (typeof value === "string") return value.trim();
  if (Array.isArray(value)) {
    return value
      .map((entry) => formatShortcut(entry, platform))
      .filter((entry) => entry.length > 0)
      .join(" ");
  }
  if (typeof value !== "object") return "";
  const record = value as Record<string, RenderValue>;
  const glyphs = MODIFIER_GLYPHS[platform];
  const modifiers = record["modifiers"];
  const parts: string[] = [];
  for (const raw of Array.isArray(modifiers) ? modifiers : modifiers ? [modifiers] : []) {
    const glyph = glyphs[readKey(raw)];
    if (glyph) parts.push(glyph);
  }
  const key = readKey(record["key"]);
  if (key) {
    const glyph = KEY_GLYPHS[key];
    parts.push(glyph ? glyph[platform === "macos" ? 0 : 1] : key.toUpperCase());
  }
  // On macOS the glyphs are read as one cluster, ⌘⇧C. On Windows the words are
  // read with a separator, Ctrl+Shift+C.
  return parts.join(platform === "macos" ? "" : "+");
}

/**
//! Builds the panel of one item.
//!
//! The rows follow the order of the render tree, which is what a plugin
//! author expects and what makes the panel stable between two paints of the
//! same tree. Rows the plugin grouped under a section keep that heading;
//! everything else lands in the default heading. The rows the launcher adds
//! itself come last, in the order they were handed over.
*/
export function buildActionPanel(input: {
  /** The rows read from the tree, in the order the plugin declared them. */
  sources: readonly ActionSource[];
  context: SessionContext;
  /** The rows the launcher adds, e.g. pin or copy. */
  builtins?: readonly BuiltinAction[];
  platform?: PanelPlatform;
}): ActionPanelSnapshot {
  const platform = input.platform ?? "macos";
  const context: SessionContext = {
    sessionId: input.context.sessionId,
    generation: input.context.generation,
  };
  const sessionId = context.sessionId ?? "";
  const actions: PanelAction[] = [];
  for (const source of input.sources) {
    actions.push({
      id: `plugin:${source.id}`,
      group: source.group,
      kind: "plugin",
      title: source.title || t("plugin.action.untitled"),
      subtitle: source.subtitle,
      shortcut: formatShortcut(source.shortcut, platform),
      handlerId: source.handlerId,
      sessionId,
      generation: context.generation,
      primary: source.primary,
    });
  }
  for (const builtin of input.builtins ?? []) {
    actions.push({
      id: `builtin:${builtin.id}`,
      group: builtin.group,
      kind: builtin.kind,
      title: translateText(builtin.title),
      subtitle: builtin.subtitle ?? "",
      shortcut: formatShortcut(builtin.shortcut, platform),
      handlerId: null,
      sessionId,
      generation: context.generation,
      primary: false,
    });
  }
  return { actions, groups: groupsOf(actions), context };
}

/** Groups the rows, keeping the order they appear in. */
export function groupsOf(actions: readonly PanelAction[]): PanelGroup[] {
  const groups: PanelGroup[] = [];
  for (const action of actions) {
    const last = groups[groups.length - 1];
    if (last && last.title === action.group) {
      last.actions.push(action);
      continue;
    }
    groups.push({ title: action.group, actions: [action] });
  }
  return groups;
}

/** True when the row survives the text typed into the panel. */
export function matchesAction(action: PanelAction, query: string): boolean {
  const needle = query.trim().toLowerCase();
  if (needle === "") return true;
  const haystack = `${action.group} ${action.title} ${action.subtitle}`.toLowerCase();
  return haystack.includes(needle);
}

/** The rows the panel shows, in a stable order. */
export function visibleActions(state: ActionPanelState): PanelAction[] {
  if (!state.open || !state.snapshot) return [];
  return state.snapshot.actions.filter((action) => matchesAction(action, state.query));
}

/** The highlighted row, or null when nothing is highlighted. */
export function currentAction(state: ActionPanelState): PanelAction | null {
  const rows = visibleActions(state);
  return rows[state.index] ?? null;
}

/**
//! Whether a run request still belongs to the session and the tree of now.
//!
//! A panel stays open while the plugin keeps rendering. The rows were read
//! from one tree, and the handler ids of that tree are gone as soon as the
//! surface flushes again. Running one of them would either fail or — worse —
//! call a handler the plugin reused for something else. The session id and
//! the tree generation decide, never the row itself.
*/
export function authorizeActionRun(
  request: ActionRunRequest,
  context: SessionContext,
): { ok: true } | { ok: false; reason: ActionRejection } {
  if (!context.sessionId) return { ok: false, reason: "no-session" };
  if (request.sessionId !== context.sessionId) return { ok: false, reason: "stale-session" };
  if (request.generation !== context.generation) return { ok: false, reason: "stale-tree" };
  return { ok: true };
}

function step(state: ActionPanelState, effect: Partial<PanelEffect>): PanelStep {
  return {
    state,
    effect: { run: effect.run ?? null, rejection: effect.rejection ?? null },
  };
}

const NO_EFFECT: PanelEffect = { run: null, rejection: null };

/**
//! One event of the panel, as a pure transition.
//!
//! * `open` shows a snapshot and drops an empty one: a menu with no row is
//!   not a menu, and hiding the list behind it would be a dead end.
//! * `move` walks the narrowed rows and wraps around, which is the movement
//!   of the result list as well (`keyboard.ts`).
//! * `query` narrows the rows and puts the highlight back on the first one.
//! * `run` starts one row. While a row is in flight every further `run` is
//!   ignored, so a held or doubled Enter cannot execute twice.
//! * `run-finished` closes the panel on success and frees it on failure, so
//!   the row can be tried again.
//! * `refresh` drops the panel when the session or the tree moved on.
*/
export function reducePanel(state: ActionPanelState, event: PanelEvent): PanelStep {
  switch (event.type) {
    case "open": {
      if (event.snapshot.actions.length === 0) return step(closedPanel(), NO_EFFECT);
      return step(
        {
          open: true,
          snapshot: event.snapshot,
          query: "",
          index: 0,
          executing: null,
        },
        NO_EFFECT,
      );
    }
    case "close":
      // Idempotent: closing a panel that is already closed hands back the
      // very same state, so a doubled Esc cannot look like a change.
      return state.open ? step(closedPanel(), NO_EFFECT) : step(state, NO_EFFECT);
    case "move": {
      if (!state.open) return step(state, NO_EFFECT);
      const rows = visibleActions(state);
      if (rows.length === 0) return step(state, NO_EFFECT);
      return step(
        { ...state, index: wrapIndex(state.index, event.delta, rows.length) },
        NO_EFFECT,
      );
    }
    case "query": {
      if (!state.open) return step(state, NO_EFFECT);
      const query = event.value;
      if (query === state.query) return step(state, NO_EFFECT);
      // An empty narrowing keeps the panel open: closing it behind the back
      // of a user who is still typing would be a dead end. The highlight goes
      // back to the first row so a follow up Enter takes the top match.
      return step({ ...state, query, index: 0 }, NO_EFFECT);
    }
    case "select": {
      if (!state.open) return step(state, NO_EFFECT);
      const rows = visibleActions(state);
      if (event.index < 0 || event.index >= rows.length) return step(state, NO_EFFECT);
      return step({ ...state, index: event.index }, NO_EFFECT);
    }
    case "run": {
      if (!state.open) return step(state, { rejection: "empty" });
      // In flight: a second Enter does nothing at all.
      if (state.executing !== null) return step(state, NO_EFFECT);
      const action = currentAction(state);
      if (!action) return step(state, { rejection: "empty" });
      const request: ActionRunRequest = {
        actionId: action.id,
        title: action.title,
        handlerId: action.handlerId,
        kind: action.kind,
        sessionId: action.sessionId,
        generation: action.generation,
      };
      const authorized = authorizeActionRun(request, event.context);
      if (!authorized.ok) return step(closedPanel(), { rejection: authorized.reason });
      // A row of a plugin without `onAction` has nothing to call. Refusing it
      // beats pretending: the handler ids of the tree are the only way into a
      // plugin, and guessing one would run whatever sits in that slot.
      if (request.kind === "plugin" && request.handlerId === null) {
        return step(state, { rejection: "not-runnable" });
      }
      // The row is marked as in flight before the caller sends anything: from
      // here on a doubled Enter is a no-op. `handlerId` is null for a launcher
      // built-in, whose meaning the caller owns.
      return step({ ...state, executing: request.actionId }, { run: request });
    }
    case "run-finished": {
      if (!state.open) return step(state, NO_EFFECT);
      if (state.executing !== event.actionId) return step(state, NO_EFFECT);
      if (event.ok) return step(closedPanel(), NO_EFFECT);
      return step({ ...state, executing: null }, NO_EFFECT);
    }
    case "refresh": {
      if (!state.open || !state.snapshot) return step(state, NO_EFFECT);
      const snapshot = state.snapshot;
      const stale =
        snapshot.context.sessionId !== event.context.sessionId ||
        snapshot.context.generation !== event.context.generation;
      if (stale) return step(closedPanel(), { rejection: "stale-tree" });
      // A run in flight is never rewritten: the answer belongs to the row the
      // user picked, and moving it would let a later Enter run another row.
      if (state.executing !== null) return step(state, NO_EFFECT);
      if (!event.snapshot) return step(state, NO_EFFECT);
      const rows = event.snapshot.actions.filter((action) =>
        matchesAction(action, state.query),
      );
      const index = rows.length === 0 ? 0 : Math.min(state.index, rows.length - 1);
      return step({ ...state, snapshot: event.snapshot, index }, NO_EFFECT);
    }
  }
}
