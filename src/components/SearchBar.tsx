import type { ReactNode, RefObject } from "react";
import { ChevronLeft } from "lucide-react";
import { Artwork } from "./icons/Artwork";
import { normalizeHost } from "../lib/favicon";
import { useFavicon } from "../hooks/useFavicon";
import { useI18n } from "../i18n/i18n";

interface SearchBarProps {
  value: string;
  placeholder: string;
  activeResult?: number;
  activeList?: { id: string; optionId: string };
  inputRef: RefObject<HTMLInputElement | null>;
  /** Accessible back label shown when inside a subview, plugin view, or quick link parameter. */
  crumb?: string | null;
  /** Optional right-side control such as a view-level FilterDropdown (`⌘P`). */
  accessory?: ReactNode;
  /** Optional inline parameter input following the selected or active parameterized quick link. */
  quickLinkParam?: {
    label: string;
    url?: string;
    value: string;
    placeholder: string;
    active: boolean;
    inputRef: RefObject<HTMLInputElement | null>;
    onChange: (value: string) => void;
    onActivate: () => void;
    onDeactivate: () => void;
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
  inputRef, activeResult, activeList,
  crumb,
  accessory,
  quickLinkParam,
  onChange,
  onCompositionStart,
  onCompositionEnd,
  onCrumb,
}: SearchBarProps) {
  const { t } = useI18n();
  const activeOption = activeList ?? (activeResult === undefined ? undefined : {
    id: "home-results", optionId: `home-row-${activeResult}`,
  });
  const fav = useFavicon(quickLinkParam?.url ? normalizeHost(quickLinkParam.url) : null);
  return (
    <div className="flex h-[52px] shrink-0 items-center gap-2.5 px-4">
      {crumb ? (
        <button
          type="button"
          className="-ml-1.5 inline-flex h-[28px] w-[28px] shrink-0 cursor-pointer items-center justify-center rounded-full bg-transparent text-foreground/65 transition-colors hover:bg-accent/70 hover:text-foreground active:bg-accent focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-primary/40"
          onClick={onCrumb}
          aria-label={crumb}
          title={crumb}
        >
          <ChevronLeft size={20} strokeWidth={1.9} className="shrink-0 -translate-x-[0.5px]" aria-hidden="true" />
        </button>
      ) : (
        <Artwork name="about" brandPlacement="search" size={28} className="-mx-0.5 select-none" />
      )}
      <span
        className={
          quickLinkParam
            ? "relative inline-flex max-w-[44%] shrink-0 items-center"
            : "relative flex min-w-0 flex-1 items-center"
        }
      >
        {quickLinkParam ? (
          <span
            aria-hidden="true"
            className="invisible block max-w-full overflow-hidden whitespace-pre pr-0.5 text-[17.5px] font-normal tracking-[-0.02em]"
          >
            {value || quickLinkParam.label || " "}
          </span>
        ) : null}
        <input
          ref={inputRef}
          role={activeOption ? "combobox" : undefined}
          aria-expanded={activeOption ? true : undefined}
          aria-controls={activeOption?.id}
          aria-activedescendant={activeOption?.optionId}
          autoFocus
          value={value}
          placeholder={quickLinkParam ? quickLinkParam.label : placeholder}
          className={
            quickLinkParam
              ? "absolute inset-0 h-full w-full bg-transparent text-[17.5px] font-normal tracking-[-0.02em] text-foreground caret-primary placeholder:text-placeholder focus:outline-none"
              : "w-full min-w-0 bg-transparent text-[17.5px] font-normal tracking-[-0.02em] text-foreground caret-primary placeholder:text-placeholder focus:outline-none"
          }
          onFocus={() => {
            if (quickLinkParam?.active) quickLinkParam.onDeactivate();
          }}
          onChange={(event) => onChange(event.target.value)}
          onCompositionStart={onCompositionStart}
          onCompositionEnd={onCompositionEnd}
          spellCheck={false}
          autoComplete="off"
          aria-label={t("search.ariaLabel")}
        />
      </span>
      {quickLinkParam ? (
        <div className="flex min-w-0 flex-1 items-center gap-2">
          {fav ? (
            <img
              className="h-[22px] w-[22px] shrink-0 select-none rounded-[5px] object-contain"
              src={fav}
              alt=""
              aria-hidden="true"
            />
          ) : (
            <Artwork name="quicklinks" size={22} />
          )}
          <div
            data-no-drag
            className="relative inline-flex h-7 min-w-[128px] items-center overflow-hidden rounded-lg border border-transparent bg-foreground/[0.06] px-2 text-[15px] font-normal tracking-[-0.01em] transition-colors hover:bg-foreground/[0.09] focus-within:border-border-strong focus-within:bg-foreground/[0.09] motion-reduce:transition-none"
            onMouseDown={(event) => {
              if (!quickLinkParam.active) {
                event.preventDefault();
                quickLinkParam.onActivate();
              }
            }}
          >
            {/* Size the field from its text in both focus states. The input handles horizontal scrolling. */}
            <span aria-hidden="true" className="invisible block whitespace-pre pr-1">
              {quickLinkParam.value || quickLinkParam.placeholder}
            </span>
            <input
              ref={quickLinkParam.inputRef}
              tabIndex={quickLinkParam.active ? 0 : -1}
              value={quickLinkParam.value}
              placeholder={quickLinkParam.placeholder}
              className="absolute inset-0 h-full w-full bg-transparent px-2 text-foreground caret-primary placeholder:text-placeholder focus:outline-none"
              onFocus={() => {
                if (!quickLinkParam.active) quickLinkParam.onActivate();
              }}
              onKeyDown={(event) => {
                if (
                  event.key === "Backspace" &&
                  quickLinkParam.value.length === 0 &&
                  !event.nativeEvent.isComposing
                ) {
                  event.preventDefault();
                  event.stopPropagation();
                  quickLinkParam.onDeactivate();
                }
              }}
              onChange={(event) => quickLinkParam.onChange(event.target.value)}
              onCompositionStart={onCompositionStart}
              onCompositionEnd={onCompositionEnd}
              spellCheck={false}
              autoComplete="off"
              aria-label={t("quicklink.paramAria")}
            />
          </div>
        </div>
      ) : null}
      {accessory ?? null}
    </div>
  );
}
