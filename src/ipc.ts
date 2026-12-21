import { invoke } from "@tauri-apps/api/core";
import type { ToolStatus, ClipAction, Clip, Snippet, Layout, LocalPlugin, ExpandedSnippet } from "./types";

export const listPlugins = () => invoke<LocalPlugin[]>("list_plugins");
export const installPlugin = (source: string) => invoke<LocalPlugin>("install_plugin", { source });
export const setPluginEnabled = (id: string, enabled: boolean) =>
  invoke<void>("set_plugin_enabled", { id, enabled });
export const uninstallPlugin = (id: string) => invoke<void>("uninstall_plugin", { id });
export const pluginPreferences = (id: string, values: Record<string, unknown> | null = null) =>
  invoke<Record<string, unknown>>("plugin_preferences", { id, values });

export const toolsStatus = () => invoke<ToolStatus>("tools_status");
export const clipHistory = (action: ClipAction) => invoke<Clip[]>("clip_history", { action });
export const snippetList = () => invoke<Snippet[]>("snippet_list");
export const snippetSave = (draft: Snippet) => invoke<void>("snippet_save", { ...draft });
export const snippetRemove = (id: string) => invoke<boolean>("snippet_remove", { id });
export const snippetExpand = (keyword: string, copy: boolean, now = new Date()) =>
  invoke<ExpandedSnippet>("snippet_expand", {
    keyword, copy, date: now.toLocaleDateString(), time: now.toLocaleTimeString(),
  });
export const fileSearch = (query: string) => invoke<{path: string}[]>("file_search", { query });
export const layoutPreview = (command: string) => invoke<Layout>("layout_preview", { command });
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

import type {
  Activation,
  AliasView,
  Diagnostics,
  HistoryView,
  HotkeyStatus,
  LinkView,
  Material,
  MaterialStatus,
  SearchResult,
  TargetView,
} from "./types";

export const search = (query: string): Promise<SearchResult[]> =>
  invoke<SearchResult[]>("search", { query });

/**
 * Runs a command. The query that produced the result travels with it, so
 * the backend decides whether the search belongs in the history.
 */
export const activate = (commandId: string, query?: string): Promise<Activation> =>
  invoke<Activation>("activate", { commandId, query: query ?? null });

export const hideWindow = (): Promise<void> => invoke<void>("hide");

export const rescan = (): Promise<number> => invoke<number>("rescan");

export const diagnostics = (): Promise<Diagnostics> => invoke<Diagnostics>("diagnostics");

export const commandIcon = (id: string): Promise<string | null> =>
  invoke<string | null>("command_icon", { id });

export const reportReady = (generation: number, ready = true): Promise<number | null> =>
  invoke<number | null>("report_ready", { generation, ready });

/**
 * The show number while the panel is visible, or null when it is hidden.
 * A show that happens before the event listeners are installed is recovered
 * with this query.
 */
export const shownGeneration = (): Promise<number | null> =>
  invoke<number | null>("shown_generation");

export const aliasList = (): Promise<AliasView[]> => invoke<AliasView[]>("alias_list");

export const aliasResolve = (target: string): Promise<TargetView | null> =>
  invoke<TargetView | null>("alias_resolve", { target });

/**
 * Applies an alias edit. The command id was confirmed in the interface
 * before, so the alias is never attached to a command that only looked
 * similar. The write happens in one transaction.
 */
export const aliasApply = (
  alias: string,
  commandId: string,
  previousCommandId?: string,
  previousAlias?: string,
): Promise<AliasView> =>
  invoke<AliasView>("alias_apply", {
    alias,
    commandId,
    previousCommandId: previousCommandId ?? null,
    previousAlias: previousAlias ?? null,
  });

export const aliasRemove = (commandId: string, alias: string): Promise<boolean> =>
  invoke<boolean>("alias_remove", { commandId, alias });

export const linkList = (): Promise<LinkView[]> => invoke<LinkView[]>("link_list");

export const linkAdd = (title: string, target: string): Promise<LinkView> =>
  invoke<LinkView>("link_add", { title, target });

export const linkUpdate = (id: string, title: string, target: string): Promise<LinkView> =>
  invoke<LinkView>("link_update", { id, title, target });

export const linkRemove = (id: string): Promise<boolean> => invoke<boolean>("link_remove", { id });

export const historyList = (limit?: number): Promise<HistoryView[]> =>
  invoke<HistoryView[]>("history_list", { limit: limit ?? null });

export const historyClear = (): Promise<void> => invoke<void>("history_clear");

export const historyRemove = (query: string): Promise<boolean> =>
  invoke<boolean>("history_remove", { query });

export const settingsGet = (key: string): Promise<string | null> =>
  invoke<string | null>("settings_get", { key });

export const settingsSet = (key: string, value: string): Promise<void> =>
  invoke<void>("settings_set", { key, value });

export const hotkeySet = (spec: string): Promise<string> => invoke<string>("hotkey_set", { spec });

export const hotkeyGet = (): Promise<string> => invoke<string>("hotkey_get");

export const hotkeyStatus = (): Promise<HotkeyStatus> =>
  invoke<HotkeyStatus>("hotkey_status");

export const panelMaterial = (): Promise<MaterialStatus> =>
  invoke<MaterialStatus>("panel_material");

export const panelMaterialSet = (
  material: Material,
  solidColor?: string,
): Promise<MaterialStatus> =>
  invoke<MaterialStatus>("panel_material_set", {
    material,
    solidColor: solidColor ?? null,
  });

/**
 * Applies a material without storing it. The stored choice of the user is
 * not touched.
 */
export const panelMaterialApply = (
  material: Material,
  solidColor?: string,
): Promise<MaterialStatus> =>
  invoke<MaterialStatus>("panel_material_apply", {
    material,
    solidColor: solidColor ?? null,
  });

export const pluginDispatch = (
  sessionId: string,
  handlerId: string,
  args: unknown[],
): Promise<void> => invoke<void>("plugin_dispatch", { sessionId, handlerId, args });

export const pluginPop = (sessionId: string): Promise<void> =>
  invoke<void>("plugin_pop", { sessionId });

export const pluginStop = (sessionId: string): Promise<void> =>
  invoke<void>("plugin_stop", { sessionId });

export const onEvent = <T>(
  name: string,
  handler: (payload: T) => void,
): Promise<UnlistenFn> =>
  listen<T>(name, (event) => handler(event.payload));
