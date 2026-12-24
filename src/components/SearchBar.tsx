import type { ReactNode, RefObject } from "react";
import flickdashMark from "../assets/flickdash-mark.svg";
import { faviconUrlFor } from "../lib/favicon";
import { useI18n } from "../i18n/i18n";

interface SearchBarProps {
  value: string;
  placeholder: string;
  inputRef: RefObject<HTMLInputElement | null>;
  /** Shown when the plugin view has a navigation stack. */
  crumb?: string | null;
  /** Optional right-side control such as a view-level FilterDropdown (`⌘P`). */
  accessory?: ReactNode;
  /** Optional inline parameter input when a parameterized quick link is active. */
  quickLinkParam?: {
    label: string;
    url?: string;
    value: string;
    placeholder: string;
    inputRef: RefObject<HTMLInputElement | null>;
    onChange: (value: string) => void;
  } | null;
  onChange: (value: string) => void;
  onCompositionStart: () => void;
  onCompositionEnd: () => void;
  onCrumb: () => void;
}

/**
 * The search field of the panel.
 *
 * The view only reports what happened. The controller decides what the query
 * means.
 */
export function SearchBar({
  value,
  placeholder,
  inputRef,
  crumb,
  accessory,
  quickLinkParam,
  onChange,
  onCompositionStart,
  onCompositionEnd,
  onCrumb,
}: SearchBarProps) {
  const { t } = useI18n();
  const fav = quickLinkParam?.url ? faviconUrlFor(quickLinkParam.url) : null;
  return (
    <div className="flex h-[60px] items-center gap-3.5 border-b border-border px-[18px]">
      <img
        className="h-[26px] w-[26px] shrink-0 select-none rounded-[7px] shadow-[0_3px_10px_rgba(79,70,229,0.24)]"
        src={flickdashMark}
        alt=""
        aria-hidden="true"
      />
      <input
        ref={inputRef}
        autoFocus
        value={value}
        placeholder={quickLinkParam ? "" : placeholder}
        size={quickLinkParam ? Math.max(1, value.length) : undefined}
        hidden={Boolean(quickLinkParam && value.length === 0)}
        className={
          quickLinkParam
            ? "min-w-0 shrink-0 bg-transparent text-[19px] font-normal tracking-[-0.02em] text-foreground placeholder:text-faint-foreground focus:outline-none"
            : "min-w-0 flex-1 bg-transparent text-[19px] font-normal tracking-[-0.02em] text-foreground placeholder:text-faint-foreground focus:outline-none"
        }
        onChange={(event) => onChange(event.target.value)}
        onCompositionStart={onCompositionStart}
        onCompositionEnd={onCompositionEnd}
        spellCheck={false}
        autoComplete="off"
        aria-label={t("search.ariaLabel")}
      />
      {quickLinkParam ? (
        <div className="flex min-w-0 flex-1 items-center gap-2">
          {fav ? (
            <img className="h-4 w-4 shrink-0 rounded-sm" src={fav.url} alt="" />
          ) : (
            <span className="shrink-0 rounded-[6px] border border-border bg-elevated px-2 py-0.5 text-[11px] font-medium text-foreground">
              {quickLinkParam.label}
            </span>
          )}
          <input
            ref={quickLinkParam.inputRef}
            autoFocus
            value={quickLinkParam.value}
            placeholder={quickLinkParam.placeholder}
            className="min-w-0 flex-1 bg-transparent text-[18px] tracking-[-0.015em] text-foreground placeholder:text-faint-foreground focus:outline-none"
            onChange={(event) => quickLinkParam.onChange(event.target.value)}
            onCompositionStart={onCompositionStart}
            onCompositionEnd={onCompositionEnd}
            spellCheck={false}
            autoComplete="off"
            aria-label={t("quicklink.paramAria")}
          />
        </div>
      ) : null}
      {crumb ? (
        <button
          type="button"
          className="shrink-0 rounded-[7px] border border-border bg-elevated px-2.5 py-1 text-[11.5px] font-medium text-muted-foreground transition-colors hover:border-border-strong hover:text-foreground"
          onClick={onCrumb}
        >
          {crumb}
        </button>
      ) : null}
      {accessory ?? null}
    </div>
  );
}
