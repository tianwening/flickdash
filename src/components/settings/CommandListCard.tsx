import type { ReactNode } from "react";
import { AliasTrigger, HotkeyTrigger } from "./InlineTriggers";

export interface CommandRowData {
  id: string;
  title: string;
  subtitle?: string | null;
  icon: ReactNode;
  alias: string | null;
  shortcut: string | null;
  conflict?: string | null;
  badge?: ReactNode;
}

interface CommandListCardProps {
  items: CommandRowData[];
  platform: string;
  selectedId?: string | null;
  emptyText: string;
  readOnly?: boolean;
  onSelect?: (id: string) => void;
  onSaveAlias?: (id: string, alias: string) => void | Promise<void>;
  onClearAlias?: (id: string) => void | Promise<void>;
  onSaveHotkey?: (id: string, shortcut: string) => void | Promise<void>;
  onClearHotkey?: (id: string) => void | Promise<void>;
  onJump?: (id: string) => void;
}

export function CommandListCard({
  items,
  platform,
  selectedId = null,
  emptyText,
  readOnly = false,
  onSelect,
  onSaveAlias,
  onClearAlias,
  onSaveHotkey,
  onClearHotkey,
  onJump,
}: CommandListCardProps) {
  if (items.length === 0) {
    return (
      <div className="px-3.5 py-6 text-center text-[12px] text-faint-foreground">
        {emptyText}
      </div>
    );
  }

  return (
    <>
      {items.map((item) => {
        const selected = selectedId === item.id;
        return (
          <div
            key={item.id}
            data-row-id={item.id}
            className={
              selected
                ? "flex min-h-[50px] items-center gap-3 bg-accent px-3.5 py-2 shadow-[inset_0_0_0_1px_var(--border-strong)] transition-colors"
                : "flex min-h-[50px] items-center gap-3 px-3.5 py-2 transition-colors hover:bg-elevated/60"
            }
            onClick={() => onSelect?.(item.id)}
          >
            <span className="inline-flex h-[30px] w-[30px] shrink-0 items-center justify-center rounded-[8px] text-[13px] font-semibold text-white">
              {item.icon}
            </span>
            <div className="min-w-0 flex-1">
              <div className="truncate text-[13px] font-medium text-foreground">
                {item.title}
              </div>
              {item.subtitle ? (
                <div
                  className={
                    item.conflict
                      ? "mt-0.5 truncate text-[11.5px] text-destructive"
                      : "mt-0.5 truncate text-[11.5px] text-faint-foreground"
                  }
                  title={item.conflict ?? item.subtitle}
                >
                  {item.conflict ?? item.subtitle}
                </div>
              ) : item.conflict ? (
                <div
                  className="mt-0.5 truncate text-[11.5px] text-destructive"
                  title={item.conflict}
                >
                  {item.conflict}
                </div>
              ) : null}
            </div>
            <div className="flex shrink-0 items-center gap-2">
              {item.badge ?? null}
              {readOnly ? (
                <button
                  type="button"
                  className="inline-flex items-center gap-2.5 rounded-[6px] px-1.5 py-0.5 transition-colors hover:bg-sunken"
                  onClick={(event) => {
                    event.stopPropagation();
                    onJump?.(item.id);
                  }}
                >
                  <span
                    className={
                      item.alias
                        ? "font-mono text-[12.5px] text-foreground"
                        : "text-[12.5px] text-faint-foreground"
                    }
                  >
                    {item.alias ?? "Alias"}
                  </span>
                  <span
                    className={
                      item.shortcut
                        ? item.conflict
                          ? "font-mono text-[12.5px] font-medium text-destructive"
                          : "font-mono text-[12.5px] text-foreground"
                        : "text-[12.5px] text-faint-foreground"
                    }
                  >
                    {item.shortcut ?? "Add Hotkey"}
                  </span>
                </button>
              ) : (
                <>
                  <AliasTrigger
                    value={item.alias}
                    onSave={(next) => onSaveAlias?.(item.id, next)}
                    onClear={() => onClearAlias?.(item.id)}
                  />
                  <HotkeyTrigger
                    value={item.shortcut}
                    platform={platform}
                    conflict={item.conflict}
                    onSave={(next) => onSaveHotkey?.(item.id, next)}
                    onClear={() => onClearHotkey?.(item.id)}
                  />
                </>
              )}
            </div>
          </div>
        );
      })}
    </>
  );
}
