import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { t } from "../i18n";

export interface ActionItem {
  id: string;
  title: string;
  icon?: ReactNode;
  shortcut?: string[];
  section?: string;
  destructive?: boolean;
  disabled?: boolean;
  onSelect: () => void;
}

export interface ActionPanelProps {
  open: boolean;
  title?: string;
  actions: ActionItem[];
  onClose: () => void;
}

export function ActionPanel(props: ActionPanelProps) {
  const { open, title, actions, onClose } = props;
  const [query, setQuery] = useState("");
  const [selectedIndex, setSelectedIndex] = useState(0);
  const inputRef = useRef<HTMLInputElement | null>(null);
  const panelRef = useRef<HTMLDivElement | null>(null);
  const previousFocusRef = useRef<HTMLElement | null>(null);
  const wasOpenRef = useRef(false);

  const filtered = useMemo(() => {
    const needle = query.trim().toLowerCase();
    if (!needle) return actions;
    return actions.filter((action) => action.title.toLowerCase().includes(needle));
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
      requestAnimationFrame(() => {
        prev?.focus();
      });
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
    const onPointerDown = (event: MouseEvent) => {
      if (!panelRef.current?.contains(event.target as Node)) {
        onClose();
      }
    };
    document.addEventListener("mousedown", onPointerDown);
    return () => document.removeEventListener("mousedown", onPointerDown);
  }, [open, onClose]);

  if (!open) return null;

  const runAction = (action: ActionItem | undefined) => {
    if (!action || action.disabled) return;
    onClose();
    action.onSelect();
  };

  const handleKeyDown = (event: React.KeyboardEvent<HTMLDivElement>) => {
    if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      onClose();
      return;
    }
    if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === "k") {
      event.preventDefault();
      event.stopPropagation();
      onClose();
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
      runAction(filtered[selectedIndex]);
    }
  };

  return (
    <div className="pointer-events-auto absolute inset-0 z-50 flex items-end justify-end p-3" aria-hidden="false">
      <div
        ref={panelRef}
        className="mb-9 flex max-h-[340px] w-[300px] flex-col overflow-hidden rounded-panel border border-border bg-background/95 shadow-2xl backdrop-blur-md"
        role="dialog"
        aria-modal="true"
        aria-label={t("actionPanel.aria")}
        onKeyDown={handleKeyDown}
      >
        {title ? (
          <div className="border-b border-border px-3 py-2">
            <span className="block truncate text-[12px] font-medium text-muted-foreground">{title}</span>
          </div>
        ) : null}
        <ul className="flex-1 overflow-y-auto p-1.5" role="listbox" aria-label={t("actionPanel.aria")}>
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
                    {action.icon ? (
                      <span className="flex h-4 w-4 shrink-0 items-center justify-center opacity-80" aria-hidden="true">
                        {action.icon}
                      </span>
                    ) : null}
                    <span className="min-w-0 flex-1 truncate">{action.title}</span>
                    {action.shortcut && action.shortcut.length > 0 ? (
                      <span className="flex shrink-0 items-center gap-0.5" aria-hidden="true">
                        {action.shortcut.map((keyLabel, keyIndex) => (
                          <kbd
                            key={`${action.id}-k-${keyIndex}`}
                            className="inline-flex min-w-[18px] items-center justify-center rounded border border-border bg-sunken px-1 text-[10px] text-muted-foreground"
                          >
                            {keyLabel}
                          </kbd>
                        ))}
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
