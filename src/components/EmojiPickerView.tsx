import type { EmojiEntry } from "../lib/emojis";
import { useI18n } from "../i18n/i18n";
import { EmptyState } from "./ui/EmptyState";

interface EmojiPickerViewProps {
  entries: EmojiEntry[];
  selectedIndex: number;
  onSelect: (index: number) => void;
  onCopy: (entry: EmojiEntry) => void;
}

export function EmojiPickerView({
  entries,
  selectedIndex,
  onSelect,
  onCopy,
}: EmojiPickerViewProps) {
  const { t } = useI18n();
  const active = entries[selectedIndex] ?? null;

  if (entries.length === 0) {
    return (
      <EmptyState
        artwork="emoji"
        title={t("emoji.empty.title")}
        hint={t("emoji.empty.subtitle")}
      />
    );
  }

  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <div className="min-h-0 flex-1 overflow-y-auto py-2">
        <div className="grid grid-cols-8 gap-1.5" role="listbox" aria-label={t("builtin.emoji.title")}>
          {entries.map((entry, index) => {
            const isSelected = index === selectedIndex;
            return (
              <button
                key={entry.char}
                type="button"
                role="option"
                aria-selected={isSelected}
                data-index={index}
                title={entry.name}
                onMouseEnter={() => onSelect(index)}
                onClick={() => onCopy(entry)}
                className={
                  isSelected
                    ? "flex h-12 items-center justify-center rounded-[10px] bg-accent text-[24px] leading-none transition-colors"
                    : "flex h-12 items-center justify-center rounded-[10px] text-[24px] leading-none transition-colors hover:bg-elevated/70"
                }
              >
                <span>{entry.char}</span>
              </button>
            );
          })}
        </div>
      </div>
      {active ? (
        <div className="flex shrink-0 items-center gap-2.5 px-4 py-1.5 text-[12px] text-muted-foreground">
          <span className="text-[16px] leading-none">{active.char}</span>
          <span className="truncate font-medium text-foreground">{active.name}</span>
          <span className="truncate text-faint-foreground">{active.keywords.slice(0, 4).join(" · ")}</span>
        </div>
      ) : null}
    </div>
  );
}
