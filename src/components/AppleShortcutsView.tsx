import { useEffect, useRef } from "react";
import { useI18n } from "../i18n/i18n";
import type { AppleShortcutEntry } from "../lib/integrationsLogic";
import { BuiltinIcon } from "./icons/BuiltinIcons";
import { EmptyState } from "./ui/EmptyState";

interface AppleShortcutsViewProps {
  items: readonly AppleShortcutEntry[];
  selected: number;
  loading: boolean;
  error: string | null;
  onSelect: (index: number) => void;
  onRun: (item: AppleShortcutEntry) => void;
}

export function AppleShortcutsView({
  items,
  selected,
  loading,
  error,
  onSelect,
  onRun,
}: AppleShortcutsViewProps) {
  const { t } = useI18n();
  const activeRef = useRef<HTMLButtonElement | null>(null);

  useEffect(() => {
    activeRef.current?.scrollIntoView({ block: "nearest" });
  }, [selected, items.length]);

  if (loading && items.length === 0) {
    return (
      <div className="flex flex-1 items-center justify-center px-6 py-12 text-[13px] text-muted-foreground">
        {t("appleShortcuts.loading")}
      </div>
    );
  }

  if (error) {
    return (
      <EmptyState
        title={t("appleShortcuts.errorTitle")}
        hint={error}
      />
    );
  }

  if (items.length === 0) {
    return (
      <EmptyState
        title={t("appleShortcuts.emptyTitle")}
        hint={t("appleShortcuts.emptyHint")}
      />
    );
  }

  return (
    <div className="flex flex-col gap-0.5 px-2 pt-2 pb-[calc(var(--footer-h,44px)+12px)]">
      {items.map((item, index) => {
        const active = index === selected;
        return (
          <button
            key={item.name}
            ref={active ? activeRef : undefined}
            type="button"
            onMouseEnter={() => onSelect(index)}
            onClick={() => onRun(item)}
            className={[
              "flex w-full cursor-pointer items-center gap-3 rounded-[9px] border-0 px-2.5 py-2 text-left transition-colors",
              active ? "bg-accent text-foreground" : "bg-transparent text-foreground hover:bg-foreground/[0.04]",
            ].join(" ")}
          >
            <BuiltinIcon name="apple-shortcuts" size={22} />
            <span className="min-w-0 flex-1 truncate text-[13px] font-medium">
              {item.name}
            </span>
            {item.folder ? (
              <span className="shrink-0 rounded-[5px] bg-foreground/[0.07] px-1.5 py-0.5 text-[11px] text-muted-foreground dark:bg-white/[0.10]">
                {item.folder}
              </span>
            ) : null}
          </button>
        );
      })}
    </div>
  );
}
