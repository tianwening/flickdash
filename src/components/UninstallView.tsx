import { Package } from "lucide-react";
import type { UninstallRow } from "../ipc";
import { useI18n } from "../i18n/i18n";
import { EmptyState } from "./ui/EmptyState";
import { LoadingState } from "./ui/LoadingState";

interface UninstallViewProps {
  entries: UninstallRow[];
  selectedIndex: number;
  loading: boolean;
  error: string | null;
  onSelect: (index: number) => void;
  /** Enter or a click on a row: opens the confirmation, never removes at once. */
  onRequestUninstall: (entry: UninstallRow) => void;
}

/** The applications that can be uninstalled. */
export function UninstallView({
  entries,
  selectedIndex,
  loading,
  error,
  onSelect,
  onRequestUninstall,
}: UninstallViewProps) {
  const { t } = useI18n();

  if (error) {
    return (
      <div className="flex flex-1 flex-col items-center justify-center px-6 text-center">
        <div className="text-[13px] font-medium text-destructive">{error}</div>
      </div>
    );
  }

  if (loading && entries.length === 0) {
    return <LoadingState label={t("uninstall.loading")} />;
  }

  if (entries.length === 0) {
    return (
      <EmptyState
        artwork="uninstall"
        title={t("uninstall.empty")}
        hint={t("uninstall.emptyHint")}
      />
    );
  }

  return (
    <div className="py-2">
      <ul className="results" role="listbox" aria-label={t("builtin.uninstall-app.title")}>
        {entries.map((entry, index) => {
          const isSelected = index === selectedIndex;
          return (
            <li
              key={entry.id}
              role="option"
              aria-selected={isSelected}
              data-index={index}
              onMouseEnter={() => onSelect(index)}
              onClick={() => onRequestUninstall(entry)}
              className={isSelected ? "row selected" : "row"}
            >
              <span className="row-icon text-muted-foreground" aria-hidden="true">
                <Package size={13} strokeWidth={1.9} />
              </span>
              <span className="row-main">
                <span className="row-title">{entry.name}</span>
                <span className="row-sub">{entry.location}</span>
              </span>
              <span className="row-kind tabular-nums">{entry.version}</span>
            </li>
          );
        })}
      </ul>
    </div>
  );
}
