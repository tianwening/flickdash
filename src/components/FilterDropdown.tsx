import { useEffect, useRef, useState } from "react";
import { Check, ChevronDown, ListFilter } from "lucide-react";
import { t } from "../i18n/i18n";

export interface FilterOption<T extends string = string> {
  value: T;
  label: string;
  icon?: string;
}

export interface FilterDropdownProps<T extends string = string> {
  open: boolean;
  value: T;
  options: FilterOption<T>[];
  disabled?: boolean;
  ariaLabel?: string;
  platform?: string;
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
    onToggle,
    onClose,
    onChange,
  } = props;
  const containerRef = useRef<HTMLDivElement | null>(null);
  const [activeIndex, setActiveIndex] = useState(0);
  const previousFocusRef = useRef<HTMLElement | null>(null);
  const wasOpenRef = useRef(false);

  const currentOption = options.find((option) => option.value === value) ?? options[0];
  const shortcutLabel = platform === "windows" ? "Ctrl P" : "⌘P";

  useEffect(() => {
    if (open) {
      wasOpenRef.current = true;
      previousFocusRef.current = document.activeElement instanceof HTMLElement ? document.activeElement : null;
      const idx = Math.max(
        0,
        options.findIndex((option) => option.value === value),
      );
      setActiveIndex(idx);
      return;
    }
    if (wasOpenRef.current) {
      wasOpenRef.current = false;
      const prev = previousFocusRef.current;
      previousFocusRef.current = null;
      requestAnimationFrame(() => {
        prev?.focus();
      });
    }
  }, [open, options, value]);

  useEffect(() => {
    if (!open) return;
    const onPointerDown = (event: MouseEvent) => {
      if (!containerRef.current?.contains(event.target as Node)) {
        onClose();
      }
    };
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.preventDefault();
        event.stopPropagation();
        onClose();
        return;
      }
      if (event.key === "ArrowDown") {
        event.preventDefault();
        event.stopPropagation();
        setActiveIndex((current) => (current + 1) % options.length);
        return;
      }
      if (event.key === "ArrowUp") {
        event.preventDefault();
        event.stopPropagation();
        setActiveIndex((current) => (current - 1 + options.length) % options.length);
        return;
      }
      if (event.key === "Enter") {
        event.preventDefault();
        event.stopPropagation();
        const chosen = options[activeIndex];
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
  }, [open, options, activeIndex, onChange, onClose]);

  return (
    <div className="relative inline-flex items-center" ref={containerRef}>
      <button
        type="button"
        className={
          open
            ? "inline-flex items-center gap-1.5 rounded-chip border border-primary/40 bg-elevated px-2 py-1 text-[12px] text-foreground transition-colors disabled:opacity-50"
            : "inline-flex items-center gap-1.5 rounded-chip border border-border bg-elevated/80 px-2 py-1 text-[12px] text-muted-foreground transition-colors hover:border-border-strong hover:text-foreground disabled:opacity-50"
        }
        aria-haspopup="listbox"
        aria-expanded={open}
        aria-label={ariaLabel ?? t("filterDropdown.aria")}
        disabled={disabled}
        onClick={onToggle}
      >
        <ListFilter size={13} className="shrink-0 opacity-75" aria-hidden="true" />
        <span className="truncate">{currentOption?.label ?? ""}</span>
        <span
          className="rounded border border-border bg-sunken px-1 font-mono text-[10px] text-faint-foreground"
          aria-hidden="true"
        >
          {shortcutLabel}
        </span>
        <ChevronDown size={13} className="shrink-0 opacity-75" aria-hidden="true" />
      </button>
      {open ? (
        <ul
          className="absolute right-0 top-full z-40 mt-1.5 min-w-[176px] rounded-[10px] border border-border-strong bg-background/95 p-1 shadow-xl backdrop-blur-md"
          role="listbox"
          aria-label={ariaLabel ?? t("filterDropdown.aria")}
        >
          {options.map((option, index) => {
            const selected = option.value === value;
            const active = index === activeIndex;
            return (
              <li key={option.value} role="none">
                <button
                  type="button"
                  role="option"
                  aria-selected={selected}
                  className={[
                    "flex w-full items-center justify-between gap-2 rounded-chip px-2 py-1.5 text-left text-[12px] transition-colors",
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
                  <span className="truncate">{option.label}</span>
                  {selected ? (
                    <Check size={13} className="shrink-0 text-primary" aria-hidden="true" />
                  ) : null}
                </button>
              </li>
            );
          })}
        </ul>
      ) : null}
    </div>
  );
}
