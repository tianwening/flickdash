import type { ReactNode } from "react";
import { formatShortcutParts } from "../../settings/settings";
import { AliasTrigger, HotkeyTrigger } from "./InlineTriggers";
import {
  SET_ALIAS,
  SET_ALIAS_EMPTY,
  SET_COL_ALIAS,
  SET_COL_HOTKEY,
  SET_CMD_COLS,
  SET_CONFLICT,
  SET_EMPTY_HINT,
  SET_HOTKEY,
  SET_HOTKEY_CONFLICT,
  SET_HOTKEY_EMPTY,
  SET_HOTKEY_KBD,
  SET_LABEL,
  SET_LABEL_SUB,
  SET_LABEL_TITLE,
  SET_ROW,
  SET_ROW_INDENT,
} from "./styles";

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
    return <div className={SET_EMPTY_HINT}>{emptyText}</div>;
  }

  return (
    <>
      {items.map((item) => {
        const selected = selectedId === item.id;
        return (
          <div
            key={item.id}
            data-row-id={item.id}
            className={[
              SET_ROW,
              SET_ROW_INDENT,
              "transition-colors duration-200 ease-out",
              selected ? "bg-accent" : "hover:bg-foreground/[0.03]",
            ].join(" ")}
            onClick={() => onSelect?.(item.id)}
          >
            {item.icon}
            <div className={SET_LABEL}>
              <b className={SET_LABEL_TITLE}>{item.title}</b>
              {item.conflict ? (
                <small className={`${SET_LABEL_SUB} ${SET_CONFLICT}`} title={item.conflict}>
                  {item.conflict}
                </small>
              ) : item.subtitle ? (
                <small className={SET_LABEL_SUB} title={item.subtitle}>
                  {item.subtitle}
                </small>
              ) : null}
            </div>
            {item.badge ?? null}
            <div className={SET_CMD_COLS}>
              {readOnly ? (
                <button
                  type="button"
                  className={`${SET_CMD_COLS} border-0 bg-transparent p-0`}
                  onClick={(event) => {
                    event.stopPropagation();
                    onJump?.(item.id);
                  }}
                >
                  <div className={SET_COL_ALIAS}>
                    <span className={item.alias ? SET_ALIAS : `${SET_ALIAS} ${SET_ALIAS_EMPTY}`}>
                      {item.alias ?? "—"}
                    </span>
                  </div>
                  <div className={SET_COL_HOTKEY}>
                    {item.shortcut ? (
                      <span
                        className={`${SET_HOTKEY}${item.conflict ? ` ${SET_HOTKEY_CONFLICT}` : ""}`}
                      >
                        {(() => {
                          const seen = new Map<string, number>();
                          return formatShortcutParts(item.shortcut, platform).map((tok) => {
                            const count = seen.get(tok) ?? 0;
                            seen.set(tok, count + 1);
                            return (
                              <kbd key={`${tok}-${count}`} className={SET_HOTKEY_KBD}>
                                {tok}
                              </kbd>
                            );
                          });
                        })()}
                      </span>
                    ) : (
                      <span className={`${SET_HOTKEY} ${SET_HOTKEY_EMPTY}`}>—</span>
                    )}
                  </div>
                </button>
              ) : (
                <>
                  <div className={SET_COL_ALIAS}>
                    <AliasTrigger
                      value={item.alias}
                      onSave={(next) => onSaveAlias?.(item.id, next)}
                      onClear={() => onClearAlias?.(item.id)}
                    />
                  </div>
                  <div className={SET_COL_HOTKEY}>
                    <HotkeyTrigger
                      value={item.shortcut}
                      platform={platform}
                      conflict={item.conflict}
                      onSave={(next) => onSaveHotkey?.(item.id, next)}
                      onClear={() => onClearHotkey?.(item.id)}
                    />
                  </div>
                </>
              )}
            </div>
          </div>
        );
      })}
    </>
  );
}
