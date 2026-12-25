import {
  AlertCircle,
  AlertTriangle,
  AppWindow,
  ArrowUpCircle,
  Box,
  CheckCircle2,
  Loader2,
  Package,
  RefreshCw,
  Terminal,
  Trash2,
  X,
} from "lucide-react";
import type { PackageProvider, PackageRow, PackageTask } from "../ipc";
import { errorMessage, t, useI18n } from "../i18n/i18n";
import type { MessageKey } from "../locales/index.ts";
import { LoadingState } from "./ui/LoadingState";

/** The name of every package manager, in the dictionary. */
const PROVIDER_LABEL: Record<string, MessageKey> = {
  brew: "packages.provider.brew",
  winget: "packages.provider.winget",
  scoop: "packages.provider.scoop",
  choco: "packages.provider.choco",
};

/** The kind of a package, in the dictionary. */
const KIND_LABEL: Record<string, MessageKey> = {
  formula: "packages.kind.formula",
  cask: "packages.kind.cask",
  program: "packages.kind.program",
};

/** The name of a package manager, or the id when it has no name yet. */
export function providerLabel(provider: string): string {
  const key = PROVIDER_LABEL[provider];
  return key ? t(key) : provider;
}

/** The kind of a package, or the id when it has no name yet. */
export function kindLabel(kind: string): string {
  const key = KIND_LABEL[kind];
  return key ? t(key) : kind;
}

/** A size in bytes, the way a person reads it. */
export function formatBytes(bytes: number): string {
  if (bytes <= 0) return "0 MB";
  if (bytes >= 1024 * 1024 * 1024) {
    return `${(bytes / (1024 * 1024 * 1024)).toFixed(1)} GB`;
  }
  return `${Math.max(1, Math.round(bytes / (1024 * 1024)))} MB`;
}

interface PackagesViewProps {
  rows: PackageRow[];
  providers: PackageProvider[];
  cleanupBytes: number;
  tasks: PackageTask[];
  selectedIndex: number;
  loading: boolean;
  error: string | null;
  onSelect: (index: number) => void;
  onUpgrade: (row: PackageRow) => void;
  onUpgradeInTerminal: (row: PackageRow) => void;
  onCancelTask: (taskId: number) => void;
  onDismissTask: (taskId: number) => void;
  onRefresh: () => void;
}

function PackageRowIcon({ row }: { row: PackageRow }) {
  if (row.state === "broken") {
    return (
      <span className="inline-grid size-7 shrink-0 place-items-center rounded-lg bg-amber-500/15 text-amber-600 dark:text-amber-400">
        <AlertTriangle size={14} aria-hidden="true" />
      </span>
    );
  }
  if (row.kind === "cask") {
    return (
      <span className="inline-grid size-7 shrink-0 place-items-center rounded-lg bg-blue-500/15 text-blue-600 dark:text-blue-400">
        <AppWindow size={14} aria-hidden="true" />
      </span>
    );
  }
  if (row.kind === "program") {
    return (
      <span className="inline-grid size-7 shrink-0 place-items-center rounded-lg bg-indigo-500/15 text-indigo-600 dark:text-indigo-400">
        <Box size={14} aria-hidden="true" />
      </span>
    );
  }
  return (
    <span className="inline-grid size-7 shrink-0 place-items-center rounded-lg bg-emerald-500/15 text-emerald-600 dark:text-emerald-400">
      <Terminal size={14} aria-hidden="true" />
    </span>
  );
}

function LoadingSkeleton() {
  const { t } = useI18n();
  return (
    <div className="min-h-0 flex-1 overflow-y-auto py-2.5">
      <div className="grid grid-cols-3 gap-2">
        {[0, 1, 2].map((card) => (
          <div
            key={card}
            className="flex animate-pulse flex-col gap-2 rounded-xl border border-border/60 bg-elevated/70 px-3 py-2.5"
          >
            <div className="flex items-center justify-between">
              <div className="h-3 w-14 rounded bg-border-strong/50" />
              <div className="size-4 rounded-full bg-border-strong/40" />
            </div>
            <div className="h-5 w-12 rounded bg-border-strong/60" />
            <div className="h-2.5 w-20 rounded bg-border-strong/35" />
          </div>
        ))}
      </div>

      <LoadingState
        variant="inline"
        label={t("packages.loading")}
        hint={t("packages.loadingHint")}
        delayMs={0}
        className="mt-3 px-0.5"
      />

      <div className="mt-2 flex flex-col gap-1.5" aria-hidden="true">
        {[0, 1, 2, 3, 4].map((idx) => (
          <div
            key={idx}
            className="flex animate-pulse items-center gap-3 rounded-lg bg-elevated/45 px-2.5 py-2"
          >
            <div className="size-7 shrink-0 rounded-lg bg-border-strong/45" />
            <div className="flex min-w-0 flex-1 flex-col gap-1.5">
              <div
                className="h-3.5 rounded bg-border-strong/55"
                style={{ width: `${46 + (idx % 3) * 14}%` }}
              />
              <div
                className="h-2.5 rounded bg-border-strong/35"
                style={{ width: `${28 + ((idx + 1) % 3) * 10}%` }}
              />
            </div>
            <div className="h-5 w-20 rounded-full bg-border-strong/35" />
          </div>
        ))}
      </div>
    </div>
  );
}

function SummaryCard({
  label,
  value,
  detail,
  icon,
  accentClass,
}: {
  label: string;
  value: string;
  detail: string;
  icon: React.ReactNode;
  accentClass: string;
}) {
  return (
    <div className="flex flex-col gap-1 rounded-xl border border-border/60 bg-elevated/70 px-3 py-2.5">
      <div className="flex items-center justify-between gap-2">
        <span className="text-[11px] font-medium uppercase tracking-wide text-muted-foreground">
          {label}
        </span>
        <span className={accentClass}>{icon}</span>
      </div>
      <span className="text-[18px] font-semibold leading-tight tabular-nums text-foreground">
        {value}
      </span>
      <span className="truncate text-[11px] text-faint-foreground">{detail}</span>
    </div>
  );
}

export function PackagesView({
  rows,
  providers,
  cleanupBytes,
  tasks,
  selectedIndex,
  loading,
  error,
  onSelect,
  onUpgrade,
  onUpgradeInTerminal,
  onCancelTask,
  onDismissTask,
  onRefresh,
}: PackagesViewProps) {
  const { t } = useI18n();
  const visibleTasks = tasks.filter(
    (task) => task.status === "queued" || task.status === "running" || task.status === "failed",
  );
  const taskForRow = (row: PackageRow) =>
    visibleTasks.find((task) => task.provider === row.provider && task.id === row.id);
  const installed = providers.filter((provider) => provider.installed);
  const broken = providers.filter((provider) => provider.error);
  const totalUpgradable = installed.reduce((sum, p) => sum + p.upgradable, 0);
  const totalBroken = installed.reduce((sum, p) => sum + p.broken, 0);
  const providerSummary = installed
    .map((p) => `${providerLabel(p.id)}${p.version ? ` ${p.version}` : ""}`)
    .join(" · ");

  if (error && providers.length === 0) {
    return (
      <div className="flex flex-1 flex-col items-center justify-center px-6 text-center">
        <span className="mb-3 inline-grid size-10 place-items-center rounded-xl bg-destructive/12 text-destructive">
          <AlertCircle size={20} aria-hidden="true" />
        </span>
        <div className="text-[13px] font-medium text-destructive">{error}</div>
        <button
          type="button"
          className="mt-3 inline-flex items-center gap-1.5 rounded-chip border border-border bg-elevated/80 px-3 py-1.5 text-[12px] text-foreground transition-colors hover:border-border-strong"
          onClick={onRefresh}
        >
          <RefreshCw size={12} aria-hidden="true" />
          {t("packages.refresh")}
        </button>
      </div>
    );
  }

  if (loading && providers.length === 0) {
    return <LoadingSkeleton />;
  }

  if (installed.length === 0) {
    return (
      <div className="flex flex-1 flex-col items-center justify-center px-6 text-center">
        <span className="mb-3 inline-grid size-10 place-items-center rounded-xl bg-elevated text-muted-foreground">
          <Package size={20} aria-hidden="true" />
        </span>
        <div className="text-[13px] font-medium text-foreground">{t("packages.noManager")}</div>
        <div className="mt-1 text-[12px] text-muted-foreground">{t("packages.noManagerHint")}</div>
        <button
          type="button"
          className="mt-3 inline-flex items-center gap-1.5 rounded-chip border border-border bg-elevated/80 px-3 py-1.5 text-[12px] text-muted-foreground transition-colors hover:border-border-strong hover:text-foreground"
          onClick={onRefresh}
        >
          <RefreshCw size={12} aria-hidden="true" />
          {t("packages.refresh")}
        </button>
      </div>
    );
  }

  return (
    <div className="min-h-0 flex-1 overflow-y-auto py-2.5">
      <div className="grid grid-cols-3 gap-2">
        <SummaryCard
          label={t("packages.summary.upgradable")}
          value={String(totalUpgradable)}
          detail={providerSummary}
          icon={<ArrowUpCircle size={14} aria-hidden="true" />}
          accentClass={totalUpgradable > 0 ? "text-emerald-600 dark:text-emerald-400" : "text-faint-foreground"}
        />
        <SummaryCard
          label={t("packages.summary.broken")}
          value={String(totalBroken)}
          detail={totalBroken > 0 ? t("packages.broken") : t("packages.summary.healthy")}
          icon={<AlertTriangle size={14} aria-hidden="true" />}
          accentClass={totalBroken > 0 ? "text-amber-600 dark:text-amber-400" : "text-faint-foreground"}
        />
        <SummaryCard
          label={t("packages.summary.cleanup")}
          value={cleanupBytes > 0 ? formatBytes(cleanupBytes) : "0 MB"}
          detail={t("packages.summary.cleanupHint")}
          icon={<Trash2 size={14} aria-hidden="true" />}
          accentClass="text-muted-foreground"
        />
      </div>

      {broken.length > 0 ? (
        <div className="mt-2 flex flex-col gap-1 rounded-lg border border-destructive/25 bg-destructive/10 px-2.5 py-1.5 text-[11.5px] text-destructive">
          {broken.map((provider) => (
            <div key={provider.id} className="flex items-center gap-1.5">
              <AlertCircle size={12} aria-hidden="true" />
              <span>
                {providerLabel(provider.id)}: {errorMessage(provider.error)}
              </span>
            </div>
          ))}
        </div>
      ) : null}

      {visibleTasks.length > 0 ? (
        <div className="mt-2 flex flex-col gap-1.5">
          {visibleTasks.map((task) => {
            const isFailed = task.status === "failed";
            const isRunning = task.status === "running";
            const retryRow = rows.find(
              (item) => item.provider === task.provider && item.id === task.id,
            ) ?? {
              provider: task.provider,
              kind: task.kind,
              id: task.id,
              name: task.name,
              installedVersion: "",
              availableVersion: "",
              state: task.packageState,
              duplicate: false,
            };
            return (
              <div
                key={task.taskId}
                className={
                  isFailed
                    ? "flex items-start justify-between gap-2 rounded-lg border border-destructive/25 bg-destructive/10 px-2.5 py-2 text-[11.5px]"
                    : "flex items-start justify-between gap-2 rounded-lg border border-border/70 bg-elevated/80 px-2.5 py-2 text-[11.5px]"
                }
              >
                <div className="flex min-w-0 flex-1 items-start gap-2">
                  {isFailed ? (
                    <AlertCircle size={13} className="mt-0.5 shrink-0 text-destructive" aria-hidden="true" />
                  ) : (
                    <Loader2
                      size={13}
                      className={
                        isRunning
                          ? "mt-0.5 shrink-0 animate-spin text-accent"
                          : "mt-0.5 shrink-0 text-muted-foreground"
                      }
                      aria-hidden="true"
                    />
                  )}
                  <div className="min-w-0 flex-1">
                    <div className="flex items-center gap-1.5">
                      <span className="truncate font-medium text-foreground">{task.name}</span>
                      <span className={isFailed ? "text-destructive" : "text-muted-foreground"}>
                        {isFailed
                          ? t("packages.task.failed")
                          : isRunning
                            ? t("packages.task.running")
                            : t("packages.task.queued")}
                      </span>
                    </div>
                    <div className="truncate text-[11px] text-faint-foreground">
                      {isFailed
                        ? errorMessage(task.error ?? "error.packages.upgrade_failed")
                        : task.lastLine || providerLabel(task.provider)}
                    </div>
                  </div>
                </div>
                <div className="flex shrink-0 items-center gap-1">
                  {isFailed ? (
                    <>
                      {task.action === "upgrade" ? (
                        <button
                          type="button"
                          onClick={() => onUpgradeInTerminal(retryRow)}
                          className="rounded px-1.5 py-0.5 text-[11px] font-medium text-destructive transition-colors hover:bg-destructive/15"
                        >
                          {t("packages.task.retryTerminal")}
                        </button>
                      ) : null}
                      <button
                        type="button"
                        aria-label={t("packages.task.dismiss")}
                        onClick={() => onDismissTask(task.taskId)}
                        className="rounded p-0.5 text-muted-foreground transition-colors hover:bg-elevated hover:text-foreground"
                      >
                        <X size={12} aria-hidden="true" />
                      </button>
                    </>
                  ) : (
                    <button
                      type="button"
                      onClick={() => onCancelTask(task.taskId)}
                      className="rounded px-1.5 py-0.5 text-[11px] text-muted-foreground transition-colors hover:bg-elevated hover:text-foreground"
                    >
                      {t("packages.task.cancel")}
                    </button>
                  )}
                </div>
              </div>
            );
          })}
        </div>
      ) : null}

      <div className="mt-3 flex items-center justify-between px-0.5 text-[11px] font-medium uppercase tracking-wide text-muted-foreground">
        <span>{t("packages.listHeading")}</span>
        <button
          type="button"
          onClick={onRefresh}
          disabled={loading}
          className="inline-flex items-center gap-1 rounded px-1.5 py-0.5 text-[11px] font-normal normal-case tracking-normal text-muted-foreground transition-colors hover:bg-accent/10 hover:text-foreground disabled:opacity-60"
        >
          <RefreshCw size={11} className={loading ? "animate-spin" : ""} aria-hidden="true" />
          <span>{loading ? t("packages.refreshing") : t("packages.refresh")}</span>
        </button>
      </div>

      {rows.length === 0 ? (
        <div className="flex flex-col items-center justify-center py-10 text-center">
          <span className="mb-2.5 inline-grid size-9 place-items-center rounded-xl bg-emerald-500/12 text-emerald-600 dark:text-emerald-400">
            <CheckCircle2 size={18} aria-hidden="true" />
          </span>
          <div className="text-[13px] font-medium text-foreground">{t("packages.empty")}</div>
          <div className="mt-0.5 text-[12px] text-faint-foreground">{t("packages.emptyHint")}</div>
        </div>
      ) : (
        <ul className="results mt-1" role="listbox" aria-label={t("builtin.packages.title")}>
          {rows.map((row, index) => {
            const isSelected = index === selectedIndex;
            const rowTask = taskForRow(row);
            return (
              <li
                key={`${row.provider}:${row.id}`}
                role="option"
                aria-selected={isSelected}
                data-index={index}
                onMouseEnter={() => onSelect(index)}
                onClick={() => {
                  if (rowTask?.status === "queued" || rowTask?.status === "running") return;
                  onUpgrade(row);
                }}
                className={isSelected ? "row selected" : "row"}
              >
                <PackageRowIcon row={row} />
                <span className="row-main">
                  <span className="row-title flex items-center gap-1.5">
                    <span className="truncate">{row.name}</span>
                    {row.duplicate ? (
                      <span className="shrink-0 rounded-full bg-amber-500/15 px-1.5 py-px text-[10px] font-medium text-amber-600 dark:text-amber-400">
                        {t("packages.duplicate")}
                      </span>
                    ) : null}
                  </span>
                  <span className="row-sub tabular-nums">
                    {row.state === "broken"
                      ? t("packages.broken")
                      : `${row.installedVersion || "?"} → ${row.availableVersion}`}
                  </span>
                </span>
                <span className="flex shrink-0 items-center gap-1">
                  {rowTask ? (
                    <span
                      className={
                        rowTask.status === "failed"
                          ? "rounded-chip bg-destructive/15 px-1.5 py-0.5 text-[10.5px] font-medium text-destructive"
                          : "inline-flex items-center gap-1 rounded-chip bg-accent/15 px-1.5 py-0.5 text-[10.5px] font-medium text-accent"
                      }
                    >
                      {rowTask.status === "running" ? (
                        <Loader2 size={10} className="animate-spin" aria-hidden="true" />
                      ) : null}
                      {rowTask.status === "failed"
                        ? t("packages.task.failed")
                        : rowTask.status === "running"
                          ? t("packages.task.running")
                          : t("packages.task.queued")}
                    </span>
                  ) : null}
                  <span className="rounded-chip border border-border/70 bg-elevated/80 px-1.5 py-0.5 text-[10.5px] text-muted-foreground">
                    {kindLabel(row.kind)}
                  </span>
                  <span className="row-kind">{providerLabel(row.provider)}</span>
                </span>
              </li>
            );
          })}
        </ul>
      )}
    </div>
  );
}
