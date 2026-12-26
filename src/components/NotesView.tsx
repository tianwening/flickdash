import { FileText, Pin } from "lucide-react";
import { EmptyState } from "./ui/EmptyState";

import { getLocale, t } from "../i18n/i18n";
import {
  filterNotes,
  filterNotesByCategory,
  flattenNoteGroups,
  formatNoteTimestamp,
  groupNotes,
  noteDisplayTitle,
  noteRows,
  type NoteFilter,
} from "../lib/notes";
import type { Note } from "../types";

export { noteRows };

export function clampNoteSelection(index: number, count: number): number {
  if (count <= 0) return 0;
  if (index < 0) return 0;
  if (index >= count) return count - 1;
  return index;
}

export interface NotesViewProps {
  notes: Note[];
  query: string;
  selected: number;
  filter?: NoteFilter;
  onSelect: (index: number) => void;
  onOpen: (note: Note) => void;
}

export function NotesView({
  notes,
  query,
  selected,
  filter = "all",
  onSelect,
  onOpen,
}: NotesViewProps) {
  const filtered = filterNotesByCategory(filterNotes(notes, query), filter);
  const groups = groupNotes(filtered);
  const rows = flattenNoteGroups(groups);
  const safeSelected = clampNoteSelection(selected, rows.length);
  const active = rows[safeSelected] ?? null;
  const locale = getLocale();

  if (rows.length === 0) {
    const hasQuery = query.trim().length > 0 || filter !== "all";
    return (
      <EmptyState
        artwork="notes"
        title={hasQuery ? t("notes.empty.searchTitle") : t("notes.empty.title")}
        hint={hasQuery ? t("notes.empty.searchHint") : t("notes.empty.hint")}
      />
    );
  }

  const groupLabel = (key: "pinned" | "today" | "older") =>
    key === "pinned"
      ? t("notes.group.pinned")
      : key === "today"
        ? t("notes.group.today")
        : t("notes.group.older");

  const flatIndexById = new Map<string, number>();
  rows.forEach((row, index) => flatIndexById.set(row.id, index));

  return (
    <div className="flex min-h-0 flex-1 overflow-hidden">
      <div
        data-scrollbar-inset-top="4"
        data-scrollbar-inset-bottom="52"
        className="flex w-[42%] flex-col overflow-y-auto border-r border-[var(--c-border)] py-2 pr-3.5 pb-[52px] scroll-pb-[56px] [mask-image:linear-gradient(to_bottom,black_0%,black_calc(100%-48px),rgba(0,0,0,0.45)_calc(100%-20px),transparent_100%)]"
      >
        {groups.map((group) => (
          <div key={group.key} className="mb-2 last:mb-0">
            <div className="px-2.5 pb-1 pt-1 text-[11px] font-medium text-[var(--c-text-muted)]">
              {groupLabel(group.key)}
            </div>
            {group.items.map((note) => {
              const index = flatIndexById.get(note.id) ?? 0;
              const isSelected = index === safeSelected;
              const title = noteDisplayTitle(note, t("notes.untitled"));
              return (
                <button
                  key={note.id}
                  type="button"
                  data-index={index}
                  onMouseEnter={() => onSelect(index)}
                  onClick={() => onOpen(note)}
                  className={`flex h-9 w-full items-center gap-2 rounded-lg px-2.5 text-left text-[13px] transition-colors ${
                    isSelected
                      ? "bg-[var(--c-selected)] text-[var(--c-text)]"
                      : "text-[var(--c-text)] hover:bg-[var(--c-hover)]"
                  }`}
                >
                  {note.pinned ? (
                    <Pin size={13} className="shrink-0 text-[var(--c-accent)]" />
                  ) : (
                    <FileText size={13} className="shrink-0 text-[var(--c-text-muted)]" />
                  )}
                  <span className="min-w-0 flex-1 truncate">{title}</span>
                </button>
              );
            })}
          </div>
        ))}
      </div>

      <div className="flex min-w-0 flex-1 flex-col overflow-hidden">
        {active ? (
          <>
            <div className="min-h-0 flex-1 overflow-y-auto whitespace-pre-wrap break-words p-4 text-[13px] leading-relaxed text-[var(--c-text)]">
              {active.content.trim().length > 0 ? (
                active.content
              ) : (
                <span className="text-[var(--c-text-muted)]">
                  {t("notes.editor.placeholder")}
                </span>
              )}
            </div>
            <div className="shrink-0 border-t border-[var(--c-border)] px-4 pt-3 pb-[54px] text-[12px]">
              <div className="mb-1.5 text-[11px] font-medium text-[var(--c-text-muted)]">
                {t("notes.info.heading")}
              </div>
              <div className="flex items-center justify-between py-0.5">
                <span className="text-[var(--c-text-muted)]">{t("notes.info.title")}</span>
                <span className="max-w-[65%] truncate text-[var(--c-text)]">
                  {noteDisplayTitle(active, t("notes.untitled"))}
                </span>
              </div>
              <div className="flex items-center justify-between py-0.5">
                <span className="text-[var(--c-text-muted)]">{t("notes.info.modified")}</span>
                <span className="text-[var(--c-text)]">
                  {formatNoteTimestamp(active.updatedAt, locale)}
                </span>
              </div>
              <div className="flex items-center justify-between py-0.5">
                <span className="text-[var(--c-text-muted)]">{t("notes.info.created")}</span>
                <span className="text-[var(--c-text)]">
                  {formatNoteTimestamp(active.createdAt, locale)}
                </span>
              </div>
            </div>
          </>
        ) : null}
      </div>
    </div>
  );
}
