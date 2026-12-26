import { Globe } from "lucide-react";
import { useI18n } from "../i18n/i18n";
import type { BrowserTabMatch } from "../ipc";
import { EmptyState } from "./ui/EmptyState";
import { LoadingState } from "./ui/LoadingState";

export interface BrowserTabsViewProps {
  items: BrowserTabMatch[];
  selectedIndex: number;
  loading?: boolean;
  error?: string | null;
  onSelect: (index: number) => void;
  onActivate: (item: BrowserTabMatch) => void;
  onOpenSettings?: () => void;
}

export function BrowserTabsView({
  items,
  selectedIndex,
  loading = false,
  error = null,
  onSelect,
  onActivate,
  onOpenSettings,
}: BrowserTabsViewProps) {
  const { t } = useI18n();
  if (loading) {
    return <LoadingState label={t("browser.loading")} />;
  }
  if (error) {
    return (
      <div className="flex flex-1 flex-col items-center">
        <EmptyState
          artwork="browser"
          title={error}
          hint={t("browser.disconnectedHint")}
        />
        {onOpenSettings ? (
          <button
            type="button"
            className="-mt-4 rounded-md bg-foreground/[0.08] px-3 py-1.5 text-[12px] font-medium text-foreground transition-colors hover:bg-foreground/[0.12] dark:bg-white/[0.12] dark:hover:bg-white/[0.18]"
            onClick={onOpenSettings}
          >
            {t("browser.openSettings")}
          </button>
        ) : null}
      </div>
    );
  }
  if (items.length === 0) {
    return (
      <EmptyState
        artwork="browser"
        title={t("browser.empty")}
        hint={t("browser.emptyHint")}
      />
    );
  }
  return (
    <ul className="results" role="listbox" aria-label={t("browser.ariaLabel")}>
      {items.map((item, index) => {
        const active = index === selectedIndex;
        return (
          <li
            key={`${item.hostId}:${item.id}`}
            role="option"
            aria-selected={active}
            className={active ? "row selected" : "row"}
            data-index={index}
            onMouseEnter={() => onSelect(index)}
            onClick={() => onActivate(item)}
          >
            <span className="row-icon kind-link" aria-hidden="true">
              <Globe size={13} strokeWidth={1.9} />
            </span>
            <div className="row-main">
              <span className="row-title">{item.title || item.url}</span>
              <span className="row-subtitle">{item.domain || item.url}</span>
            </div>
            {item.active ? (
              <span className="rounded bg-foreground/[0.08] px-1.5 py-0.5 text-[10px] font-medium text-muted-foreground dark:bg-white/[0.12]">
                {t("browser.activeBadge")}
              </span>
            ) : null}
            <span className="row-kind kind-link">{item.browser}</span>
          </li>
        );
      })}
    </ul>
  );
}
