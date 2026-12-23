import { t } from "../i18n";
import type { Clip } from "../types";

/**
 * The clipboard history view of the launcher.
 *
 * The component is a pure function of its props: the query lives in the
 * launcher input, the entries come from the `clip_history` command and the
 * keyboard is handled by `useLauncher`. Nothing here touches the system
 * clipboard, writes a log line or puts clipboard content into an attribute, a
 * URL or a search history entry — content is only ever rendered as text.
 */

/** How many code points a row preview keeps before it is cut with "…". */
export const PREVIEW_MAX_CHARS = 64;

/** The badge a pinned row carries. `null` for a row that is not pinned. */
export const PINNED_BADGE = t("clipboard.pinnedBadge");

export type ClipboardContentType = "text" | "link" | "code" | "color" | "image";
export type ClipboardTypeFilter = "all" | ClipboardContentType;

export const CONTENT_TYPE_LABELS: Record<ClipboardTypeFilter, string> = {
  all: t("clipboard.filter.all"),
  text: t("clipboard.filter.text"),
  link: t("clipboard.filter.link"),
  code: t("clipboard.filter.code"),
  color: t("clipboard.filter.color"),
  image: t("clipboard.filter.image"),
};

export interface ClipRow {
  clip: Clip;
  preview: string;
  pinned: boolean;
  contentType: ClipboardContentType;
  badge: string | null;
}

export interface ClipboardHistoryProps {
  /** The entries the launcher fetched with `clip_history({ op: "list" })`. */
  clips: Clip[];
  /** Driven by the launcher input; the component keeps no query of its own. */
  query: string;
  selected: number;
  /** `state.simulated_clipboard`. Without it only the disabled notice shows. */
  memoryOnly: boolean;
  busy: boolean;
  error: string | null;
  onSelect: (index: number) => void;
  /** Enter: restore the entry to the in-memory clipboard. */
  onRun: (clip: Clip, index: number) => void;
  /** ⌘P or the row button. */
  onTogglePin: (clip: Clip) => void;
  /** ⌘⌫ or the row button. */
  onRemove: (clip: Clip) => void;
  onClearUnpinned: () => void;
  /** Optional active type filter tab. Defaults to `"all"`. */
  typeFilter?: ClipboardTypeFilter;
  /** Optional callback to switch type filter tabs. */
  onTypeFilterChange?: (filter: ClipboardTypeFilter) => void;
  /** Optional callback to clear all entries, including pinned ones. */
  onClearAll?: () => void;
}

/** Entries can arrive without text (an image placeholder in core). */
function textOf(clip: Clip | null | undefined): string {
  if (!clip || typeof clip !== "object") return "";
  return typeof clip.text === "string" ? clip.text : "";
}

function idOf(clip: Clip | null | undefined): string {
  if (!clip || typeof clip !== "object") return "";
  return typeof clip.id === "string" ? clip.id : "";
}

function isPinned(clip: Clip): boolean {
  return clip?.pinned === true;
}

const HEX_COLOR = /^#(?:[0-9a-f]{3}|[0-9a-f]{4}|[0-9a-f]{6}|[0-9a-f]{8})$/i;
const FUNC_COLOR = /^(?:rgb|rgba|hsl|hsla)\(.+\)$/i;
const CODE_MARKERS = [
  "fn ",
  "pub fn ",
  "let ",
  "const ",
  "function ",
  "class ",
  "import ",
  "export ",
  "def ",
  "return ",
  "SELECT ",
  "FROM ",
  "=>",
  "::",
  "->",
];

/** Classifies clipboard text into link, color, code, or plain text. */
export function classifyClipText(text: string): Exclude<ClipboardContentType, "image"> {
  const trimmed = (typeof text === "string" ? text : "").trim();
  if (trimmed === "") return "text";
  if (!/\s/.test(trimmed) && /^https?:\/\//i.test(trimmed)) return "link";
  if (HEX_COLOR.test(trimmed) || FUNC_COLOR.test(trimmed)) return "color";
  const hasMultiline = trimmed.includes("\n");
  const hasMarker = CODE_MARKERS.some((marker) => trimmed.includes(marker));
  const hasBraces = trimmed.includes("{") && trimmed.includes("}");
  const hasSemicolon = hasMultiline && trimmed.split("\n").some((line) => line.trimEnd().endsWith(";"));
  if (hasMarker || (hasMultiline && hasBraces) || hasSemicolon) return "code";
  return "text";
}

/** Returns the logical content category of a clipboard entry. */
export function contentTypeOf(clip: Clip): ClipboardContentType {
  const extra = clip as { kind?: unknown };
  if (extra?.kind === "image") return "image";
  return classifyClipText(textOf(clip));
}

/**
 * The label of an entry that carries no text.
 *
 * Core stores an image as a placeholder: a size and a fingerprint, no bytes.
 * The extra fields are read through a widening cast, so the view works with
 * both the three-field shape it was specified with and the full backend
 * entry. Without a kind the entry is simply reported as text-less.
 */
function placeholderLabel(clip: Clip): string {
  const extra = clip as { kind?: unknown; byteSize?: unknown; byte_size?: unknown };
  const size = Number(extra.byteSize ?? extra.byte_size ?? NaN);
  if (extra.kind !== "image") return t("clipboard.noText");
  return Number.isFinite(size) && size > 0
    ? t("clipboard.imageSize", { size })
    : t("clipboard.imagePlaceholder");
}

/** Characters that would break the single-line row or stay invisible. */
const FLATTEN = /[\p{Cc}\p{Cf}\p{Zl}\p{Zp}]/gu;

/**
 * One single-line preview of a clipboard entry.
 *
 * Newlines, tabs and other control or format characters become spaces so a row
 * can never grow taller or hide content, and the result is cut to `maxChars`
 * code points with a trailing ellipsis. A `maxChars` of zero (or anything that
 * is not a usable number) means "do not cut", which keeps the helper available
 * for a full-text view later on. Surrogate pairs are never split.
 */
export function previewOf(text: string, maxChars: number): string {
  const source = typeof text === "string" ? text : "";
  const flat = source.replace(FLATTEN, " ").trim();
  const chars = Array.from(flat);
  const limit = Number.isFinite(maxChars) ? Math.trunc(maxChars as number) : 0;
  if (limit <= 0 || chars.length <= limit) return flat;
  return `${chars.slice(0, limit - 1).join("")}…`;
}

/**
 * The identity used to drop a duplicate row.
 *
 * Core derives the id from the content hash, so equal content already shares
 * one id and repeated copies move to the top instead of being stored twice.
 * The text is used as the key as well: two rows that show the same content are
 * one row for the user, even if a caller ever handed over two ids. Entries
 * without text fall back to the id, so two different images are never merged.
 */
function contentKey(clip: Clip): string {
  const text = textOf(clip);
  return text === "" ? `id:${idOf(clip)}` : `text:${text}`;
}

/**
 * The entries with duplicates removed, keeping the position of the first one.
 *
 * Should a caller ever hand over the same content twice, the pinned copy is
 * the one that stays: the user's explicit "keep this" must not be hidden by an
 * unpinned twin of the same text.
 */
function withoutDuplicates(clips: Clip[]): Clip[] {
  const positionOf = new Map<string, number>();
  const rows: Clip[] = [];
  for (const clip of clips) {
    const key = contentKey(clip);
    const position = positionOf.get(key);
    if (position === undefined) {
      positionOf.set(key, rows.length);
      rows.push(clip);
      continue;
    }
    if (isPinned(clip) && !isPinned(rows[position])) rows[position] = clip;
  }
  return rows;
}

/**
 * The entries that match a query, in display order.
 *
 * Matching is a case-insensitive substring test against both the full text and
 * the preview, so a hit behind the cut is still found. An empty query returns
 * everything; a non-empty one is used exactly as typed, because a space can be
 * part of the content the user is looking for.
 *
 * Pinned entries come first, and inside both groups the order core sent is
 * kept: core already sorts by pinned and last use, so re-sorting here would
 * only fight the backend. The partition is stable, never a re-order.
 */
export function filterClips(
  clips: Clip[],
  query: string,
  typeFilter: ClipboardTypeFilter = "all",
): Clip[] {
  const all = Array.isArray(clips)
    ? clips.filter((clip) => clip !== null && clip !== undefined)
    : [];
  const unique = withoutDuplicates(all);
  const byType =
    typeFilter === "all" ? unique : unique.filter((clip) => contentTypeOf(clip) === typeFilter);
  const needle = (typeof query === "string" ? query : "").toLowerCase();
  const matched =
    needle === ""
      ? byType
      : byType.filter((clip) => {
          const text = textOf(clip).toLowerCase();
          if (text.includes(needle)) return true;
          return previewOf(textOf(clip), PREVIEW_MAX_CHARS).toLowerCase().includes(needle);
        });
  const pinned: Clip[] = [];
  const rest: Clip[] = [];
  for (const clip of matched) (isPinned(clip) ? pinned : rest).push(clip);
  return [...pinned, ...rest];
}

/** The rows to render: the filtered entries plus their preview and badge. */
export function clipRows(
  clips: Clip[],
  query: string,
  typeFilter: ClipboardTypeFilter = "all",
): ClipRow[] {
  return filterClips(clips, query, typeFilter).map((clip) => {
    const pinned = isPinned(clip);
    return {
      clip,
      preview: previewOf(textOf(clip), PREVIEW_MAX_CHARS),
      pinned,
      contentType: contentTypeOf(clip),
      badge: pinned ? PINNED_BADGE : null,
    };
  });
}

/**
 * The row index that is safe to highlight.
 *
 * Removing an entry shrinks the list under the launcher's selection, so an
 * index that points past the end is pulled back to the last row instead of
 * leaving nothing selected. A negative or unusable index selects the first
 * row, and an empty list always selects row zero.
 */
export function clampSelection(index: number, count: number): number {
  const total = Number.isFinite(count) ? Math.trunc(count as number) : 0;
  if (total <= 0) return 0;
  const raw = Number(index);
  if (Number.isNaN(raw) || raw <= 0) return 0;
  // Covers Infinity as well as any index past the end of the list.
  if (raw >= total) return total - 1;
  return Math.trunc(raw);
}

/** One row of the list, with the pointer actions next to it. */
function ClipHistoryRow(props: {
  row: ClipRow;
  index: number;
  selected: boolean;
  busy: boolean;
  onSelect: (index: number) => void;
  onRun: (clip: Clip, index: number) => void;
  onTogglePin: (clip: Clip) => void;
  onRemove: (clip: Clip) => void;
}) {
  const { row, index, selected, busy, onSelect, onRun, onTogglePin, onRemove } = props;
  return (
    <li
      className={selected ? "row selected" : "row"}
      data-index={index}
      role="option"
      aria-selected={selected}
      onMouseEnter={() => onSelect(index)}
      onClick={() => onRun(row.clip, index)}
    >
      <span className="row-icon" aria-hidden="true">
        {row.pinned ? "📌" : "❐"}
      </span>
      <div className="row-main">
        <span className="row-title">
          {row.preview === "" ? placeholderLabel(row.clip) : row.preview}
        </span>
        {selected ? <span className="row-subtitle">{t("clipboard.rowHint")}</span> : null}
      </div>
      {row.badge ? <span className="row-kind">{row.badge}</span> : null}
      <span className="row-action">
        <button
          className="button ghost"
          type="button"
          disabled={busy}
          aria-label={t("clipboard.restoreAria")}
          onClick={(event) => {
            event.stopPropagation();
            onRun(row.clip, index);
          }}
        >
          {t("clipboard.restore")}
        </button>
        <button
          className="button ghost"
          type="button"
          disabled={busy}
          onClick={(event) => {
            event.stopPropagation();
            onTogglePin(row.clip);
          }}
        >
          {row.pinned ? t("clipboard.unpin") : t("clipboard.pin")}
        </button>
        <button
          className="button ghost"
          type="button"
          disabled={busy}
          onClick={(event) => {
            event.stopPropagation();
            onRemove(row.clip);
          }}
        >
          {t("clipboard.remove")}
        </button>
      </span>
    </li>
  );
}

/**
 * The clipboard history panel.
 *
 * Rows carry `data-index` so the launcher can scroll the selected one into
 * view, exactly like `ResultList`. Keyboard handling stays in `useLauncher`;
 * the buttons here are the pointer path to the same callbacks.
 */
export function ClipboardHistory(props: ClipboardHistoryProps) {
  const {
    clips,
    query,
    selected,
    memoryOnly,
    busy,
    error,
    onSelect,
    onRun,
    onTogglePin,
    onRemove,
    onClearUnpinned,
    typeFilter = "all",
    onTypeFilterChange,
    onClearAll,
  } = props;
  const running = busy === true;

  if (memoryOnly !== true) {
    return (
      <section className="clip-history" aria-busy={false}>
        <div className="empty">
          <div className="empty-title">{t("clipboard.disabledTitle")}</div>
          <div className="empty-hint">{t("clipboard.disabledHint")}</div>
        </div>
      </section>
    );
  }

  const rows = clipRows(clips, query, typeFilter);
  const active = clampSelection(selected, rows.length);
  const filtered = (typeof query === "string" && query !== "") || typeFilter !== "all";
  const unpinned = (Array.isArray(clips) ? clips : []).filter((clip) => !isPinned(clip)).length;
  const totalCount = Array.isArray(clips) ? clips.length : 0;

  return (
    <section className="clip-history" aria-busy={running}>
      {onTypeFilterChange ? (
        <div className="settings-row" role="tablist" aria-label={t("clipboard.filterAria")}>
          {(["all", "text", "link", "code", "color", "image"] as ClipboardTypeFilter[]).map(
            (tab) => (
              <button
                key={tab}
                className={typeFilter === tab ? "button primary" : "button ghost"}
                type="button"
                role="tab"
                aria-selected={typeFilter === tab}
                disabled={running}
                onClick={() => onTypeFilterChange(tab)}
              >
                {CONTENT_TYPE_LABELS[tab]}
              </button>
            ),
          )}
        </div>
      ) : null}
      <div className="settings-row">
        <span className="settings-hint">
          {t("clipboard.count", { count: rows.length })}
          {filtered ? t("clipboard.filteredSuffix") : ""}
        </span>
        <span>
          <button
            className="button"
            type="button"
            disabled={running || unpinned === 0}
            onClick={onClearUnpinned}
          >
            {t("clipboard.clearUnpinned")}
          </button>
          {onClearAll ? (
            <button
              className="button ghost"
              type="button"
              disabled={running || totalCount === 0}
              onClick={onClearAll}
            >
              {t("clipboard.clearAll")}
            </button>
          ) : null}
        </span>
      </div>

      {error ? (
        <p className="settings-error" role="alert">
          {error}
        </p>
      ) : null}

      {rows.length === 0 ? (
        <div className="empty">
          <div className="empty-title">
            {filtered ? t("clipboard.emptyFiltered") : t("clipboard.empty")}
          </div>
          <div className="empty-hint">
            {filtered
              ? t("clipboard.emptyFilteredHint")
              : t("clipboard.emptyHint")}
          </div>
        </div>
      ) : (
        <ul
          className={running ? "results stale" : "results"}
          role="listbox"
          aria-label={t("clipboard.listAria")}
        >
          {rows.map((row, index) => (
            <ClipHistoryRow
              key={idOf(row.clip) === "" ? `row-${index}` : idOf(row.clip)}
              row={row}
              index={index}
              selected={index === active}
              busy={running}
              onSelect={onSelect}
              onRun={onRun}
              onTogglePin={onTogglePin}
              onRemove={onRemove}
            />
          ))}
        </ul>
      )}
    </section>
  );
}
