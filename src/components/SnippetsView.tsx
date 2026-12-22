import type { KeyboardEvent } from "react";
import type { Snippet } from "../types";

export const PREVIEW_MAX_CHARS = 64;
export const CURSOR_TOKEN = "{cursor}";
export const DATE_TOKEN = "{date}";
export const TIME_TOKEN = "{time}";
export const CLIPBOARD_TOKEN = "{clipboard}";
export const CLIPBOARD_DISABLED_FALLBACK = "[剪贴板已停用]";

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
      <div className="settings-row">
        <span className="settings-hint">
          共 {rows.length} 条文本片段{filtered ? "（已筛选）" : ""}
        </span>
        <button className="button ghost" type="button" onClick={onBack}>
          返回
        </button>
      </div>

      {clipboardEnabled !== true ? (
        <p className="settings-hint" role="status">
          剪贴板已禁用：当前不会读取或写入系统剪贴板，仅提供预览与展开。
        </p>
      ) : null}

      {disabled === true ? (
        <p className="settings-hint" role="status">
          文本片段操作已禁用，仅可浏览与预览。
        </p>
      ) : null}

      {error ? (
        <p className="settings-error" role="alert">
          {error}
        </p>
      ) : null}

      {rows.length === 0 ? (
        <div className="empty">
          <div className="empty-title">
            {filtered ? "没有匹配的文本片段" : "暂无文本片段"}
          </div>
          <div className="empty-hint">
            {filtered
              ? "换个关键词，或按 Esc 返回启动器"
              : "添加片段后在此搜索、预览占位符并展开"}
          </div>
        </div>
      ) : (
        <>
          <ul
            className={busy === true ? "results stale" : "results"}
            role="listbox"
            aria-label="文本片段"
          >
            {rows.map((row, index) => {
              const isSelected = index === active;
              const title = stringField(row.snippet.name).trim() || "未命名片段";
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
                      {row.preview === "" ? "（空片段）" : row.preview}
                    </span>
                  </div>
                  {row.keywordBadge ? (
                    <span className="row-kind">{row.keywordBadge}</span>
                  ) : null}
                  <span className="row-action">
                    <button
                      className="button ghost"
                      type="button"
                      disabled={blocked}
                      onClick={(event) => {
                        event.stopPropagation();
                        triggerExpand(row, index);
                      }}
                    >
                      展开
                    </button>
                    {onCopy ? (
                      <button
                        className="button ghost"
                        type="button"
                        disabled={blocked || clipboardEnabled !== true}
                        onClick={(event) => {
                          event.stopPropagation();
                          triggerCopy(row, index);
                        }}
                      >
                        复制
                      </button>
                    ) : null}
                  </span>
                </li>
              );
            })}
          </ul>

          {activeRow && activePreview ? (
            <div className="empty" aria-label="占位符预览">
              <div className="empty-title">
                预览 · {stringField(activeRow.snippet.name).trim() || "未命名片段"}
              </div>
              <div className="empty-hint">
                {activePreview.beforeCursor}
                {activePreview.cursor !== null ? (
                  <span className="snippet-cursor" aria-label="光标位置">
                    |
                  </span>
                ) : null}
                {activePreview.afterCursor}
              </div>
              <div className="settings-hint">
                {activePreview.cursor !== null
                  ? `光标位置：${activePreview.cursor} / ${activePreview.codePointLength} 字符`
                  : `总长度：${activePreview.codePointLength} 字符（无 {cursor}）`}
                {activePreview.disabledPlaceholders.length > 0
                  ? " · 含已停用的剪贴板占位符"
                  : ""}
              </div>
            </div>
          ) : null}
        </>
      )}
    </section>
  );
}
