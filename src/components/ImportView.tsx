import { t } from "../i18n/i18n";
import { Button } from "./ui/button";
import { Input } from "./ui/input";
import { Switch } from "./ui/switch";
import { EmptyState } from "./ui/EmptyState";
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
  { id: "snippets", label: t("import.cat.snippets.label"), hint: t("import.cat.snippets.hint") },
  { id: "quicklinks", label: t("import.cat.quicklinks.label"), hint: t("import.cat.quicklinks.hint") },
  { id: "aliases", label: t("import.cat.aliases.label"), hint: t("import.cat.aliases.hint") },
];

/** The conflict policies in the order they are offered. */
export const POLICIES: { id: ConflictPolicy; label: string; hint: string }[] = [
  { id: "skip", label: t("import.policy.skip.label"), hint: t("import.policy.skip.hint") },
  { id: "rename", label: t("import.policy.rename.label"), hint: t("import.policy.rename.hint") },
  { id: "overwrite", label: t("import.policy.overwrite.label"), hint: t("import.policy.overwrite.hint") },
];

/** The privacy notice above the confirm button. */
export const PRIVACY_NOTE =
  t("import.privacyNote");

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
  new: t("import.status.new"),
  duplicate: t("import.status.duplicate"),
  conflict: t("import.status.conflict"),
  partial: t("import.status.partial"),
  unsupported: t("import.status.unsupported"),
  pending: t("import.status.pending"),
};

const OUTCOME_LABELS: Record<ReportOutcome, string> = {
  created: t("import.outcome.created"),
  updated: t("import.outcome.updated"),
  skipped: t("import.outcome.skipped"),
  failed: t("import.outcome.failed"),
};

/** The format name the view shows. */
const FORMAT_LABELS: Record<string, string> = {
  raycastSnippets: t("import.format.raycastSnippets"),
  raycastQuicklinks: t("import.format.raycastQuicklinks"),
  raycastAliases: t("import.format.raycastAliases"),
  combined: t("import.format.combined"),
  encryptedArchive: t("import.format.encryptedArchive"),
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
  return name.trim() || t("import.noFile");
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
  const keyedRows = (() => {
    const counts = new Map<string, number>();
    return rows.map((row) => {
      const base = `${row.category}:${row.key}`;
      const seen = counts.get(base) ?? 0;
      counts.set(base, seen + 1);
      return { row, reactKey: `${base}:${seen}` };
    });
  })();
  const keyedReportRows = (() => {
    const counts = new Map<string, number>();
    return reportList.map((row) => {
      const base = `${row.outcome}:${row.key}`;
      const seen = counts.get(base) ?? 0;
      counts.set(base, seen + 1);
      return { row, reactKey: `${base}:${seen}` };
    });
  })();
  const hasSource = sourceLabel(sourceName) !== t("import.noFile");
  const activeStep = report ? 3 : preview ? 2 : 1;
  const steps = [
    { id: 1, label: t("import.step.select") },
    { id: 2, label: t("import.step.preview") },
    { id: 3, label: t("import.step.result") },
  ];

  return (
    <section className="space-y-3 rounded-panel border border-border bg-elevated/60 p-3.5 shadow-sm">
      <h2 className="text-[15px] font-semibold tracking-tight text-foreground">{t("import.heading")}</h2>

      <ol className="flex items-center gap-2 text-[11px]" aria-label={t("import.stepsAria")}>
        {steps.map((step) => {
          const current = step.id === activeStep;
          const done = step.id < activeStep;
          return (
            <li
              key={step.id}
              aria-current={current ? "step" : undefined}
              className={
                current
                  ? "rounded-control border border-primary/40 bg-primary/10 px-2 py-0.5 font-medium text-primary"
                  : done
                    ? "rounded-control border border-border bg-sunken px-2 py-0.5 text-foreground"
                    : "rounded-control border border-transparent px-2 py-0.5 text-faint-foreground"
              }
            >
              {step.label}
            </li>
          );
        })}
      </ol>

      <div className="flex items-center gap-2">
        <span className="shrink-0 text-[13px] font-medium text-foreground">{t("import.exportFile")}</span>
        <span className="min-w-0 flex-1 truncate text-[13px] font-medium text-foreground">{sourceLabel(sourceName)}</span>
        <Button type="button" variant="secondary" size="sm" onClick={() => onPickFile()} disabled={busy}>
          {t("import.pickFile")}
        </Button>
        <Button
          type="button"
          variant="secondary"
          size="sm"
          onClick={() => onPreview()}
          disabled={busy || !hasSource}
        >
          {busy ? t("import.parsing") : t("import.parsePreview")}
        </Button>
      </div>

      <p className="text-[12px] text-muted-foreground">
        {t("import.guideHint")}
      </p>

      {busy ? (
        <div
          className="rounded-control border border-primary/30 bg-primary/10 px-3 py-2 text-[12px] text-primary"
          role="status"
          aria-live="polite"
        >
          {preview ? t("import.progress.committing") : t("import.progress.parsing")}
        </div>
      ) : null}

      {error ? (
        <div className="space-y-1.5 rounded-control border border-destructive/30 bg-destructive/10 px-3 py-2 text-[12px] text-destructive" role="alert">
          <div className="font-medium">{t("import.errorHeading")}</div>
          <div>{error}</div>
          {!busy && hasSource ? (
            <div className="flex items-center gap-2 pt-0.5">
              <span className="text-[11px] opacity-90">{t("import.errorRetryHint")}</span>
              <Button type="button" variant="secondary" size="xs" onClick={() => onPreview()}>
                {t("import.retryPreview")}
              </Button>
            </div>
          ) : null}
        </div>
      ) : null}

      {/* The password field is uncontrolled on purpose: the value is never a
          prop, never rendered back, and never logged. */}
      {encrypted || passphraseState === "refused" ? (
        <div className="flex items-center gap-2">
          <span className="shrink-0 text-[13px] font-medium text-foreground">{t("import.passphraseLabel")}</span>
          <Input
            type="password"
            name="raycast-import-passphrase"
            autoComplete="off"
            aria-label={t("import.passphraseAria")}
            placeholder={t("import.passphrasePlaceholder")}
            onChange={(event) => onPassphraseChange(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === "Enter" && !busy && hasSource) {
                event.preventDefault();
                onPreview();
              }
            }}
          />
          <span className="shrink-0 text-[12px] text-muted-foreground">
            {passphraseState === "entered"
              ? t("import.passphraseEntered")
              : passphraseState === "refused"
                ? t("import.passphraseRefused")
                : t("import.passphraseHint")}
          </span>
        </div>
      ) : null}

      {preview ? (
        <>
          <div className="flex items-center gap-2">
            <span className="shrink-0 text-[13px] font-medium text-foreground">{t("import.formatLabel")}</span>
            <span className="text-[11px] text-faint-foreground">{FORMAT_LABELS[preview.format] ?? preview.format}</span>
            <span className="text-[11px] text-faint-foreground">
              {t("import.summaryStats", { total: summary.total, importable: summary.importable, duplicates: summary.duplicates, conflicts: summary.conflicts, unsupported: summary.unsupported })}
              {summary.pending > 0 ? t("import.summaryPending", { count: summary.pending }) : ""}
            </span>
          </div>

          <h2 className="text-[14px] font-semibold text-foreground">{t("import.categoriesHeading")}</h2>
          {CATEGORIES.map((category) => {
            const counts = summary.categories.find((row) => row.category === category.id);
            const ticked = activeCategories.includes(category.id);
            return (
              <div className="flex items-center gap-2" key={category.id}>
                <Switch
                  checked={ticked}
                  aria-label={t("import.categoryToggleAria", { label: category.label })}
                  onCheckedChange={() => onToggleCategory(category.id)}
                  disabled={busy}
                />
                <span className="flex min-w-0 flex-1 flex-col">
                  <span className="text-[13px] text-foreground">{category.label}</span>
                  <span className="truncate text-[11px] text-faint-foreground">{category.hint}</span>
                </span>
                <span className="text-[11px] text-faint-foreground">
                  {counts
                    ? t("import.categoryStats", { total: counts.total, importable: counts.importable, conflicts: counts.conflicts })
                    : t("import.categoryEmpty")}
                </span>
              </div>
            );
          })}

          <h2 className="text-[14px] font-semibold text-foreground">{t("import.policyHeading")}</h2>
          <div className="flex flex-wrap items-center gap-2">
            <div className="inline-flex items-center gap-0.5 rounded-control border border-border bg-sunken p-0.5">
              {POLICIES.map((entry) => (
                <Button
                  key={entry.id}
                  type="button"
                  size="xs"
                  variant={activePolicy === entry.id ? "default" : "ghost"}
                  title={entry.hint}
                  onClick={() => onPolicyChange(entry.id)}
                  disabled={busy}
                >
                  {entry.label}
                </Button>
              ))}
            </div>
            <span className="text-[12px] text-muted-foreground">
              {POLICIES.find((entry) => entry.id === activePolicy)?.hint}
            </span>
          </div>

          {summary.pending > 0 ? (
            <>
              <h2 className="text-[14px] font-semibold text-foreground">{t("import.pendingAliasesHeading")}</h2>
              <ul className="divide-y divide-border overflow-hidden rounded-control border border-border">
                {(preview.pendingAliases ?? []).map((entry) => (
                  <li className="flex items-center justify-between gap-2 px-3 py-1.5" key={entry.alias}>
                    <span className="flex min-w-0 flex-col">
                      <span className="text-[13px] text-foreground">{entry.alias}</span>
                      <span className="truncate text-[11px] text-destructive">{entry.reason}</span>
                    </span>
                    <span className="truncate text-[11px] text-faint-foreground">
                      {(entry.candidates ?? [])
                        .map((candidate) => candidate.title)
                        .slice(0, 3)
                        .join(" / ") || t("import.noCandidates")}
                    </span>
                  </li>
                ))}
              </ul>
              <p className="text-[12px] text-muted-foreground">
                {t("import.pendingAliasesNote")}
              </p>
            </>
          ) : null}

          <h2 className="text-[14px] font-semibold text-foreground">{t("import.previewHeading")}</h2>
          {/* The list reuses `.results` and `.row`, so a keyboard selection is
              highlighted exactly like the root list and no new style is needed. */}
          {rows.length === 0 ? (
            <div className="rounded-control border border-dashed border-border py-6 text-center text-[12px] text-muted-foreground">
              {t("import.previewEmpty")}{summary.total > 0 ? t("import.previewEmptyOther") : ""}
            </div>
          ) : (
            <ul className="results" aria-label={t("import.previewAria")}>
              {keyedRows.map(({ row, reactKey }, index) => (
                <li
                  key={reactKey}
                  className={index === activeRow ? "row selected" : "row"}
                  data-index={index}
                  aria-current={index === activeRow ? "true" : undefined}
                  onMouseEnter={() => onSelectRow(index)}
                >
                  <span className="flex min-w-0 flex-1 flex-col">
                    <span className="text-[13px] text-foreground">{row.key}</span>
                    <span
                      className={
                        row.status === "unsupported" || row.status === "pending"
                          ? "truncate text-[11px] text-destructive"
                          : "truncate text-[11px] text-faint-foreground"
                      }
                    >
                      {[row.reason, ...row.notes].filter(Boolean).join("；") || t("import.canImport")}
                    </span>
                  </span>
                  <span className="text-[11px] text-faint-foreground">{STATUS_LABELS[row.status] ?? row.status}</span>
                </li>
              ))}
            </ul>
          )}
          {preview.truncated ? (
            <p className="text-[12px] text-muted-foreground">
              {t("import.truncatedNote", { count: rows.length })}
            </p>
          ) : null}

          <p className="text-[12px] text-muted-foreground">{PRIVACY_NOTE}</p>

          {/* An encrypted archive is recognized and refused, so there is no
              commit step to offer — only the way out. */}
          {encrypted || preview.encrypted ? (
            <>
              {/* The archive is refused, so the user is told why: a refusal
                  without a reason looks like a broken page. */}
              <div
                className="space-y-1 rounded-control border border-destructive/30 bg-destructive/10 px-3 py-2 text-[12px] text-destructive"
                role="alert"
              >
                <div className="font-medium">{t("import.encryptedTitle")}</div>
                <p>{t("import.encryptedNotice")}</p>
              </div>
              <div className="flex items-center gap-2">
                <Button type="button" variant="ghost" size="sm" onClick={() => onCancel()} disabled={busy}>
                  {t("common.cancel")}
                </Button>
              </div>
            </>
          ) : (
            <div className="flex items-center gap-2">
              <Button
                type="button"
                variant="default"
                size="sm"
                onClick={() => onCommit()}
                disabled={!commitEnabled}
                aria-busy={busy}
              >
                {busy
                  ? t("import.committing")
                  : t("import.commitCount", { count: selectedCount(summary, activeCategories) })}
              </Button>
              <Button type="button" variant="ghost" size="sm" onClick={() => onCancel()} disabled={busy}>
                {t("common.cancel")}
              </Button>
            </div>
          )}
        </>
      ) : (
        <EmptyState
          artwork="import"
          title={t("import.emptyTitle")}
          hint={t("import.emptyHint")}
        />
      )}

      {report ? (
        <>
          <h2 className="text-[14px] font-semibold text-foreground">{t("import.reportHeading")}</h2>
          <div className="flex items-center gap-2">
            <span className="shrink-0 text-[13px] font-medium text-foreground">{t("import.reportResultLabel")}</span>
            <span className="text-[11px] text-faint-foreground">
              {t("import.reportStats", { created: totals.created, updated: totals.updated, skipped: totals.skipped })}
              {" · "}
              {t("import.reportFailed", { count: totals.failed })}
            </span>
          </div>
          {!report.committed ? (
            <div className="rounded-control border border-destructive/30 bg-destructive/10 px-3 py-2 text-[12px] text-destructive" role="alert">
              {report.rolledBack
                ? t("import.reportRolledBack")
                : t("import.reportRollbackIncomplete", { error: report.rollbackError ?? t("import.reportCheckDb") })}
            </div>
          ) : null}
          {reportList.length === 0 ? (
            <div className="rounded-control border border-dashed border-border py-6 text-center text-[12px] text-muted-foreground">{t("import.reportEmpty")}</div>
          ) : (
            <ul className="divide-y divide-border overflow-hidden rounded-control border border-border" aria-label={t("import.reportAria")}>
              {keyedReportRows.map(({ row, reactKey }) => (
                <li className="flex items-center justify-between gap-2 px-3 py-1.5" key={reactKey}>
                  <span className="flex min-w-0 flex-col">
                    <span className="text-[13px] text-foreground">{row.key || t("import.reportNoKey")}</span>
                    <span className={row.failed ? "truncate text-[11px] text-destructive" : "truncate text-[11px] text-faint-foreground"}>
                      {[row.outcomeLabel, row.categoryLabel, row.reason]
                        .filter(Boolean)
                        .join(" · ")}
                    </span>
                  </span>
                </li>
              ))}
            </ul>
          )}
          <div className="flex items-center gap-2">
            <Button type="button" variant="secondary" size="sm" onClick={() => onBack()}>
              {t("common.back")}
            </Button>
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
