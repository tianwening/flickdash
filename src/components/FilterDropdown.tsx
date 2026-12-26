import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { Check, ChevronDown, List, Search } from "lucide-react";
import { t } from "../i18n/i18n";
import {
  isActionShortcut,
  isFilterShortcut,
  isShortcutComposing,
} from "../interaction/contract";

export interface FilterOption<T extends string = string> {
  value: T;
  label: string;
  icon?: string;
  iconNode?: ReactNode;
}

export interface FilterDropdownProps<T extends string = string> {
  open: boolean;
  value: T;
  options: FilterOption<T>[];
  disabled?: boolean;
  ariaLabel?: string;
  platform?: string;
  searchable?: boolean;
  searchPlaceholder?: string;
  skipRestoreFocus?: boolean;
  onSwitchToActions?: () => void;
  onToggle: () => void;
  onClose: () => void;
  onChange: (value: T) => void;
}

export function FilterDropdown<T extends string = string>(props: FilterDropdownProps<T>) {
  const {
    open,
    value,
    options,
    disabled,
    ariaLabel,
    platform,
    searchable = false,
    searchPlaceholder,
    skipRestoreFocus = false,
    onSwitchToActions,
    onToggle,
    onClose,
    onChange,
  } = props;
  const containerRef = useRef<HTMLDivElement | null>(null);
  const searchRef = useRef<HTMLInputElement | null>(null);
  const [query, setQuery] = useState("");
  const [activeIndex, setActiveIndex] = useState(0);
  const previousFocusRef = useRef<HTMLElement | null>(null);
  const wasOpenRef = useRef(false);
  const skipRestoreRef = useRef(false);
  skipRestoreRef.current = skipRestoreFocus;

  const filteredOptions = useMemo(() => {
    if (!searchable) return options;
    const needle = query.trim().toLowerCase();
    if (!needle) return options;
    return options.filter(
      (option) =>
        option.label.toLowerCase().includes(needle) ||
        option.value.toLowerCase().includes(needle),
    );
  }, [options, query, searchable]);

  const currentOption = options.find((option) => option.value === value) ?? options[0];
  const shortcutLabel = platform === "windows" ? "Ctrl P" : "⌘P";
  const label = ariaLabel ?? t("filterDropdown.aria");

  useEffect(() => {
    if (open) {
      wasOpenRef.current = true;
      previousFocusRef.current = document.activeElement instanceof HTMLElement ? document.activeElement : null;
      setQuery("");
      const idx = Math.max(
        0,
        options.findIndex((option) => option.value === value),
      );
      setActiveIndex(idx);
      if (searchable) {
        requestAnimationFrame(() => searchRef.current?.focus());
      }
      return;
    }
    if (wasOpenRef.current) {
      wasOpenRef.current = false;
      setQuery("");
      const prev = previousFocusRef.current;
      previousFocusRef.current = null;
      if (!skipRestoreRef.current) {
        requestAnimationFrame(() => {
          prev?.focus();
        });
      }
    }
  }, [open, options, searchable, value]);

  useEffect(() => {
    if (!open) return;
    const onPointerDown = (event: MouseEvent) => {
      if (!containerRef.current?.contains(event.target as Node)) {
        onClose();
      }
    };
    const onKeyDown = (event: KeyboardEvent) => {
      if (isShortcutComposing(event)) return;
      if (event.key === "Escape") {
        event.preventDefault();
        event.stopPropagation();
        if (event.repeat) return;
        onClose();
        return;
      }
      if (isFilterShortcut(event)) {
        event.preventDefault();
        event.stopPropagation();
        onClose();
        return;
      }
      if (isActionShortcut(event) && onSwitchToActions) {
        event.preventDefault();
        event.stopPropagation();
        skipRestoreRef.current = true;
        onSwitchToActions();
        return;
      }
      if (event.key === "ArrowDown") {
        event.preventDefault();
        event.stopPropagation();
        if (filteredOptions.length === 0) return;
        setActiveIndex((current) => (current + 1) % filteredOptions.length);
        return;
      }
      if (event.key === "ArrowUp") {
        event.preventDefault();
        event.stopPropagation();
        if (filteredOptions.length === 0) return;
        setActiveIndex((current) => (current - 1 + filteredOptions.length) % filteredOptions.length);
        return;
      }
      if (event.key === "Enter") {
        event.preventDefault();
        event.stopPropagation();
        if (event.repeat || filteredOptions.length === 0) return;
        const chosen = filteredOptions[activeIndex];
        if (chosen) {
          onChange(chosen.value);
        }
        onClose();
      }
    };
    document.addEventListener("mousedown", onPointerDown);
    window.addEventListener("keydown", onKeyDown, true);
    return () => {
      document.removeEventListener("mousedown", onPointerDown);
      window.removeEventListener("keydown", onKeyDown, true);
    };
  }, [open, filteredOptions, activeIndex, onChange, onClose, onSwitchToActions]);

  return (
    <div className="relative inline-flex items-center" ref={containerRef}>
      <button
        type="button"
        className={
          open
            ? "inline-flex items-center gap-1.5 rounded-chip bg-foreground/[0.08] px-2 py-1 text-[12px] text-foreground transition-colors disabled:opacity-50 dark:bg-white/[0.12]"
            : "inline-flex items-center gap-1.5 rounded-chip px-2 py-1 text-[12px] text-muted-foreground transition-colors hover:bg-foreground/[0.06] hover:text-foreground disabled:opacity-50 dark:hover:bg-white/[0.09]"
        }
        aria-haspopup="listbox"
        aria-expanded={open}
        aria-label={label}
        title={`${label} (${shortcutLabel})`}
        disabled={disabled}
        onClick={onToggle}
      >
        <List size={14} className="shrink-0 opacity-80" aria-hidden="true" />
        <span className="truncate">{currentOption?.label ?? ""}</span>
        <ChevronDown size={13} className="shrink-0 opacity-80" aria-hidden="true" />
      </button>
      {open ? (
        <div className="absolute right-0 top-full z-40 mt-1.5 w-[204px] overflow-hidden rounded-[12px] border border-black/[0.06] bg-background/92 shadow-[0_12px_32px_-8px_rgba(0,0,0,0.18),0_2px_6px_-1px_rgba(0,0,0,0.08)] backdrop-blur-xl dark:border-white/[0.10] dark:bg-background/88">
          {searchable ? (
            <div className="flex items-center gap-1.5 border-b border-border/60 px-2.5 py-2">
              <Search size={13} className="shrink-0 text-faint-foreground" aria-hidden="true" />
              <input
                ref={searchRef}
                type="text"
                value={query}
                placeholder={searchPlaceholder ?? t("filterDropdown.aria")}
                onChange={(event) => {
                  setQuery(event.target.value);
                  setActiveIndex(0);
                }}
                className="w-full bg-transparent text-[12px] text-foreground placeholder:text-faint-foreground focus:outline-none"
              />
            </div>
          ) : null}
          <ul
            className="max-h-[300px] overflow-y-auto p-1.5"
            role="listbox"
            aria-label={label}
          >
            {filteredOptions.map((option, index) => {
              const selected = option.value === value;
              const active = index === activeIndex;
              return (
                <li key={option.value} role="none">
                  <button
                    type="button"
                    role="option"
                    aria-selected={selected}
                    className={[
                      "flex w-full items-center justify-between gap-2 rounded-[7px] px-2.5 py-1.5 text-left text-[12px] transition-colors",
                      active ? "bg-accent text-foreground" : "text-muted-foreground hover:bg-elevated",
                      selected ? "font-medium text-foreground" : "",
                    ]
                      .filter(Boolean)
                      .join(" ")}
                    onMouseEnter={() => setActiveIndex(index)}
                    onClick={() => {
                      onChange(option.value);
                      onClose();
                    }}
                  >
                    <span className="flex min-w-0 items-center gap-2">
                      {option.iconNode ? (
                        <span className="inline-flex shrink-0 items-center opacity-80" aria-hidden="true">
                          {option.iconNode}
                        </span>
                      ) : null}
                      <span className="truncate">{option.label}</span>
                    </span>
                    {selected ? (
                      <Check size={13} className="shrink-0 text-primary" aria-hidden="true" />
                    ) : null}
                  </button>
                </li>
              );
            })}
          </ul>
        </div>
      ) : null}
    </div>
  );
}
