export type CommandKind = "app" | "plugin" | "builtin" | "link" | "calculator";

export interface SearchResult {
  id: string;
  kind: CommandKind;
  title: string;
  subtitle: string | null;
  positions: number[];
}

export interface Activation {
  kind: string;
  sessionId: string | null;
  mode: string | null;
  hidden: boolean;
}

export type RenderValue =
  | string
  | number
  | boolean
  | null
  | RenderValue[]
  | { [key: string]: RenderValue };

export interface RenderNode {
  id: number;
  type: string;
  props: Record<string, RenderValue>;
  children: RenderNode[];
}

export interface RenderTree {
  children: RenderNode[];
}

export interface RenderPayload {
  sessionId: string;
  tree: RenderTree;
}

export interface SessionPayload {
  sessionId: string;
  message?: string;
}

export interface ToastPayload {
  style: string;
  title: string;
  message: string;
}

export interface Diagnostics {
  indexSize: number;
  pluginDir: string;
  runtimePath: string;
  runtimeExists: boolean;
  pluginRuntimeRunning: boolean;
  platform: string;
  version: string;
  hotkeyError: string | null;
  /** The shortcut that is registered with the system. */
  hotkeyRegistered: string | null;
  /** The number of icons kept in memory. */
  iconCacheSize: number;
  lastReadyMs: number | null;
  readyFailures: number;
}

/** The material of the panel. */
export type Material = "glass" | "solid";

export interface MaterialStatus {
  /** The material that was asked for. */
  requested: Material;
  /** The material that is really in effect. */
  effective: Material;
  /** Whether the platform can show a system material. */
  supported: boolean;
  /** Why the fallback is used. */
  reason: string | null;
}

export interface HotkeyStatus {
  /** The shortcut that is stored in the preferences. */
  persisted: string;
  /** The shortcut that is registered with the system. */
  registered: string | null;
  /** Why no shortcut could be registered. */
  error: string | null;
}

export interface AliasView {
  commandId: string;
  alias: string;
  title: string;
  missing: boolean;
}

export interface TargetView {
  commandId: string;
  title: string;
}

export interface LinkView {
  id: string;
  title: string;
  target: string;
  /** False when the stored target does not pass the link rules. */
  valid: boolean;
  /** Why the target was refused. */
  error: string | null;
}

export interface HistoryView {
  query: string;
  useCount: number;
  lastUsed: number;
}

export type Sensitivity = "low" | "medium" | "high";

export interface ToolStatus { memory: boolean; files: number; layouts: [string, string][] }
export interface LocalPlugin { id: string; version: string | null; enabled: boolean }
export interface ExpandedSnippet { text: string; cursor: number | null }
export interface Layout { x: number; y: number; width: number; height: number }
export interface Snippet { id: string | null; name: string; keyword: string; body: string }
export interface Clip { id: string; text: string; pinned: boolean }
export type ClipAction = { op: "list" | "capture" | "clear" }
  | { op: "pin"; id: string; pinned: boolean }
  | { op: "remove" | "restore"; id: string };
