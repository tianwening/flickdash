export type CommandKind = "app" | "plugin" | "builtin";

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
}
