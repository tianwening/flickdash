import type { ReactNode } from "react";
import { formatShortcutParts } from "../../settings/settings";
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
    return <div className="sc-empty-hint">{emptyText}</div>;
  }

  return (
    <>
      {items.map((item) => {
        const selected = selectedId === item.id;
        return (
          <div
            key={item.id}
            data-row-id={item.id}
            className={`sc-row indent${selected ? " selected" : ""}`}
            style={selected ? { background: "var(--sc-selected)" } : undefined}
            onClick={() => onSelect?.(item.id)}
          >
            {item.icon}
            <div className="sc-lbl">
              <b>{item.title}</b>
              {item.conflict ? (
                <small className="sc-conflict-text" title={item.conflict}>
                  {item.conflict}
                </small>
              ) : item.subtitle ? (
                <small title={item.subtitle}>{item.subtitle}</small>
              ) : null}
            </div>
            {item.badge ?? null}
            <div className="sc-cmd-cols">
              {readOnly ? (
                <button
                  type="button"
                  className="sc-cmd-cols border-0 bg-transparent p-0"
                  onClick={(event) => {
                    event.stopPropagation();
                    onJump?.(item.id);
                  }}
                >
                  <div className="sc-col-alias">
                    <span className={item.alias ? "sc-alias" : "sc-alias empty"}>
                      {item.alias ?? "—"}
                    </span>
                  </div>
                  <div className="sc-col-hotkey">
                    {item.shortcut ? (
                      <span className={`sc-hotkey${item.conflict ? " conflict" : ""}`}>
                        {formatShortcutParts(item.shortcut, platform).map((tok, i) => (
                          <kbd key={`${tok}-${i}`}>{tok}</kbd>
                        ))}
                      </span>
                    ) : (
                      <span className="sc-hotkey empty">—</span>
                    )}
                  </div>
                </button>
              ) : (
                <>
                  <div className="sc-col-alias">
                    <AliasTrigger
                      value={item.alias}
                      onSave={(next) => onSaveAlias?.(item.id, next)}
                      onClear={() => onClearAlias?.(item.id)}
                    />
                  </div>
                  <div className="sc-col-hotkey">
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
