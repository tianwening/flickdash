import { Cpu } from "lucide-react";
import type { ProcessRow, SystemMetrics } from "../ipc";
import { useI18n } from "../i18n/i18n";
import { ProcessIcon } from "./ProcessIcon";
import { LoadingState } from "./ui/LoadingState";

interface SystemMonitorViewProps {
  metrics: SystemMetrics | null;
  entries: ProcessRow[];
  selectedIndex: number;
  loading: boolean;
  error: string | null;
  onSelect: (index: number) => void;
  /** Enter or a click on a row: looks at the process, never ends it. */
  onActivate: (entry: ProcessRow) => void;
}

function Gauge({
  label,
  percent,
  value,
  detail,
}: {
  label: string;
  percent: number;
  value: string;
  detail: string;
}) {
  const clamped = Math.max(0, Math.min(100, percent));
  return (
    <div className="flex flex-col gap-1.5 rounded-xl bg-elevated/70 px-3 py-2.5">
      <div className="flex items-baseline justify-between gap-2">
        <span className="text-[11.5px] font-medium uppercase tracking-wide text-muted-foreground">
          {label}
        </span>
        <span className="text-[15px] font-semibold tabular-nums text-foreground">
          {value}
        </span>
      </div>
      <div
        className="h-1.5 w-full overflow-hidden rounded-full bg-border-strong/50"
        role="progressbar"
        aria-label={label}
        aria-valuenow={Math.round(clamped)}
        aria-valuemin={0}
        aria-valuemax={100}
      >
        <div
          className="h-full rounded-full bg-accent"
          style={{ width: `${clamped}%` }}
        />
      </div>
      <span className="text-[11px] text-faint-foreground">{detail}</span>
    </div>
  );
}

/** The system monitor: the CPU, the memory and the disk of the machine. */
export function SystemMonitorView({
  metrics,
  entries,
  selectedIndex,
  loading,
  error,
  onSelect,
  onActivate,
}: SystemMonitorViewProps) {
  const { t } = useI18n();

  if (error && !metrics) {
    return (
      <div className="flex flex-1 flex-col items-center justify-center px-6 text-center">
        <div className="text-[13px] font-medium text-destructive">{error}</div>
      </div>
    );
  }

  return (
    <div className="py-2.5">
      {metrics ? (
        <div className="grid grid-cols-3 gap-2 px-0.5">
          <Gauge
            label={t("monitor.cpu")}
            percent={metrics.cpuPercent}
            value={`${metrics.cpuPercent.toFixed(0)}%`}
            detail={t("monitor.cpuDetail", {
              cores: metrics.cpuCores,
              user: metrics.cpuUserPercent.toFixed(0),
              system: metrics.cpuSystemPercent.toFixed(0),
            })}
          />
          <Gauge
            label={t("monitor.memory")}
            percent={metrics.memoryPercent}
            value={metrics.memoryUsed}
            detail={t("monitor.memoryDetail", { total: metrics.memoryTotal })}
          />
          <Gauge
            label={t("monitor.disk")}
            percent={metrics.diskPercent}
            value={metrics.diskUsed}
            detail={t("monitor.diskDetail", { total: metrics.diskTotal })}
          />
        </div>
      ) : (
        <LoadingState
          variant="inline"
          label={t("monitor.loading")}
          className="w-full justify-center py-6"
        />
      )}

      <div className="mt-3 px-0.5 text-[11.5px] font-medium uppercase tracking-wide text-muted-foreground">
        {t("monitor.topProcesses")}
      </div>

      {loading && entries.length === 0 ? (
        <LoadingState
          variant="inline"
          label={t("process.loading")}
          className="w-full justify-center py-6"
        />
      ) : null}

      {entries.length === 0 && !loading ? (
        <div className="flex items-center justify-center py-6 text-[13px] text-faint-foreground">
          {t("process.empty")}
        </div>
      ) : null}

      <ul
        className="results mt-1"
        role="listbox"
        aria-label={t("monitor.topProcesses")}
      >
        {entries.map((entry, index) => {
          const isSelected = index === selectedIndex;
          return (
            <li
              key={entry.pid}
              role="option"
              aria-selected={isSelected}
              data-index={index}
              onMouseEnter={() => onSelect(index)}
              onClick={() => onActivate(entry)}
              className={isSelected ? "row selected" : "row"}
            >
              <span className="row-icon text-muted-foreground" aria-hidden="true">
                <ProcessIcon
                  path={entry.iconPath}
                  fallback={<Cpu size={13} strokeWidth={1.9} />}
                />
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
