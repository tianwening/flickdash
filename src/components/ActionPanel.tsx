import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { ActionIcon, type ActionIconName } from "./icons/ActionIcon";
import { t } from "../i18n/i18n";
import {
  isActionShortcut,
  isFilterShortcut,
  isShortcutComposing,
} from "../interaction/contract";

export interface ActionHotkey {
  key: string;
  mod?: boolean;
  shift?: boolean;
  alt?: boolean;
}

export interface ActionItem {
  id: string;
  title: string;
  icon: ActionIconName;
  shortcut?: string[];
  hotkey?: ActionHotkey;
  keywords?: string[];
  section?: string;
  destructive?: boolean;
  disabled?: boolean;
  onSelect: () => void;
}

export function matchesActionHotkey(
  event: {
    key: string;
    metaKey?: boolean;
    ctrlKey?: boolean;
    shiftKey?: boolean;
    altKey?: boolean;
    keyCode?: number;
    isComposing?: boolean;
    repeat?: boolean;
  },
  hotkey: ActionHotkey | undefined,
): boolean {
  if (!hotkey || isShortcutComposing(event) || event.repeat) return false;
  const wantMod = Boolean(hotkey.mod);
  const wantShift = Boolean(hotkey.shift);
  const wantAlt = Boolean(hotkey.alt);
  if (!wantMod && !wantAlt) return false;
  const hasMod = Boolean(event.metaKey || event.ctrlKey);
  if (hasMod !== wantMod) return false;
  if (Boolean(event.shiftKey) !== wantShift) return false;
  if (Boolean(event.altKey) !== wantAlt) return false;
  return event.key.toLowerCase() === hotkey.key.toLowerCase();
}

export interface ActionPanelProps {
  open: boolean;
  title?: string;
  align?: "left" | "right";
  ariaLabel?: string;
  actions: ActionItem[];
  skipRestoreFocus?: boolean;
  onSwitchToFilter?: () => void;
  onClose: () => void;
}

export function ActionPanel(props: ActionPanelProps) {
  const {
    open,
    title,
    align = "right",
    ariaLabel,
    actions,
    skipRestoreFocus = false,
    onSwitchToFilter,
    onClose,
  } = props;
  const label = ariaLabel ?? t("actionPanel.aria");
  const [query, setQuery] = useState("");
  const [selectedIndex, setSelectedIndex] = useState(0);
  const inputRef = useRef<HTMLInputElement | null>(null);
  const panelRef = useRef<HTMLDivElement | null>(null);
  const itemRefs = useRef<Array<HTMLButtonElement | null>>([]);
  const previousFocusRef = useRef<HTMLElement | null>(null);
  const wasOpenRef = useRef(false);
  const skipRestoreRef = useRef(false);
  skipRestoreRef.current = skipRestoreFocus;

  const filtered = useMemo(() => {
    const needle = query.trim().toLowerCase();
    if (!needle) return actions;
    return actions.filter((action) => {
      if (action.title.toLowerCase().includes(needle)) return true;
      return Boolean(
        action.keywords?.some((keyword) => keyword.toLowerCase().includes(needle)),
      );
    });
  }, [actions, query]);

  useEffect(() => {
    if (open) {
      wasOpenRef.current = true;
      previousFocusRef.current = document.activeElement instanceof HTMLElement ? document.activeElement : null;
      setQuery("");
      setSelectedIndex(0);
      const timer = window.setTimeout(() => {
        inputRef.current?.focus();
      }, 0);
      return () => window.clearTimeout(timer);
    }
    if (wasOpenRef.current) {
      wasOpenRef.current = false;
      const prev = previousFocusRef.current;
      previousFocusRef.current = null;
      if (!skipRestoreRef.current) {
        requestAnimationFrame(() => {
          prev?.focus();
        });
      }
    }
  }, [open]);

  useEffect(() => {
    setSelectedIndex((current) => {
      if (filtered.length === 0) return 0;
      return Math.min(current, filtered.length - 1);
    });
  }, [filtered.length]);

  useEffect(() => {
    if (!open) return;
    const activeEl = itemRefs.current[selectedIndex];
    if (activeEl && typeof activeEl.scrollIntoView === "function") {
      activeEl.scrollIntoView({ block: "nearest" });
    }
  }, [open, selectedIndex, filtered.length]);

  useEffect(() => {
    if (!open) return;
    const onPointerDown = (event: MouseEvent) => {
      if (!panelRef.current?.contains(event.target as Node)) {
        onClose();
      }
    };
    document.addEventListener("mousedown", onPointerDown);
    return () => document.removeEventListener("mousedown", onPointerDown);
  }, [open, onClose]);

  const runAction = useCallback(
    (action: ActionItem | undefined) => {
      if (!action || action.disabled) return;
      onClose();
      action.onSelect();
    },
    [onClose],
  );

  useEffect(() => {
    if (!open) return;
    const onKeyDown = (event: KeyboardEvent) => {
      if (isShortcutComposing(event)) return;
      if (event.key === "Escape") {
        event.preventDefault();
        event.stopPropagation();
        if (event.repeat) return;
        onClose();
        return;
      }
      if (isActionShortcut(event)) {
        event.preventDefault();
        event.stopPropagation();
        onClose();
        return;
      }
      if (isFilterShortcut(event) && onSwitchToFilter) {
        event.preventDefault();
        event.stopPropagation();
        skipRestoreRef.current = true;
        onSwitchToFilter();
        return;
      }
      if (event.key === "ArrowDown") {
        event.preventDefault();
        event.stopPropagation();
        if (filtered.length === 0) return;
        setSelectedIndex((current) => (current + 1) % filtered.length);
        return;
      }
      if (event.key === "ArrowUp") {
        event.preventDefault();
        event.stopPropagation();
        if (filtered.length === 0) return;
        setSelectedIndex((current) => (current - 1 + filtered.length) % filtered.length);
        return;
      }
      if (event.key === "Enter") {
        event.preventDefault();
        event.stopPropagation();
        if (event.repeat) return;
        runAction(filtered[selectedIndex]);
        return;
      }
      const hotkeyMatch = actions.find(
        (action) => !action.disabled && matchesActionHotkey(event, action.hotkey),
      );
      if (hotkeyMatch) {
        event.preventDefault();
        event.stopPropagation();
        runAction(hotkeyMatch);
      }
    };
    window.addEventListener("keydown", onKeyDown, true);
    return () => window.removeEventListener("keydown", onKeyDown, true);
  }, [actions, filtered, onClose, onSwitchToFilter, open, runAction, selectedIndex]);

  if (!open) return null;

  return (
    <div
      className={`pointer-events-auto absolute inset-0 z-50 flex items-end p-3 ${align === "left" ? "justify-start" : "justify-end"}`}
      aria-hidden="false"
    >
      <div
        ref={panelRef}
        className="mb-10 flex max-h-[340px] w-[300px] animate-[panel-enter_120ms_ease-out] flex-col overflow-hidden rounded-[12px] border border-border-strong bg-elevated/95 shadow-[0_22px_60px_rgba(0,0,0,0.36)] backdrop-blur-md motion-reduce:animate-none"
        role="dialog"
        aria-modal="true"
        aria-label={label}
      >
        {title ? (
          <div className="border-b border-border px-3 py-2.5">
            <span className="block truncate text-[11px] font-semibold tracking-[0.04em] text-faint-foreground">{title}</span>
          </div>
        ) : null}
        <ul className="flex-1 overflow-y-auto py-1.5 pl-1.5 pr-3.5" role="listbox" aria-label={label}>
          {filtered.length === 0 ? (
            <li className="px-3 py-4 text-center text-[12px] text-faint-foreground">{t("actionPanel.empty")}</li>
          ) : (
            filtered.map((action, index) => {
              const previous = index > 0 ? filtered[index - 1] : null;
              const showDivider = previous !== null && previous.section !== action.section;
              const selected = index === selectedIndex;
              return (
                <li key={action.id} role="none">
                  {showDivider ? <div className="my-1 h-px bg-border" aria-hidden="true" /> : null}
                  <button
                    ref={(element) => {
                      itemRefs.current[index] = element;
                    }}
                    type="button"
                    role="option"
                    aria-selected={selected}
                    disabled={action.disabled}
                    className={[
                      "flex w-full items-center gap-2 rounded-control px-2.5 py-1.5 text-left text-[13px] transition-colors disabled:opacity-45",
                      selected ? "bg-accent text-foreground" : "text-foreground hover:bg-elevated/70",
                      action.destructive ? "text-destructive" : "",
                    ]
                      .filter(Boolean)
                      .join(" ")}
                    onMouseEnter={() => setSelectedIndex(index)}
                    onClick={() => runAction(action)}
                  >
                    <ActionIcon name={action.icon} />
                    <span className="min-w-0 flex-1 truncate">{action.title}</span>
                    {action.shortcut && action.shortcut.length > 0 ? (
                      <span className="flex shrink-0 items-center gap-0.5" aria-hidden="true">
                        {(() => {
                          const seen = new Map<string, number>();
                          return action.shortcut.map((keyLabel) => {
                            const count = seen.get(keyLabel) ?? 0;
                            seen.set(keyLabel, count + 1);
                            return (
                              <kbd
                                key={`${action.id}-k-${keyLabel}-${count}`}
                                className="fd-kbd"
                              >
                                {keyLabel === "↩" ? "↵" : keyLabel}
                              </kbd>
                            );
                          });
                        })()}
                      </span>
                    ) : null}
                  </button>
                </li>
              );
            })
          )}
        </ul>
        <div className="border-t border-border px-2.5 py-1.5">
          <input
            ref={inputRef}
            type="text"
            className="w-full bg-transparent text-[13px] text-foreground placeholder:text-faint-foreground focus:outline-none"
            value={query}
            placeholder={t("actionPanel.searchPlaceholder")}
            onChange={(event) => setQuery(event.target.value)}
          />
        </div>
      </div>
    </div>
  );
}
