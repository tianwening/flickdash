import { t } from "../i18n/i18n";
import type { KeyboardEvent } from "react";
import type { Snippet } from "../types";

export const PREVIEW_MAX_CHARS = 64;
export const CURSOR_TOKEN = "{cursor}";
export const DATE_TOKEN = "{date}";
export const TIME_TOKEN = "{time}";
export const CLIPBOARD_TOKEN = "{clipboard}";
export const CLIPBOARD_DISABLED_FALLBACK = t("snippets.clipboardDisabledFallback");

export interface SnippetPreviewOptions {
  now?: Date;
  dateText?: string;
  timeText?: string;
  clipboardText?: string | null;
  clipboardEnabled?: boolean;
  clipboardDisabledFallback?: string;
}

export interface SnippetPreview {
  text: string;
  beforeCursor: string;
  afterCursor: string;
  cursor: number | null;
  codePointLength: number;
  placeholders: string[];
  disabledPlaceholders: string[];
  unknownPlaceholders: string[];
}

export interface SnippetRow {
  snippet: Snippet;
  preview: string;
  keywordBadge: string | null;
}

export type SnippetKeyAction =
  | { type: "select"; index: number }
  | { type: "expand"; index: number }
  | { type: "back" }
  | { type: "none" };

export interface SnippetsViewProps {
  snippets: Snippet[];
  query: string;
  selected: number;
  clipboardEnabled: boolean;
  disabled?: boolean;
  clipboardText?: string | null;
  busy?: boolean;
  error?: string | null;
  now?: Date;
  onSelect: (index: number) => void;
  onExpand: (snippet: Snippet, preview: SnippetPreview, index: number) => void;
  onCopy?: (snippet: Snippet, preview: SnippetPreview, index: number) => void;
  onBack: () => void;
}

const FLATTEN = /[\p{Cc}\p{Cf}\p{Zl}\p{Zp}]/gu;
const PLACEHOLDER_PATTERN = /\{([a-zA-Z0-9_]+)\}/g;

function stringField(value: unknown): string {
  return typeof value === "string" ? value : "";
}

function snippetKey(snippet: Snippet, index: number): string {
  const id = stringField(snippet?.id);
  if (id !== "") return id;
  return `snippet-row-${index}`;
}

function padTwo(value: number): string {
  return String(value).padStart(2, "0");
}

function formatDate(date: Date): string {
  return `${date.getFullYear()}-${padTwo(date.getMonth() + 1)}-${padTwo(date.getDate())}`;
}

function formatTime(date: Date): string {
  return `${padTwo(date.getHours())}:${padTwo(date.getMinutes())}`;
}

function pushUnique(list: string[], value: string): void {
  if (!list.includes(value)) list.push(value);
}

export function previewOf(text: string, maxChars: number): string {
  const source = stringField(text);
  const flat = source.replace(FLATTEN, " ").trim();
  const chars = Array.from(flat);
  const limit = Number.isFinite(maxChars) ? Math.trunc(maxChars) : 0;
  if (limit <= 0 || chars.length <= limit) return flat;
  return `${chars.slice(0, limit - 1).join("")}…`;
}

export function clampSelection(index: number, count: number): number {
  const total = Number.isFinite(count) ? Math.trunc(count) : 0;
  if (total <= 0) return 0;
  const raw = Number(index);
  if (Number.isNaN(raw) || raw <= 0) return 0;
  if (raw >= total) return total - 1;
  return Math.trunc(raw);
}

export function filterSnippets(snippets: Snippet[], query: string): Snippet[] {
  const all = Array.isArray(snippets)
    ? snippets.filter((entry) => entry !== null && entry !== undefined)
    : [];
  const needle = stringField(query).trim().toLowerCase();
  if (needle === "") return all;
  return all.filter((entry) => {
    const name = stringField(entry.name).toLowerCase();
    const keyword = stringField(entry.keyword).toLowerCase();
    const body = stringField(entry.body).toLowerCase();
    return name.includes(needle) || keyword.includes(needle) || body.includes(needle);
  });
}

export function snippetRows(snippets: Snippet[], query: string): SnippetRow[] {
  return filterSnippets(snippets, query).map((snippet) => {
    const keyword = stringField(snippet.keyword).trim();
    return {
      snippet,
      preview: previewOf(stringField(snippet.body), PREVIEW_MAX_CHARS),
      keywordBadge: keyword === "" ? null : keyword,
    };
  });
}

export function expandSnippetPreview(
  body: string,
  options: SnippetPreviewOptions = {},
): SnippetPreview {
  const source = stringField(body);
  const current = options.now instanceof Date ? options.now : new Date();
  const dateValue =
    typeof options.dateText === "string" ? options.dateText : formatDate(current);
  const timeValue =
    typeof options.timeText === "string" ? options.timeText : formatTime(current);
  const clipboardAllowed = options.clipboardEnabled === true;
  const clipboardFallback =
    typeof options.clipboardDisabledFallback === "string"
      ? options.clipboardDisabledFallback
      : CLIPBOARD_DISABLED_FALLBACK;
  const clipboardValue = clipboardAllowed
    ? stringField(options.clipboardText)
    : clipboardFallback;

  const placeholders: string[] = [];
  const disabledPlaceholders: string[] = [];
  const unknownPlaceholders: string[] = [];

  let cursor: number | null = null;
  let beforeCursor = "";
  let afterCursor = "";
  let lastIndex = 0;

  PLACEHOLDER_PATTERN.lastIndex = 0;
  for (const match of source.matchAll(PLACEHOLDER_PATTERN)) {
    const matchIndex = match.index ?? 0;
    const rawToken = match[0];
    const tokenName = match[1];
    const segment = source.slice(lastIndex, matchIndex);
    lastIndex = matchIndex + rawToken.length;

    if (cursor === null) {
      beforeCursor += segment;
    } else {
      afterCursor += segment;
    }

    if (tokenName === "cursor") {
      pushUnique(placeholders, tokenName);
      if (cursor === null) {
        cursor = Array.from(beforeCursor).length;
      }
      continue;
    }

    let replacement = rawToken;
    if (tokenName === "date") {
      pushUnique(placeholders, tokenName);
      replacement = dateValue;
    } else if (tokenName === "time") {
      pushUnique(placeholders, tokenName);
      replacement = timeValue;
    } else if (tokenName === "clipboard") {
      pushUnique(placeholders, tokenName);
      if (!clipboardAllowed) {
        pushUnique(disabledPlaceholders, tokenName);
      }
      replacement = clipboardValue;
    } else {
      pushUnique(unknownPlaceholders, tokenName);
    }

    if (cursor === null) {
      beforeCursor += replacement;
    } else {
      afterCursor += replacement;
    }
  }

  const tail = source.slice(lastIndex);
  if (cursor === null) {
    beforeCursor += tail;
  } else {
    afterCursor += tail;
  }

  const text = `${beforeCursor}${afterCursor}`;
  return {
    text,
    beforeCursor,
    afterCursor,
    cursor,
    codePointLength: Array.from(text).length,
    placeholders,
    disabledPlaceholders,
    unknownPlaceholders,
  };
}

export function resolveSnippetKeyAction(
  key: string,
  selected: number,
  count: number,
  disabled = false,
): SnippetKeyAction {
  if (key === "Escape") return { type: "back" };
  const total = Number.isFinite(count) ? Math.trunc(count) : 0;
  if (total <= 0) return { type: "none" };
  const current = clampSelection(selected, total);
  if (key === "ArrowDown") {
    return { type: "select", index: clampSelection(current + 1, total) };
  }
  if (key === "ArrowUp") {
    return { type: "select", index: clampSelection(current - 1, total) };
  }
  if (key === "Enter") {
    if (disabled) return { type: "none" };
    return { type: "expand", index: current };
  }
  return { type: "none" };
}

export function SnippetsView(props: SnippetsViewProps) {
  const {
    snippets,
    query,
    selected,
    clipboardEnabled,
    disabled = false,
    clipboardText = null,
    busy = false,
    error = null,
    now,
    onSelect,
    onExpand,
    onCopy,
    onBack,
  } = props;

  const blocked = disabled === true || busy === true;
  const rows = snippetRows(snippets, query);
  const active = clampSelection(selected, rows.length);
  const filtered = stringField(query).trim() !== "";
  const activeRow = rows.length > 0 ? rows[active] : null;
  const activePreview = activeRow
    ? expandSnippetPreview(activeRow.snippet.body, {
        now,
        clipboardText,
        clipboardEnabled,
      })
    : null;

  function triggerExpand(row: SnippetRow, index: number): void {
    if (blocked) return;
    const preview = expandSnippetPreview(row.snippet.body, {
      now,
      clipboardText,
      clipboardEnabled,
    });
    onExpand(row.snippet, preview, index);
  }

  function triggerCopy(row: SnippetRow, index: number): void {
    if (blocked || clipboardEnabled !== true || !onCopy) return;
    const preview = expandSnippetPreview(row.snippet.body, {
      now,
      clipboardText,
      clipboardEnabled,
    });
    onCopy(row.snippet, preview, index);
  }

  function handleKeyDown(event: KeyboardEvent<HTMLElement>): void {
    const action = resolveSnippetKeyAction(event.key, active, rows.length, blocked);
    if (action.type === "none") return;
    event.preventDefault();
    if (action.type === "back") {
      onBack();
      return;
    }
    if (action.type === "select") {
      onSelect(action.index);
      return;
    }
    const targetRow = rows[action.index];
    if (targetRow) {
      triggerExpand(targetRow, action.index);
    }
  }

  return (
    <section
      className="clip-history"
      aria-busy={busy === true}
      aria-disabled={disabled === true}
      tabIndex={-1}
      onKeyDown={handleKeyDown}
    >
      <div className="flex items-center gap-2 py-1">
        <span className="text-[12px] text-muted-foreground">
          {t("snippets.count", { count: rows.length })}
          {filtered ? t("clipboard.filteredSuffix") : ""}
        </span>
        <Button variant="ghost" size="xs" type="button" onClick={onBack}>
          {t("common.back")}
        </Button>
      </div>

      {clipboardEnabled !== true ? (
        <p className="text-[12px] text-muted-foreground" role="status">
          {t("snippets.clipboardDisabledNotice")}
        </p>
      ) : null}

      {disabled === true ? (
        <p className="text-[12px] text-muted-foreground" role="status">
          {t("snippets.disabledNotice")}
        </p>
      ) : null}

      {error ? (
        <p className="rounded-control border border-destructive/30 bg-destructive/10 px-3 py-2 text-[12px] text-destructive" role="alert">
          {error}
        </p>
      ) : null}

      {rows.length === 0 ? (
        <div className="empty">
          <div className="empty-title">
            {filtered ? t("snippets.emptyFiltered") : t("snippets.empty")}
          </div>
          <div className="empty-hint">
            {filtered
              ? t("clipboard.emptyFilteredHint")
              : t("snippets.emptyHint")}
          </div>
        </div>
      ) : (
        <div className="grid min-h-[260px] flex-1 grid-cols-1 gap-3 px-1 py-1 sm:grid-cols-[minmax(0,0.95fr)_minmax(0,1.05fr)]">
          <ul
            className={
              busy === true
                ? "results stale min-w-0 overflow-y-auto pr-1"
                : "results min-w-0 overflow-y-auto pr-1"
            }
            role="listbox"
            aria-label={t("snippets.listAria")}
          >
            {rows.map((row, index) => {
              const isSelected = index === active;
              const title = stringField(row.snippet.name).trim() || t("snippets.untitled");
              return (
                <li
                  key={snippetKey(row.snippet, index)}
                  className={isSelected ? "row selected" : "row"}
                  data-index={index}
                  role="option"
                  aria-selected={isSelected}
                  onMouseEnter={() => onSelect(index)}
                  onClick={() => triggerExpand(row, index)}
                >
                  <span className="row-icon" aria-hidden="true">
                    ✂
                  </span>
                  <div className="row-main">
                    <span className="row-title">{title}</span>
                    <span className="row-subtitle">
                      {row.preview === "" ? t("snippets.emptyBody") : row.preview}
                    </span>
                  </div>
                  {row.keywordBadge ? (
                    <span className="shrink-0 rounded-[5px] border border-border bg-sunken px-1.5 py-0.5 font-mono text-[10.5px] text-muted-foreground">
                      {row.keywordBadge}
                    </span>
                  ) : null}
                </li>
              );
            })}
          </ul>

          {activeRow && activePreview ? (
            <aside
              className="flex min-w-0 flex-col justify-between gap-3 overflow-y-auto rounded-[11px] border border-border bg-elevated p-4"
              aria-label={t("snippets.previewAria")}
            >
              <div className="space-y-3">
                <div className="flex items-center justify-between gap-2 border-b border-border pb-2.5">
                  <div className="truncate text-[14px] font-semibold text-foreground">
                    {t("snippets.previewHeading", {
                      title: stringField(activeRow.snippet.name).trim() || t("snippets.untitled"),
                    })}
                  </div>
                  {activeRow.keywordBadge ? (
                    <span className="shrink-0 rounded-[5px] border border-border bg-sunken px-1.5 py-0.5 font-mono text-[11px] text-muted-foreground">
                      {activeRow.keywordBadge}
                    </span>
                  ) : null}
                </div>
                <pre className="m-0 max-h-[180px] overflow-y-auto whitespace-pre-wrap break-words rounded-[8px] border border-border bg-sunken p-3 font-mono text-[12px] leading-relaxed text-foreground">
                  {activePreview.beforeCursor}
                  {activePreview.cursor !== null ? (
                    <span className="snippet-cursor" aria-label={t("snippets.cursorAria")}>
                      |
                    </span>
                  ) : null}
                  {activePreview.afterCursor}
                </pre>
              </div>

              <div className="space-y-2.5 border-t border-border pt-2.5">
                <div className="text-[11.5px] text-muted-foreground">
                  {activePreview.cursor !== null
                    ? t("snippets.cursorInfo", {
                        cursor: activePreview.cursor,
                        length: activePreview.codePointLength,
                      })
                    : t("snippets.lengthInfo", {
                        length: activePreview.codePointLength,
                        cursor: "{cursor}",
                      })}
                  {activePreview.disabledPlaceholders.length > 0
                    ? t("snippets.containsDisabledClipboard")
                    : ""}
                </div>
                <div className="flex items-center gap-2">
                  <Button
                    variant="default"
                    size="sm"
                    type="button"
                    disabled={blocked}
                    onClick={() => triggerExpand(activeRow, active)}
                  >
                    {t("snippets.expand")}
                  </Button>
                  {onCopy ? (
                    <Button
                      variant="secondary"
                      size="sm"
                      type="button"
                      disabled={blocked || clipboardEnabled !== true}
                      onClick={() => triggerCopy(activeRow, active)}
                    >
                      {t("snippets.copy")}
                    </Button>
                  ) : null}
                </div>
              </div>
            </aside>
          ) : null}
        </div>
      )}
    </section>
  );
}
import { Button } from "./ui/button";
