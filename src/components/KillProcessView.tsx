import { Activity } from "lucide-react";
import type { ProcessRow, SystemMetrics } from "../ipc";
import { useI18n } from "../i18n/i18n";
import { EmptyState } from "./ui/EmptyState";
import { LoadingState } from "./ui/LoadingState";

interface KillProcessViewProps {
  entries: ProcessRow[];
  /** The machine right now, so the page shows what it costs. */
  metrics: SystemMetrics | null;
  selectedIndex: number;
  loading: boolean;
  error: string | null;
  onSelect: (index: number) => void;
  onKill: (entry: ProcessRow, force: boolean) => void;
}

export function KillProcessView({
  entries,
  metrics,
  selectedIndex,
  loading,
  error,
  onSelect,
  onKill,
}: KillProcessViewProps) {
  const { t } = useI18n();

  if (error) {
    return (
      <div className="flex flex-1 flex-col items-center justify-center px-6 text-center">
        <div className="text-[13px] font-medium text-destructive">{error}</div>
      </div>
    );
  }

  if (loading && entries.length === 0) {
    return <LoadingState label={t("process.loading")} />;
  }

  if (entries.length === 0) {
    return (
      <EmptyState artwork="processes" title={t("process.empty")} />
    );
  }

  return (
    <div className="min-h-0 flex-1 overflow-y-auto py-2">
      {metrics ? (
        <div className="mb-1.5 flex items-center gap-3 px-0.5 text-[11.5px] text-muted-foreground">
          <span className="tabular-nums">
            {t("monitor.cpu")} {metrics.cpuPercent.toFixed(0)}%
          </span>
          <span className="tabular-nums">
            {t("monitor.memory")} {metrics.memoryUsed} / {metrics.memoryTotal}
          </span>
          <span className="tabular-nums">
            {t("monitor.disk")} {metrics.diskUsed} / {metrics.diskTotal}
          </span>
        </div>
      ) : null}
      <ul className="results" role="listbox" aria-label={t("builtin.kill-process.title")}>
        {entries.map((entry, index) => {
          const isSelected = index === selectedIndex;
          return (
            <li
              key={entry.pid}
              role="option"
              aria-selected={isSelected}
              data-index={index}
              onMouseEnter={() => onSelect(index)}
              onClick={() => onKill(entry, false)}
              className={isSelected ? "row selected" : "row"}
            >
              <span className="row-icon text-muted-foreground" aria-hidden="true">
                <Activity size={13} strokeWidth={1.9} />
              </span>
              <span className="row-main">
                <span className="row-title">{entry.name}</span>
                <span className="row-sub">
                  PID {entry.pid}
                  {entry.cpuPercent ? ` · CPU ${entry.cpuPercent}` : ""}
                </span>
              </span>
              <span className="row-kind tabular-nums">{entry.memory}</span>
            </li>
          );
        })}
      </ul>
    </div>
  );
}
