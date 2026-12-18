import type { RenderNode, RenderTree, RenderValue } from "./types";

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
    if (typeof candidate.type === "string" && Array.isArray(candidate.children)) {
      return candidate;
    }
  }
  return null;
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
