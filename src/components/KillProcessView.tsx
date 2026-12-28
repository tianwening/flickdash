import type { ReactNode } from "react";
import { Activity } from "lucide-react";
import type { SystemMetrics } from "../ipc";
import type { ProcessGroup } from "../lib/processSort";
import { useI18n } from "../i18n/i18n";
import { ProcessIcon } from "./ProcessIcon";
import { CpuGlyph, DiskGlyph, MemoryGlyph } from "./icons/MetricGlyphs";
import { EmptyState } from "./ui/EmptyState";
import { LoadingState } from "./ui/LoadingState";

interface KillProcessViewProps {
  entries: ProcessGroup[];
  /** The machine right now, so the page shows what it costs. */
  metrics: SystemMetrics | null;
  selectedIndex: number;
  loading: boolean;
  error: string | null;
  onSelect: (index: number) => void;
  /** Enter or a click on a row: opens the confirmation, never kills at once. */
  onRequestKill: (entry: ProcessGroup, force: boolean) => void;
}

function StatChip({ icon, text }: { icon: ReactNode; text: string }) {
  return (
    <span className="inline-flex items-center gap-1.5 rounded-full bg-foreground/[0.055] py-[5px] pr-2.5 pl-2 text-[11.5px] leading-none text-muted-foreground dark:bg-white/[0.08]">
      <span className="shrink-0 opacity-75">{icon}</span>
      <span className="whitespace-nowrap font-medium tabular-nums">{text}</span>
    </span>
  );
}

export function KillProcessView({
  entries,
  metrics,
  selectedIndex,
  loading,
  error,
  onSelect,
  onRequestKill,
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
      <EmptyState artwork="kill-process" title={t("process.empty")} />
    );
  }

  return (
    <div className="py-2">
      {metrics ? (
        <div className="mb-2 flex flex-wrap items-center gap-1.5 px-0.5">
          <StatChip
            icon={<CpuGlyph size={13} />}
            text={`${t("monitor.cpu")} ${metrics.cpuPercent.toFixed(0)}%`}
          />
          <StatChip
            icon={<MemoryGlyph size={13} />}
            text={`${t("monitor.memory")} ${metrics.memoryUsed} / ${metrics.memoryTotal}`}
          />
          <StatChip
            icon={<DiskGlyph size={13} />}
            text={`${t("monitor.disk")} ${metrics.diskUsed} / ${metrics.diskTotal}`}
          />
        </div>
      ) : null}
      <ul className="results" role="listbox" aria-label={t("builtin.kill-process.title")}>
        {entries.map((entry, index) => {
          const isSelected = index === selectedIndex;
          return (
            <li
              key={entry.id}
              role="option"
              aria-selected={isSelected}
              data-index={index}
              onMouseEnter={() => onSelect(index)}
              onClick={() => onRequestKill(entry, false)}
              className={isSelected ? "row selected" : "row"}
            >
              <span className="row-icon text-muted-foreground" aria-hidden="true">
                <ProcessIcon
                  path={entry.iconPath}
                  fallback={<Activity size={13} strokeWidth={1.9} />}
                />
              </span>
              <span className="row-main">
                <span className="row-title">{entry.name}</span>
                {entry.count > 1 ? (
                  <span className="shrink-0 text-[12px] text-faint-foreground">
                    {t("process.group.count", { count: entry.count })}
                  </span>
                ) : null}
              </span>
              <span className="flex shrink-0 items-center gap-3.5 text-[12px] font-medium tabular-nums text-muted-foreground">
                <span className="inline-flex w-[66px] items-center justify-end gap-1.5">
                  <CpuGlyph size={13} className="opacity-60" />
                  <span>{entry.cpuPercent}</span>
                </span>
                <span className="inline-flex w-[80px] items-center justify-end gap-1.5">
                  <MemoryGlyph size={13} className="opacity-60" />
                  <span>{entry.memory}</span>
                </span>
              </span>
            </li>
          );
        })}
      </ul>
    </div>
  );
}
