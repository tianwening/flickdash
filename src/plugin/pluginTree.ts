import { isMessageKey, t, type MessageVars } from "../i18n/i18n.ts";
import type { RenderNode, RenderTree, RenderValue } from "../types";
import type { ActionSource } from "./pluginActions";

//! One picture the runtime normalised. See `plugin-runtime/src/icons.js`.
//!
//! `asset` never reaches the view: showing pixels needs a host capability that
//! does not exist yet, so the view falls back to the tile of `symbol`, and the
//! only thing an `asset` gives is a reason to know that something was refused
//! (`blocked`). A remote URL is refused in the runtime and never arrives here.
export type PluginIcon =
  | { kind: "none" }
  | { kind: "symbol"; name: string; tint: string | null; mask: string | null }
  | { kind: "asset"; path: string; tint: string | null; mask: string | null }
  | { kind: "blocked"; reason: string };

//! One block of a whitelisted markdown document.
export interface MarkdownNode {
  type: string;
  text?: string;
  level?: number;
  lang?: string;
  ordered?: boolean;
  href?: string;
  blocked?: string;
  symbol?: string;
  asset?: string;
  alt?: string;
  tint?: string;
  mask?: string;
  children?: MarkdownNode[];
  items?: MarkdownNode[];
}

export function handlerOf(node: RenderNode, prop: string): string | null {
  const value = node.props[prop];
  if (value && typeof value === "object" && !Array.isArray(value)) {
    const handle = (value as Record<string, RenderValue>)["$fn"];
    if (typeof handle === "string") return handle;
  }
  return null;
}

export function textProp(node: RenderNode, prop: string): string {
  const value = node.props[prop];
  return typeof value === "string" ? value : "";
}

export function nodeProp(node: RenderNode, prop: string): RenderNode | null {
  const value = node.props[prop];
  if (value && typeof value === "object" && !Array.isArray(value)) {
    const candidate = value as unknown as RenderNode;
    if (typeof candidate.type === "string" && candidate.props && Array.isArray(candidate.children)) {
      return candidate;
    }
  }
  return null;
}

export function fieldOptions(node: RenderNode): RenderNode[] {
  return node.children.flatMap((child) =>
    child.type.endsWith(".Section") ? child.children : [child],
  ).filter((child) => child.type === `${node.type}.Item`);
}

export type FormDraft = Record<number, RenderValue>;

//! One row of a plugin action panel, with the props the panel shows.
//!
//! It extends `ActionSource`, so the state machine of `pluginActions.ts` keeps
//! taking exactly what it always took; the two extra flags are read by the view.
export interface PluginActionRow extends ActionSource {
  /** The plugin declared the row as not runnable right now. */
  disabled: boolean;
  /** A destructive row, painted in the danger colour. */
  destructive: boolean;
}

export function fieldValue(field: RenderNode, draft: FormDraft): RenderValue {
  const value = field.props.value !== undefined ? field.props.value
    : Object.hasOwn(draft, field.id) ? draft[field.id] : field.props.defaultValue;
  switch (field.type) {
    case "Form.Checkbox": return value === true;
    case "Form.FilePicker":
    case "Form.TagPicker": return Array.isArray(value) ? value : [];
    case "Form.DatePicker":
      if (value && typeof value === "object" && !Array.isArray(value)) return value.$date ?? null;
      return value || null;
    default:
      return typeof value === "string" ? value : textProp(fieldOptions(field)[0] ?? field, "value");
  }
}

//! The picture of one node, or `{ kind: "none" }`.
//!
//! Anything that is not a descriptor the runtime produced is dropped: the view
//! must never build a URL out of a prop a plugin wrote.
export function iconOf(node: RenderNode | null, prop = "icon"): PluginIcon {
  const value = node?.props?.[prop];
  if (!value || typeof value !== "object" || Array.isArray(value)) return { kind: "none" };
  const record = value as Record<string, RenderValue>;
  const kind = record["kind"];
  const tint = typeof record["tint"] === "string" ? record["tint"] : null;
  const mask =
    record["mask"] === "circle" || record["mask"] === "roundedRectangle" ? record["mask"] : null;
  if (kind === "symbol" && typeof record["name"] === "string" && record["name"] !== "") {
    return { kind: "symbol", name: record["name"], tint, mask };
  }
  if (kind === "asset" && typeof record["path"] === "string" && record["path"] !== "") {
    return { kind: "asset", path: record["path"], tint, mask };
  }
  if (kind === "blocked") {
    return { kind: "blocked", reason: typeof record["reason"] === "string" ? record["reason"] : "" };
  }
  return { kind: "none" };
}

//! The whitelisted document of a `Detail`, or an empty list.
//!
//! The runtime parses markdown into these blocks (`plugin-runtime/src/markdown.js`);
//! a raw string is read as one paragraph so an older tree still shows its text
//! instead of nothing. HTML in the source never becomes an element, because the
//! view renders only the node types it knows.
export function markdownBlocks(node: RenderNode | null, prop = "markdown"): MarkdownNode[] {
  const value = node?.props?.[prop];
  if (Array.isArray(value)) {
    return value.flatMap((entry) => (asMarkdownNode(entry) ? [entry as unknown as MarkdownNode] : []));
  }
  if (typeof value === "string" && value !== "") {
    return [{ type: "paragraph", children: [{ type: "text", text: value }] }];
  }
  return [];
}

//! The node types the view knows. Anything else is dropped.
export const MARKDOWN_NODES = new Set([
  "paragraph", "heading", "code", "quote", "divider", "list", "list-item",
  "text", "emphasis", "strong", "strike", "link", "image",
]);

function asMarkdownNode(value: RenderValue): boolean {
  if (!value || typeof value !== "object" || Array.isArray(value)) return false;
  const type = (value as Record<string, RenderValue>)["type"];
  return typeof type === "string" && MARKDOWN_NODES.has(type);
}

//! The text of a markdown tree, for the search filter and the empty state.
export function markdownText(blocks: readonly MarkdownNode[]): string {
  const parts: string[] = [];
  const visit = (node: MarkdownNode): void => {
    // A node the whitelist does not know contributes nothing, not even its text:
    // whatever the view cannot render must not turn up in a filter either.
    if (!MARKDOWN_NODES.has(node.type)) return;
    if (typeof node.text === "string") parts.push(node.text);
    for (const child of node.children ?? []) visit(child);
    for (const child of node.items ?? []) visit(child);
  };
  for (const block of blocks) visit(block);
  return parts.join(" ");
}

//! The links a document may open, already judged by the runtime.
//!
//! A link without an `href` was refused (an unallowed scheme); the view shows
//! its text and nothing else. This is the only place a document target is read,
//! so a renderer can never be handed a URL that did not pass the whitelist.
export function markdownLinks(blocks: readonly MarkdownNode[]): string[] {
  const links: string[] = [];
  const visit = (node: MarkdownNode): void => {
    if (node.type === "link" && typeof node.href === "string") links.push(node.href);
    for (const child of node.children ?? []) visit(child);
    for (const child of node.items ?? []) visit(child);
  };
  for (const block of blocks) visit(block);
  return links;
}

//! The glyph the panel draws for a resolved icon.
//!
//! The panel has no icon font and no way to load pixels, so a picture becomes a
//! stable character in a themed tile. A name outside the table falls back to its
const ICON_GLYPHS: Record<string, string> = {
  "add-person": "👤", "app-window": "🗔", "arrow-clockwise": "↻",
  "arrow-counter-clockwise": "↺", "arrow-down": "↓", "arrow-left": "←",
  "arrow-right": "→", "arrow-up": "↑", "at-symbol": "@", "bank-note": "💵",
  "bar-chart": "📊", "bell": "🔔", "bike": "🚲", "bluetooth": "ᛒ", "boat": "⛵",
  "bold": "B", "bolt": "⚡", "book": "📖", "bookmark": "🔖", "box": "📦",
  "brush": "🖌", "bubble": "💬", "bug": "🐞", "building": "🏢",
  "bullet-points": "•", "calculator": "🧮", "calendar": "📅", "camera": "📷",
  "car": "🚗", "cart": "🛒", "cd": "💿", "check-circle": "✓", "check-rosette": "✓",
  "checkmark": "✓", "chevron-down": "˅", "chevron-left": "‹", "chevron-right": "›",
  "chevron-up": "˄", "circle": "○", "circle-filled": "●", "circle-progress-75": "◔",
  "clipboard": "⧉", "clock": "🕒", "cloud": "☁", "code": "</>", "cog": "⚙",
  "coin": "🪙", "command": "⌘", "compass": "🧭", "copy-clipboard": "⧉",
  "credit-card": "💳", "crosshair": "⊕", "crown": "👑", "database": "🗄",
  "delete": "⌫", "desktop": "🖥", "document": "📄", "dot": "•", "download": "↓",
  "droplet": "💧", "envelope": "✉", "exclamationmark": "!", "eye": "👁",
  "eye-disabled": "🚫", "female": "♀", "film": "🎞", "filter": "⌃", "flag": "🚩",
  "flame": "🔥", "folder": "📁", "font": "A", "forward": "⏩",
  "game-controller": "🎮", "gear": "⚙", "gift": "🎁", "globe": "🌐", "grid": "▦",
  "hammer": "🔨", "hashtag": "#", "headphones": "🎧", "heart": "♥", "house": "⌂",
  "image": "🖼", "info": "ℹ", "italic": "I", "key": "🔑", "keyboard": "⌨",
  "layers": "☰", "level": "📐", "light-bulb": "💡", "link": "🔗", "list": "≡",
  "location": "📍", "lock": "🔒", "magnifying-glass": "🔍", "male": "♂",
  "map": "🗺", "microphone": "🎤", "minus": "−", "mobile": "📱", "moon": "☾",
  "mountains": "⛰", "mouse": "🖱", "multiply": "×", "music": "♫",
  "new-document": "📄", "paperclip": "📎", "pause": "⏸", "pencil": "✎",
  "person": "👤", "phone": "📞", "pie-chart": "🥧", "pin": "📍",
  "pin-disabled": "🚫", "play": "▶", "plug": "🔌", "plus": "+", "power": "⏻",
  "print": "🖨", "questionmark": "?", "quote": "❝", "receipt": "🧾",
  "repeat": "🔁", "rocket": "🚀", "rss": "📡", "scissors": "✂", "shield": "🛡",
  "shuffle": "🔀", "sidebar": "◧", "signal-1": "▁", "signal-2": "▃",
  "signal-3": "▅", "sim-card": "💳", "speaker": "🔊", "square": "▢", "star": "★",
  "stop": "⏹", "sun": "☀", "tag": "🏷", "target": "◎", "terminal": "⌨",
  "text": "¶", "timer": "⏱", "trash": "🗑", "tree": "🌳", "trophy": "🏆",
  "truck": "🚚", "umbrella": "☂", "undo": "↶", "upload": "↑", "user": "👤",
  "video": "🎬", "wallet": "👛", "warning": "⚠", "wrench": "🔧", "x-mark": "✕",
};

//! first letter, and a local asset or a refused source to a neutral square: the
//! only honest thing the view can do without fetching anything.
export function iconGlyph(icon: PluginIcon): string {
  if (icon.kind === "symbol") {
    return ICON_GLYPHS[icon.name] ?? icon.name.slice(0, 1).toUpperCase();
  }
  return "▢";
}

//! The label of one field, which is what a validation message names.
export function fieldLabel(field: RenderNode): string {
  return textProp(field, "title") || textProp(field, "label") || textProp(field, "id") || t("plugin.form.defaultField");
}

//! A field the runtime refuses, with the reason it shows.
export interface FieldProblem {
  id: number;
  name: string;
  label: string;
  message: string;
  secret: boolean;
}

const TEXT_FIELD = new Set(["Form.TextField", "Form.PasswordField", "Form.TextArea"]);

//! Required and length rules, checked in the panel before anything is sent.
//!
//! The runtime checks the same rules again (`plugin-runtime/src/validation.js`),
//! so a launcher that forgets to check cannot submit a value the plugin said it
//! needs. Both read the props of the tree, never a hard-coded list.
export function formProblems(root: RenderNode | null, draft: FormDraft): FieldProblem[] {
  if (root?.type !== "Form") return [];
  const problems: FieldProblem[] = [];
  for (const field of formFields(root)) {
    const value = fieldValue(field, draft);
    const message = fieldProblem(field, value);
    if (message === null) continue;
    problems.push({
      id: field.id,
      name: textProp(field, "id"),
      label: fieldLabel(field),
      message,
      secret: field.type === "Form.PasswordField",
    });
  }
  return problems;
}

const FIELD_TYPE = new Set([
  "Form.TextField", "Form.PasswordField", "Form.TextArea", "Form.Checkbox",
  "Form.Dropdown", "Form.TagPicker", "Form.DatePicker", "Form.FilePicker",
]);

//! The fields of a form, in document order.
export function formFields(root: RenderNode): RenderNode[] {
  return root.children.filter((field) => FIELD_TYPE.has(field.type) && textProp(field, "id") !== "");
}

//! The message of one field, or null when the value is acceptable.
export function fieldProblem(field: RenderNode, value: RenderValue): string | null {
  const required = field.props["required"] === true;
  const empty = isEmptyValue(field.type, value);
  // A checkbox says what it needs in its own words: "必填" reads as a text field.
  if (required && field.type === "Form.Checkbox" && value !== true) return t("plugin.form.checkRequired");
  if (required && empty) return t("plugin.form.required");
  if (empty) return null;

  if (TEXT_FIELD.has(field.type)) {
    const text = String(value);
    const min = numberProp(field, "minLength");
    const max = numberProp(field, "maxLength");
    if (min !== null && text.length < min) return t("plugin.form.minLength", { min });
    if (max !== null && text.length > max) return t("plugin.form.maxLength", { max });
  }

  const allowed = optionValues(field);
  if ((field.type === "Form.Dropdown" || field.type === "Form.TagPicker") && allowed.length > 0) {
    // A value the plugin never offered is not one the user could have picked.
    for (const entry of Array.isArray(value) ? value : [value]) {
      if (typeof entry !== "string" || !allowed.includes(entry)) return t("plugin.form.selectFromList");
    }
  }
  return null;
}

/**
 * Renders a text the plugin runtime wrote.
 *
 * The runtime names its own wording with stable keys so the panel can show
 * it in the language in effect. A plugin that writes a sentence of its own
 * is passed through unchanged, because a sentence is not a key.
 */
export function translatePluginText(text: string, field?: RenderNode): string {
  if (!text || !isMessageKey(text)) return text;
  const vars: MessageVars = {};
  if (field) {
    const min = numberProp(field, "minLength");
    if (min !== null) vars.min = min;
    const max = numberProp(field, "maxLength");
    if (max !== null) vars.max = max;
  }
  return t(text, vars);
}

function numberProp(field: RenderNode, prop: string): number | null {
  const value = field.props[prop];
  return typeof value === "number" && Number.isFinite(value) ? value : null;
}

function isEmptyValue(type: string, value: RenderValue): boolean {
  if (value === undefined || value === null) return true;
  if (typeof value === "string") return value.trim() === "";
  if (Array.isArray(value)) return value.length === 0;
  if (type === "Form.Checkbox") return value !== true;
  return false;
}

function optionValues(field: RenderNode): string[] {
  const values: string[] = [];
  const visit = (node: RenderNode): void => {
    if (node.type.endsWith(".Item") && typeof node.props["value"] === "string") {
      values.push(node.props["value"] as string);
      return;
    }
    for (const child of node.children) visit(child);
  };
  for (const child of field.children) visit(child);
  return values;
}

//! The key that scopes a form draft.
//!
//! The draft is component state, so it lives as long as the mount it belongs
//! to. Naming the session *and* the root node is what keeps two sessions of the
//! same plugin — or two screens of one session — from sharing what the user
//! typed: a new session mounts a new view, and a new draft starts empty.
export function formScope(sessionId: string | null, root: RenderNode | null): string {
  return `${sessionId ?? ""}:${root?.id ?? ""}`;
}

//! What one submit of a form does.
export interface SubmitPlan {
  /** The values to send, or null when nothing may be sent. */
  args: unknown[] | null;
  /** The rules the plugin declared that the values break, if any. */
  problems: FieldProblem[];
  /** Why nothing is sent. */
  refusal: "no-handler" | "in-flight" | "invalid" | null;
}

//! A key event of a form, in the shape the launcher already reads.
export interface PluginKeyEvent {
  key: string;
  keyCode: number;
  metaKey?: boolean;
  ctrlKey?: boolean;
  repeat?: boolean;
  nativeEvent: { isComposing?: boolean };
}

//! What one key press in a plugin form does.
export type FormKeyDecision = "submit" | "ignore" | "pass";

//! Decides whether a key submits the form.
//!
//! An IME that is composing owns Enter: it confirms the candidate, not the
//! form. `composing` is the state the view keeps from `compositionstart`, and
//! the key code 229 is what some IMEs send instead. A held Enter (`repeat`) and
//! a submission that is already on its way (`inFlight`) are ignored, so a
//! double press runs the plugin once. `pass` means the key belongs to the
//! launcher above the form, which decides about Escape and shortcuts.
export function formKeyDecision(
  event: PluginKeyEvent,
  composing: boolean,
  { inFlight = false }: { inFlight?: boolean } = {},
): FormKeyDecision {
  if (event.key !== "Enter") return "pass";
  if (composing || event.nativeEvent?.isComposing === true || event.keyCode === 229) {
    // The composition owns the key, and it must not reach the launcher either.
    return "ignore";
  }
  const modifier = event.metaKey === true || event.ctrlKey === true;
  if (!modifier && event.repeat === true) return "ignore";
  if (inFlight) return "ignore";
  return "submit";
}

//! Plans one submission.
//!
//! `inFlight` is the view's own flag: a doubled Enter or a held button must not
//! send the values twice, so the second call reports `in-flight` and the caller
//! sends nothing. Validation happens here rather than in the view, so the rule
//! the plugin declared is testable without a window — and the runtime checks it
//! again, which is what makes a launcher that skips the check unable to submit.
export function submitPlan(
  root: RenderNode | null,
  handler: string | null,
  draft: FormDraft,
  inFlight = false,
): SubmitPlan {
  if (!handler) return { args: null, problems: [], refusal: "no-handler" };
  if (inFlight) return { args: null, problems: [], refusal: "in-flight" };
  const problems = formProblems(root, draft);
  if (problems.length > 0) return { args: null, problems, refusal: "invalid" };
  return { args: formArguments(root, handler, draft), problems: [], refusal: null };
}

export function formArguments(root: RenderNode | null, handler: string, draft: FormDraft) {
  if (root?.type !== "Form") return [];
  const submit = actionsOf(root).some((action) =>
    action.props.submitForm === true && handlerOf(action, "onAction") === handler);
  if (!submit && handlerOf(root, "onSubmit") !== handler) return [];
  return [Object.fromEntries(formFields(root)
    .map((field) => [textProp(field, "id"), fieldValue(field, draft)]))];
}

export function screens(tree: RenderTree): RenderNode[] {
  return tree.children.filter((node) => node.type === "__screen");
}

export function activeScreen(tree: RenderTree): RenderNode | null {
  const all = screens(tree);
  if (all.length === 0) return tree.children[0] ?? null;
  return all.find((node) => node.props.active === true) ?? all[all.length - 1];
}

export function navigationDepth(tree: RenderTree): number {
  return Math.max(screens(tree).length, 1);
}

export function rootComponent(screen: RenderNode | null): RenderNode | null {
  if (!screen) return null;
  return screen.children[0] ?? null;
}

function walk(node: RenderNode, types: string[], output: RenderNode[]): void {
  if (types.includes(node.type)) {
    output.push(node);
    return;
  }
  for (const child of node.children) walk(child, types, output);
}

export function collectItems(root: RenderNode | null): RenderNode[] {
  if (!root) return [];
  const items: RenderNode[] = [];
  walk(root, ["List.Item", "Grid.Item"], items);
  return items;
}

export function itemTitle(item: RenderNode): string {
  return textProp(item, "title") || textProp(item, "value") || "Untitled";
}

export function itemSubtitle(item: RenderNode): string {
  return textProp(item, "subtitle");
}

export function actionsOf(node: RenderNode): RenderNode[] {
  const panel = nodeProp(node, "actions");
  if (!panel) return [];
  const actions: RenderNode[] = [];
  walk(panel, ["Action"], actions);
  return actions;
}

/**
//! The actions of a node as plain rows, ready for the action panel.
//!
//! `actionsOf` flattens the panel into nodes, which loses the heading a plugin
//! put above a group of actions. This walker keeps it, and reads the props the
//! panel shows so the model of the panel — see `pluginActions.ts` — never has
//! to touch a render node.
//!
//! Actions outside of any section get the `defaultGroup`. A section without a
//! title inherits the heading around it, so a submenu inside a section stays
//! in that section. The order is the order of the tree.
*/
export function actionSourcesOf(
  node: RenderNode | null,
  defaultGroup = "",
): PluginActionRow[] {
  if (!node) return [];
  const panel = nodeProp(node, "actions");
  if (!panel) return [];
  const rows: PluginActionRow[] = [];
  const visit = (current: RenderNode, group: string): void => {
    if (current.type === "Action") {
      rows.push({
        id: current.id,
        group,
        title: textProp(current, "title") || textProp(current, "value"),
        subtitle: textProp(current, "subtitle"),
        shortcut: current.props["shortcut"],
        handlerId: handlerOf(current, "onAction"),
        primary: current.props["autoFocus"] === true,
        // What the panel shows next to the row and whether it may run at all.
        disabled: current.props["disabled"] === true,
        destructive: textProp(current, "style") === "destructive",
      });
      return;
    }
    const nested =
      current.type === "ActionPanel.Section" || current.type === "ActionPanel.Submenu";
    const heading = nested ? textProp(current, "title") || group : group;
    for (const child of current.children) visit(child, heading);
  };
  visit(panel, defaultGroup);
  return rows;
}

export function primaryAction(node: RenderNode): RenderNode | null {
  const actions = actionsOf(node);
  const focused = actions.find((action) => action.props.autoFocus === true);
  return focused ?? actions[0] ?? null;
}

export function searchHandler(root: RenderNode | null): string | null {
  if (!root) return null;
  return handlerOf(root, "onSearchTextChange");
}

export function filtersLocally(root: RenderNode | null): boolean {
  if (!root) return false;
  return root.props.filtering === true && searchHandler(root) === null;
}

export function matchesFilter(item: RenderNode, query: string): boolean {
  if (query.trim() === "") return true;
  const needle = query.trim().toLowerCase();
  const haystack = `${itemTitle(item)} ${itemSubtitle(item)}`.toLowerCase();
  return haystack.includes(needle);
}
