import type { RefObject } from "react";

interface SearchBarProps {
  value: string;
  placeholder: string;
  inputRef: RefObject<HTMLInputElement | null>;
  /** Shown when the plugin view has a navigation stack. */
  crumb?: string | null;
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
  onChange,
  onCompositionStart,
  onCompositionEnd,
  onCrumb,
}: SearchBarProps) {
  return (
    <div className="search">
      <span className="search-glyph" aria-hidden="true">
        ⌕
      </span>
      <input
        ref={inputRef}
        autoFocus
        value={value}
        placeholder={placeholder}
        onChange={(event) => onChange(event.target.value)}
        onCompositionStart={onCompositionStart}
        onCompositionEnd={onCompositionEnd}
        spellCheck={false}
        autoComplete="off"
        aria-label="搜索"
      />
      {crumb ? (
        <button type="button" className="crumb" onClick={onCrumb}>
          {crumb}
        </button>
      ) : null}
    </div>
  );
}
