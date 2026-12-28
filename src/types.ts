export type CommandKind = "app" | "plugin" | "builtin" | "link" | "calculator" | "snippet" | "file";

export interface SearchResult {
  id: string;
  kind: CommandKind;
  title: string;
  subtitle: string | null;
  positions: number[];
  favorite?: boolean;
  useCount?: number;
  suggested?: boolean;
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
  dataDir: string;
  pluginDir: string;
  runtimePath: string;
  runtimeExists: boolean;
  pluginRuntimeRunning: boolean;
  platform: string;
  /** The CPU architecture the app runs on, for example `aarch64`. */
  arch: string;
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

export interface ToolStatus {
  memory: boolean;
  simulatedClipboard?: boolean;
  files: number;
  indexedFiles?: number;
  authorizedRoots?: number;
  truncated?: boolean;
  indexing?: boolean;
  layouts: string[];
}
export interface LocalPlugin { id: string; version: string | null; enabled: boolean }

/** The kinds of field a manifest can declare. */
export type PluginPreferenceKind =
  | "textfield"
  | "password"
  | "checkbox"
  | "dropdown"
  | "file"
  | "directory"
  | "appPicker";

/** One option of a choice field. */
export interface PluginPreferenceOption {
  title?: string | null;
  value: string;
}

/**
 * One field exactly as the manifest declares it.
 *
 * Only the definition of a field travels; a value the user typed never
 * leaves the panel.
 */
export interface PluginPreferenceDefinition {
  name: string;
  /** The kind of the field. */
  type: PluginPreferenceKind | string;
  required?: boolean;
  default?: unknown;
  label?: string | null;
  title?: string | null;
  placeholder?: string | null;
  description?: string | null;
  data?: PluginPreferenceOption[] | null;
}

/** One command of a manifest, with the fields it declares. */
export interface PluginPreferenceCommandDefinition {
  name: string;
  title?: string | null;
  preferences?: PluginPreferenceDefinition[] | null;
}

/** The preference part of the manifest of one extension. */
export interface PluginPreferencesManifest {
  name: string;
  title?: string | null;
  sdk?: string | null;
  permissions?: string[] | null;
  network?: string[] | null;
  preferences?: PluginPreferenceDefinition[] | null;
  commands?: PluginPreferenceCommandDefinition[] | null;
}

export interface ExpandedSnippet { text: string; cursor: number | null }
export interface Layout { x: number; y: number; width: number; height: number }
export interface Snippet { id: string | null; name: string; keyword: string; body: string }
export interface ClipImageDimensions {
  width: number;
  height: number;
}

/** One entry as returned by the clipboard history command. */
export interface ClipRaw {
  id: string;
  kind: string;
  content_hash: string;
  text: string | null;
  byte_size: number;
  pinned: boolean;
  created_at: number;
  last_used: number;
  image_dimensions?: ClipImageDimensions;
  source?: ClipSource | null;
}
/** The application an entry was copied from, when the platform reported it. */
export interface ClipSource {
  process_name: string;
  bundle_id?: string | null;
}
/** One entry as the views use it, including image placeholders. */
export interface Clip {
  id: string;
  text: string;
  pinned: boolean;
  kind: string;
  byteSize: number;
  createdAt: number;
  lastUsed: number;
  imageDimensions?: ClipImageDimensions;
  previewDataUrl?: string;
  source?: ClipSource | null;
}
export type ClipAction = { op: "list" | "capture" | "clear" }
  | { op: "pin"; id: string; pinned: boolean }
  | { op: "remove" | "restore"; id: string };

/**
 * One file of the injected listing, as the panel draws it.
 *
 * The subtitle is shortened by the backend, so the view never has to walk a
 * path to tell two files with the same name apart.
 */
export interface FileRow {
  name: string;
  path: string;
  isDir: boolean;
  subtitle: string;
  size: number | null;
  modified: number | null;
  /** How deep below its root the entry sits. Absent in an older payload. */
  depth?: number;
}

/** The three categories a Raycast import offers in the first batch. */
export type ImportCategory = "snippets" | "quicklinks" | "aliases" | "favorites" | "hotkeys" | "clipboard" | "notes" | "layouts";

/** What to do with a record whose key is already taken. */
export type ConflictPolicy = "skip" | "rename" | "overwrite";

/** The status core gave one record of an export. */
export type ImportItemStatus =
  | "new"
  | "duplicate"
  | "conflict"
  | "partial"
  | "unsupported"
  | "pending";

/** What happened to one record during the write. */
export type ReportOutcome = "created" | "updated" | "skipped" | "failed";

/** One row of a preview. An identifier and a reason, never what the user wrote. */
export interface ImportPreviewItem {
  category: ImportCategory;
  key: string;
  status: ImportItemStatus;
  reason: string | null;
  notes: string[];
}

/** The counts of one category. Complete even when `items` was cut. */
export interface ImportCategorySummary {
  category: ImportCategory;
  total: number;
  importable: number;
  duplicates: number;
  conflicts: number;
  partial: number;
  unsupported: number;
  pending: number;
}

/** An alias that did not match exactly one command. */
export interface PendingAlias {
  alias: string;
  command: string;
  reason: string;
  candidates: { id: string; title: string }[];
}

/** What `raycast_import_preview` returns. */
export interface ImportPreview {
  extensions: string[];
  extensionCount: number;
  id: string;
  /** The file name only: a full path is user data and is never reported. */
  sourceFile: string;
  format: string;
  /** True when the source still requires unlocking. */
  encrypted: boolean;
  categories: ImportCategorySummary[];
  items: ImportPreviewItem[];
  truncated: boolean;
  pendingAliases: PendingAlias[];
  parsedAt: number;
}

/** One line of an import report. */
export interface ReportEntry {
  category: ImportCategory;
  key: string;
  outcome: ReportOutcome;
  reason: string | null;
}

/** What `raycast_import_commit` returns. */
export interface ImportReport {
  id: string;
  previewId: string;
  sourceFile: string;
  policy: ConflictPolicy;
  selectedCategories: ImportCategory[];
  created: number;
  updated: number;
  skipped: number;
  failed: number;
  committed: boolean;
  rolledBack: boolean;
  /** Set when a rollback could not be completed. */
  rollbackError: string | null;
  entries: ReportEntry[];
  finishedAt: number;
}

export interface ConfirmRequest {
  sessionId: string;
  callId: number;
  title: string;
  message: string;
  primaryTitle: string;
  primaryStyle: string;
  dismissTitle: string;
}

/** One rule that keeps the contents of an application out of the history. */
export interface SensitiveAppRule {
  id: string;
  action: "exclude" | "allow_only";
  priority: number;
  patterns: ({ Exact: string } | { Contains: string } | { Glob: string })[];
}

/** How long and how much the clipboard history keeps. */
export interface RetentionPolicy {
  max_items: number;
  max_age_seconds: number;
}

/** The whole clipboard privacy configuration. */
export interface ClipboardPolicy {
  enabled: boolean;
  rules: SensitiveAppRule[];
  retention: RetentionPolicy;
}

/** The state of the privacy engine, as the settings page sees it. */
export interface ClipboardPrivacySnapshot {
  policy: ClipboardPolicy;
  paused: boolean;
}

/** A floating note stored in SQLite. */
export interface Note {
  id: string;
  title: string;
  content: string;
  dailyDate: string | null;
  pinned: boolean;
  createdAt: number;
  updatedAt: number;
}
