import type { RenderNode, RenderTree, RenderValue } from "./types";
import type { ActionSource } from "./pluginActions";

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

export function formArguments(root: RenderNode | null, handler: string, draft: FormDraft) {
  if (root?.type !== "Form") return [];
  const submit = actionsOf(root).some((action) =>
    action.props.submitForm === true && handlerOf(action, "onAction") === handler);
  if (!submit && handlerOf(root, "onSubmit") !== handler) return [];
  return [Object.fromEntries(root.children
    .filter((field) => textProp(field, "id") &&
      /^Form\.(TextField|PasswordField|TextArea|Checkbox|Dropdown|TagPicker|DatePicker|FilePicker)$/.test(field.type))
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
): ActionSource[] {
  if (!node) return [];
  const panel = nodeProp(node, "actions");
  if (!panel) return [];
  const rows: ActionSource[] = [];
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
