import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { Check, ChevronDown, ListFilter, Search } from "lucide-react";
import { t } from "../i18n/i18n";
import {
  isActionShortcut,
  isFilterShortcut,
  isShortcutComposing,
  platformModifier,
} from "../interaction/contract";

export interface FilterOption<T extends string = string> {
  value: T;
  label: string;
  /** Leading monochrome glyph for this option. Every filter option carries one. */
  iconNode: ReactNode;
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
  /** Optional group heading rendered above the option list. */
  heading?: string;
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
    heading,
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
  const shortcutLabel = `${platformModifier(platform ?? "")}P`;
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
      if (event.key === "Enter" && !event.metaKey && !event.ctrlKey && !event.shiftKey && !event.altKey) {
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
    <div className="relative inline-flex min-w-0 shrink-0 items-center" ref={containerRef} data-no-drag>
      <button
        type="button"
        className={[
          "inline-flex h-8 max-w-[190px] items-center gap-2 rounded-[10px] px-2.5 text-[13px] font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-primary/40 disabled:opacity-50",
          open
            ? "bg-foreground/[0.10] text-foreground dark:bg-white/[0.13]"
            : "bg-foreground/[0.05] text-muted-foreground hover:bg-foreground/[0.09] hover:text-foreground dark:bg-white/[0.07] dark:hover:bg-white/[0.11]",
        ].join(" ")}
        aria-haspopup="listbox"
        aria-expanded={open}
        aria-label={label}
        aria-keyshortcuts={platform === "windows" ? "Control+P" : "Meta+P"}
        title={`${label} (${shortcutLabel})`}
        disabled={disabled}
        onMouseDown={event => event.preventDefault()}
        onClick={onToggle}
      >
        <span
          className="inline-flex size-4 shrink-0 items-center justify-center opacity-80"
          aria-hidden="true"
        >
          {currentOption?.iconNode ?? <ListFilter size={14} />}
        </span>
        <span className="truncate">{currentOption?.label ?? ""}</span>
        <ChevronDown size={13} className={`shrink-0 opacity-70 ${open ? "rotate-180" : ""}`} aria-hidden="true" />
      </button>
      {open ? (
        <div aria-hidden="true" className="fixed inset-0 z-30" onMouseDown={event => {
          event.preventDefault();
          event.stopPropagation();
          onClose();
        }} />
      ) : null}
      {open ? (
        <div className="absolute right-0 top-full z-40 mt-2 w-[220px] overflow-hidden rounded-[14px] border border-border/75 bg-background/88 shadow-xl backdrop-blur-xl backdrop-saturate-125 dark:bg-elevated/85">
          {searchable ? (
            <div className="flex h-10 items-center gap-2 border-b border-border/60 px-3">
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
                className="w-full bg-transparent text-[13px] text-foreground placeholder:text-muted-foreground focus:outline-none"
              />
            </div>
          ) : null}
          {heading ? (
            <div className="px-3 pb-0.5 pt-2 text-[11px] font-medium text-faint-foreground">
              {heading}
            </div>
          ) : null}
          <ul
            className="max-h-[300px] overflow-y-auto py-1.5 pl-1.5 pr-3.5"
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
                      "flex min-h-8 w-full items-center justify-between gap-2 rounded-[8px] px-2.5 py-1.5 text-left text-[13px] transition-colors",
                      active ? "bg-accent text-foreground" : "text-muted-foreground hover:bg-elevated",
                      selected ? "font-medium text-foreground" : "",
                    ]
                      .filter(Boolean)
                      .join(" ")}
                    onMouseMove={() => setActiveIndex(index)}
                    onClick={() => {
                      onChange(option.value);
                      onClose();
                    }}
                  >
                    <span className="flex min-w-0 items-center gap-2">
                      <span
                        className="inline-flex size-4 shrink-0 items-center justify-center opacity-80"
                        aria-hidden="true"
                      >
                        {option.iconNode}
                      </span>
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
