//! The Raycast import view: preview, confirm, report.
//!
//! The component is a pure function of its props. It never calls `invoke`, it
//! never touches the filesystem and it never formats a passphrase: the launcher
//! owns the IPC (`raycast_import_preview`, `raycast_import_commit`,
//! `raycast_import_report`) and hands the answers in.
//!
//! Two rules shape what is rendered here:
//!
//! 1. **A password is never a value in the DOM.** The field is uncontrolled —
//!    no `value`, no `defaultValue`, no `readOnly` mirror — so the characters
//!    live only in the input the user is typing into and in the launcher's
//!    memory. Nothing is logged, and nothing is echoed into a preview, a report
//!    or an error string.
//! 2. **Nothing the user wrote is shown.** Rows carry identifiers (a snippet
//!    trigger, a link title, an alias) and reasons. Bodies and targets stay in
//!    core.

/** The three categories of the first import batch. */
export type ImportCategory = "snippets" | "quicklinks" | "aliases";

/** What to do with a record whose key is already taken. */
export type ConflictPolicy = "skip" | "rename" | "overwrite";

/** The status core gave one record of the export. */
export type ImportItemStatus =
  | "new"
  | "duplicate"
  | "conflict"
  | "partial"
  | "unsupported"
  | "pending";

/** What happened to one record during the write. */
export type ReportOutcome = "created" | "updated" | "skipped" | "failed";

/** One row of the preview list, as core serializes it. */
export interface ImportPreviewItem {
  category: ImportCategory;
  key: string;
  status: ImportItemStatus;
  reason: string | null;
  notes: string[];
}

/** The counts of one category. */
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

/** What core returns for `raycast_import_preview`. */
export interface ImportPreview {
  id: string;
  /** The file name only; core never reports a full path. */
  sourceFile: string;
  format: string;
  /** True for a `.rayconfig` archive, which is recognized and refused. */
  encrypted: boolean;
  categories: ImportCategorySummary[];
  items: ImportPreviewItem[];
  /** True when `items` was cut; the counts stay complete. */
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

/** What core returns for `raycast_import_commit`. */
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

/** The categories in the order they are offered. */
export const CATEGORIES: { id: ImportCategory; label: string; hint: string }[] = [
  { id: "snippets", label: "文本片段", hint: "名称、触发词、正文与占位符" },
  { id: "quicklinks", label: "快捷链接", hint: "只接受 http / https 地址" },
  { id: "aliases", label: "应用别名", hint: "只有唯一匹配的命令会自动导入" },
];

/** The conflict policies in the order they are offered. */
export const POLICIES: { id: ConflictPolicy; label: string; hint: string }[] = [
  { id: "skip", label: "跳过", hint: "保留本机已有的记录" },
  { id: "rename", label: "重命名", hint: "用一个未占用的名称导入" },
  { id: "overwrite", label: "覆盖", hint: "替换本机已有的记录，可回滚" },
];

/** The privacy notice above the confirm button. */
export const PRIVACY_NOTE =
  "导入只读写本机 SQLite：文件内容、密码和剪贴板都不会上传，也不会写入日志或搜索历史。报告只记录触发词、标题和别名，不记录正文与地址。";

/** The status of the password field. The value itself is never a prop. */
export type PassphraseState = "empty" | "entered" | "refused";

export interface ImportViewProps {
  /** The file the user picked. Only its name is rendered. */
  sourceName: string;
  /** The answer of `raycast_import_preview`, or null before it lands. */
  preview: ImportPreview | null;
  /** The answer of `raycast_import_commit`, or null before it lands. */
  report: ImportReport | null;
  /** A parse or write failure, in words the user can act on. */
  error: string | null;
  busy: boolean;
  /** True when the chosen file is a `.rayconfig` archive. */
  encrypted: boolean;
  /** The categories the user ticked. */
  selected: ImportCategory[];
  policy: ConflictPolicy;
  /** Whether a passphrase has been typed. Never the passphrase. */
  passphraseState: PassphraseState;
  /** Keyboard selection over the visible rows. */
  selectedRow: number;
  onPickFile: () => void;
  onPreview: () => void;
  onPassphraseChange: (value: string) => void;
  onToggleCategory: (category: ImportCategory) => void;
  onPolicyChange: (policy: ConflictPolicy) => void;
  onCommit: () => void;
  /** Cancels the import: the plan is dropped and nothing is written. */
  onCancel: () => void;
  onSelectRow: (index: number) => void;
  onBack: () => void;
}

/** The label of a status. */
const STATUS_LABELS: Record<ImportItemStatus, string> = {
  new: "新增",
  duplicate: "已存在",
  conflict: "冲突",
  partial: "部分支持",
  unsupported: "不支持",
  pending: "待确认",
};

const OUTCOME_LABELS: Record<ReportOutcome, string> = {
  created: "已新增",
  updated: "已覆盖",
  skipped: "已跳过",
  failed: "失败",
};

/** The format name the view shows. */
const FORMAT_LABELS: Record<string, string> = {
  raycastSnippets: "Raycast Snippets（公开 JSON）",
  raycastQuicklinks: "Raycast Quicklinks（公开 JSON）",
  raycastAliases: "别名列表",
  combined: "混合导出",
  encryptedArchive: "加密 .rayconfig 归档",
};

function isCategory(value: unknown): value is ImportCategory {
  return value === "snippets" || value === "quicklinks" || value === "aliases";
}

function isStatus(value: unknown): value is ImportItemStatus {
  return (
    value === "new" ||
    value === "duplicate" ||
    value === "conflict" ||
    value === "partial" ||
    value === "unsupported" ||
    value === "pending"
  );
}

function isOutcome(value: unknown): value is ReportOutcome {
  return (
    value === "created" ||
    value === "updated" ||
    value === "skipped" ||
    value === "failed"
  );
}

/** The number of a summary field, or zero when it is missing or unusable. */
function countOf(value: unknown): number {
  const parsed = Number(value);
  return Number.isFinite(parsed) && parsed >= 0 ? Math.trunc(parsed) : 0;
}

/** Clamps a row index onto the list that is on screen. */
export function clampSelection(index: number, count: number): number {
  const total = Number.isFinite(count) ? Math.trunc(count) : 0;
  if (total <= 0) return 0;
  const raw = Number(index);
  if (Number.isNaN(raw) || raw <= 0) return 0;
  // Covers Infinity as well as any index past the end of the list.
  if (raw >= total) return total - 1;
  return Math.trunc(raw);
}

/**
 * Normalizes a conflict policy.
 *
 * Anything unknown — a value from an older payload, a typo in a stored setting
/// — becomes `"skip"`, because an import must never replace what the user has
/// without them asking for it.
 */
export function conflictPolicyOf(value: unknown): ConflictPolicy {
  return value === "rename" || value === "overwrite" ? value : "skip";
}

/** The categories a payload asks for, in the fixed order, without duplicates. */
export function categoriesOf(values: unknown): ImportCategory[] {
  const list = Array.isArray(values) ? values : [];
  const found: ImportCategory[] = [];
  for (const entry of list) {
    if (isCategory(entry) && !found.includes(entry)) found.push(entry);
  }
  return found;
}

/**
 * The totals the header shows.
 *
 * `categories` is the list of per-category counts, so a controller can render
 * one line per category without walking `items`. `conflicts` and `unsupported`
 * are the two numbers that decide whether a warning has to be shown; `pending`
 * counts the aliases that need a decision.
 */
export function summarizePreview(preview: ImportPreview | null): {
  total: number;
  conflicts: number;
  unsupported: number;
  pending: number;
  duplicates: number;
  importable: number;
  categories: ImportCategorySummary[];
} {
  const empty = {
    total: 0,
    conflicts: 0,
    unsupported: 0,
    pending: 0,
    duplicates: 0,
    importable: 0,
    categories: [] as ImportCategorySummary[],
  };
  if (!preview || typeof preview !== "object") return empty;
  const rows = Array.isArray(preview.categories) ? preview.categories : [];
  const categories: ImportCategorySummary[] = [];
  for (const row of rows) {
    if (!row || typeof row !== "object" || !isCategory(row.category)) continue;
    const total = countOf(row.total);
    const duplicates = countOf(row.duplicates);
    const conflicts = countOf(row.conflicts);
    const partial = countOf(row.partial);
    const unsupported = countOf(row.unsupported);
    const pending = countOf(row.pending);
    // `importable` comes from core; a payload without it is recomputed from the
    // statuses so the count and the list can never disagree.
    const importable =
      row.importable === undefined
        ? Math.max(0, total - duplicates - unsupported - pending)
        : countOf(row.importable);
    categories.push({
      category: row.category,
      total,
      importable,
      duplicates,
      conflicts,
      partial,
      unsupported,
      pending,
    });
  }
  const sum = (pick: (row: ImportCategorySummary) => number) =>
    categories.reduce((total, row) => total + pick(row), 0);
  return {
    total: sum((row) => row.total),
    conflicts: sum((row) => row.conflicts),
    unsupported: sum((row) => row.unsupported),
    pending: sum((row) => row.pending),
    duplicates: sum((row) => row.duplicates),
    importable: sum((row) => row.importable),
    categories,
  };
}

/** The preview rows the list draws, filtered to the ticked categories. */
export function visibleItems(
  preview: ImportPreview | null,
  selected: ImportCategory[],
): ImportPreviewItem[] {
  const rows = Array.isArray(preview?.items) ? preview?.items ?? [] : [];
  return rows
    .filter(
      (row): row is ImportPreviewItem =>
        !!row && typeof row === "object" && isCategory(row.category) && isStatus(row.status),
    )
    .filter((row) => selected.includes(row.category));
}

/**
 * Whether the confirm button may be pressed.
 *
 * A preview has to have landed, at least one category has to be ticked, and
 * that selection has to contain something writable. An encrypted archive can
 * never be committed: the container format is not verified, so the view only
 * explains what to export instead.
 */
export function canCommit(state: {
  preview?: ImportPreview | null;
  selected?: unknown;
  policy?: unknown;
  encrypted?: boolean;
  busy?: boolean;
}): boolean {
  if (state.encrypted) return false;
  if (state.busy) return false;
  const preview = state.preview;
  if (!preview || typeof preview !== "object") return false;
  if (preview.encrypted) return false;
  const selected = categoriesOf(state.selected);
  if (selected.length === 0) return false;
  const summary = summarizePreview(preview);
  const writable = summary.categories
    .filter((row) => selected.includes(row.category))
    .reduce((total, row) => total + row.importable, 0);
  return writable > 0;
}

/** One row of the report list. */
export interface ReportRow {
  category: ImportCategory;
  categoryLabel: string;
  key: string;
  outcome: ReportOutcome;
  outcomeLabel: string;
  reason: string | null;
  /** True when the row needs the danger colour. */
  failed: boolean;
}

/**
 * The report as a list of rows.
 *
 * Failures come first: a report that says "everything went fine" while one row
 * failed is worse than no report at all.
 */
export function reportRows(report: ImportReport | null): ReportRow[] {
  const entries = Array.isArray(report?.entries) ? report?.entries ?? [] : [];
  const rows: ReportRow[] = [];
  for (const entry of entries) {
    if (!entry || typeof entry !== "object") continue;
    if (!isCategory(entry.category) || !isOutcome(entry.outcome)) continue;
    const categoryLabel =
      CATEGORIES.find((category) => category.id === entry.category)?.label ?? entry.category;
    rows.push({
      category: entry.category,
      categoryLabel,
      key: typeof entry.key === "string" ? entry.key : "",
      outcome: entry.outcome,
      outcomeLabel: OUTCOME_LABELS[entry.outcome],
      reason: typeof entry.reason === "string" && entry.reason.trim() ? entry.reason : null,
      failed: entry.outcome === "failed",
    });
  }
  return rows.sort((left, right) => Number(right.failed) - Number(left.failed));
}

/** The counts of a report, safe against a partial payload. */
export function reportTotals(report: ImportReport | null): {
  created: number;
  updated: number;
  skipped: number;
  failed: number;
} {
  if (!report || typeof report !== "object") {
    return { created: 0, updated: 0, skipped: 0, failed: 0 };
  }
  return {
    created: countOf(report.created),
    updated: countOf(report.updated),
    skipped: countOf(report.skipped),
    failed: countOf(report.failed),
  };
}

/** The file name of a path, so no directory of the user is rendered. */
export function sourceLabel(sourceName: unknown): string {
  const value = typeof sourceName === "string" ? sourceName : "";
  const parts = value.split(/[\\/]/);
  const name = parts[parts.length - 1] ?? "";
  return name.trim() || "（未选择文件）";
}

export function ImportView(props: ImportViewProps) {
  const {
    sourceName,
    preview,
    report,
    error,
    busy,
    encrypted,
    selected,
    policy,
    passphraseState,
    selectedRow,
    onPickFile,
    onPreview,
    onPassphraseChange,
    onToggleCategory,
    onPolicyChange,
    onCommit,
    onCancel,
    onSelectRow,
    onBack,
  } = props;

  const activePolicy = conflictPolicyOf(policy);
  const activeCategories = categoriesOf(selected);
  const summary = summarizePreview(preview);
  const rows = visibleItems(preview, activeCategories);
  const activeRow = clampSelection(selectedRow, rows.length);
  const commitEnabled = canCommit({
    preview,
    selected: activeCategories,
    policy: activePolicy,
    encrypted,
    busy,
  });
  const totals = reportTotals(report);
  const reportList = reportRows(report);

  return (
    <section className="settings-section local-tools">
      <h2>Raycast 数据导入</h2>

      <div className="settings-row">
        <span className="settings-label">导出文件</span>
        <span className="list-title">{sourceLabel(sourceName)}</span>
        <button type="button" className="button" onClick={() => onPickFile()} disabled={busy}>
          选择文件
        </button>
        <button
          type="button"
          className="button"
          onClick={() => onPreview()}
          disabled={busy || sourceLabel(sourceName) === "（未选择文件）"}
        >
          {busy ? "解析中…" : "解析预览"}
        </button>
      </div>

      <p className="settings-note">
        请先在 Raycast 中单独导出 Snippets 或 Quicklinks（公开 JSON，不需要密码）。预览不会写入数据库，确认后才导入。
      </p>

      {encrypted ? (
        <div className="settings-error" role="alert">
          这是加密的 .rayconfig 归档。解密结构尚未验证，本次不支持导入，原文件未被改动。请改用单独导出的 JSON 文件。
        </div>
      ) : null}

      {error ? (
        <div className="settings-error" role="alert">
          {error}
        </div>
      ) : null}

      {/* The password field is uncontrolled on purpose: the value is never a
          prop, never rendered back, and never logged. */}
      <div className="settings-row">
        <span className="settings-label">归档密码</span>
        <input
          type="password"
          name="raycast-import-passphrase"
          autoComplete="off"
          aria-label="归档密码"
          placeholder="可选，仅用于加密归档"
          onChange={(event) => onPassphraseChange(event.target.value)}
        />
        <span className="settings-note">
          {passphraseState === "entered"
            ? "已输入，仅在本次导入的内存中传递"
            : passphraseState === "refused"
              ? "密码错误或已失效，请重新输入"
              : "不会写入日志、数据库或返回值"}
        </span>
      </div>

      {preview ? (
        <>
          <div className="settings-row">
            <span className="settings-label">格式</span>
            <span className="list-sub">{FORMAT_LABELS[preview.format] ?? preview.format}</span>
            <span className="list-sub">
              共 {summary.total} 条 · 可导入 {summary.importable} · 已存在 {summary.duplicates} · 冲突{" "}
              {summary.conflicts} · 不支持 {summary.unsupported}
              {summary.pending > 0 ? ` · 待确认 ${summary.pending}` : ""}
            </span>
          </div>

          <h2>类别</h2>
          {CATEGORIES.map((category) => {
            const counts = summary.categories.find((row) => row.category === category.id);
            const ticked = activeCategories.includes(category.id);
            return (
              <div className="settings-row" key={category.id}>
                <button
                  type="button"
                  className={ticked ? "switch on" : "switch"}
                  role="switch"
                  aria-checked={ticked}
                  aria-label={`${category.label}导入开关`}
                  onClick={() => onToggleCategory(category.id)}
                  disabled={busy}
                >
                  <span className="switch-knob" />
                </button>
                <span className="list-main">
                  <span className="list-title">{category.label}</span>
                  <span className="list-sub">{category.hint}</span>
                </span>
                <span className="list-sub">
                  {counts
                    ? `${counts.total} 条 · 可导入 ${counts.importable} · 冲突 ${counts.conflicts}`
                    : "本次没有该类别"}
                </span>
              </div>
            );
          })}

          <h2>冲突处理</h2>
          <div className="settings-row">
            <div className="segmented">
              {POLICIES.map((entry) => (
                <button
                  key={entry.id}
                  type="button"
                  className={activePolicy === entry.id ? "segment active" : "segment"}
                  title={entry.hint}
                  onClick={() => onPolicyChange(entry.id)}
                  disabled={busy}
                >
                  {entry.label}
                </button>
              ))}
            </div>
            <span className="settings-note">
              {POLICIES.find((entry) => entry.id === activePolicy)?.hint}
            </span>
          </div>

          {summary.pending > 0 ? (
            <>
              <h2>待确认别名</h2>
              <ul className="settings-list">
                {(preview.pendingAliases ?? []).map((entry) => (
                  <li key={entry.alias}>
                    <span className="list-main">
                      <span className="list-title">{entry.alias}</span>
                      <span className="list-sub missing">{entry.reason}</span>
                    </span>
                    <span className="list-sub">
                      {(entry.candidates ?? [])
                        .map((candidate) => candidate.title)
                        .slice(0, 3)
                        .join(" / ") || "无候选"}
                    </span>
                  </li>
                ))}
              </ul>
              <p className="settings-note">
                这些别名不会自动导入。请先在「设置 → 应用别名」里手动指定目标。
              </p>
            </>
          ) : null}

          <h2>预览</h2>
          {/* The list reuses `.results` and `.row`, so a keyboard selection is
              highlighted exactly like the root list and no new style is needed. */}
          {rows.length === 0 ? (
            <div className="settings-empty">
              勾选的类别里没有可显示的条目{summary.total > 0 ? "（其它类别有内容）" : ""}
            </div>
          ) : (
            <ul className="results" aria-label="导入预览">
              {rows.map((row, index) => (
                <li
                  key={`${row.category}:${row.key}:${index}`}
                  className={index === activeRow ? "row selected" : "row"}
                  data-index={index}
                  aria-current={index === activeRow ? "true" : undefined}
                  onMouseEnter={() => onSelectRow(index)}
                >
                  <span className="list-main">
                    <span className="list-title">{row.key}</span>
                    <span
                      className={
                        row.status === "unsupported" || row.status === "pending"
                          ? "list-sub missing"
                          : "list-sub"
                      }
                    >
                      {[row.reason, ...row.notes].filter(Boolean).join("；") || "可以导入"}
                    </span>
                  </span>
                  <span className="list-sub">{STATUS_LABELS[row.status] ?? row.status}</span>
                </li>
              ))}
            </ul>
          )}
          {preview.truncated ? (
            <p className="settings-note">
              列表只显示前 {rows.length} 条，计数为完整结果。
            </p>
          ) : null}

          <p className="settings-note">{PRIVACY_NOTE}</p>

          {/* An encrypted archive is recognized and refused, so there is no
              commit step to offer — only the way out. */}
          {encrypted || preview.encrypted ? (
            <div className="settings-row">
              <button type="button" className="button ghost" onClick={() => onCancel()} disabled={busy}>
                取消
              </button>
            </div>
          ) : (
            <div className="settings-row">
              <button
                type="button"
                className="button primary"
                onClick={() => onCommit()}
                disabled={!commitEnabled}
              >
                导入 {selectedCount(summary, activeCategories)} 条
              </button>
              <button type="button" className="button ghost" onClick={() => onCancel()} disabled={busy}>
                取消
              </button>
            </div>
          )}
        </>
      ) : (
        <div className="empty">
          <div className="empty-title">还没有解析结果</div>
          <div className="empty-hint">选择 Raycast 导出的 JSON 文件，再点「解析预览」。</div>
        </div>
      )}

      {report ? (
        <>
          <h2>导入报告</h2>
          <div className="settings-row">
            <span className="settings-label">结果</span>
            <span className="list-sub">
              新增 {totals.created} · 覆盖 {totals.updated} · 跳过 {totals.skipped} · 失败{" "}
              {totals.failed}
            </span>
          </div>
          {!report.committed ? (
            <div className="settings-error" role="alert">
              {report.rolledBack
                ? "导入失败，已回滚：本机数据与导入前一致。"
                : `导入失败且回滚未完成：${report.rollbackError ?? "请检查数据库状态"}`}
            </div>
          ) : null}
          {reportList.length === 0 ? (
            <div className="settings-empty">没有逐条结果</div>
          ) : (
            <ul className="settings-list" aria-label="导入报告">
              {reportList.map((row, index) => (
                <li key={`${row.outcome}:${row.key}:${index}`}>
                  <span className="list-main">
                    <span className="list-title">{row.key || "（无标识）"}</span>
                    <span className={row.failed ? "list-sub missing" : "list-sub"}>
                      {[row.outcomeLabel, row.categoryLabel, row.reason]
                        .filter(Boolean)
                        .join(" · ")}
                    </span>
                  </span>
                </li>
              ))}
            </ul>
          )}
          <div className="settings-row">
            <button type="button" className="button" onClick={() => onBack()}>
              返回
            </button>
          </div>
        </>
      ) : null}
    </section>
  );
}

/** How many rows the selected categories will write, for the button label. */
function selectedCount(
  summary: ReturnType<typeof summarizePreview>,
  selected: ImportCategory[],
): number {
  return summary.categories
    .filter((row) => selected.includes(row.category))
    .reduce((total, row) => total + row.importable, 0);
}
