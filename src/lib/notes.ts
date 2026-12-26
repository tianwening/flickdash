import type { Note } from "../types";

export type NoteCountMode = "characters" | "words";
export type NoteFilter = "all" | "pinned" | "daily" | "regular";

export function filterNotesByCategory(notes: Note[], filter: NoteFilter): Note[] {
  if (filter === "all") return notes;
  if (filter === "pinned") return notes.filter((note) => note.pinned);
  if (filter === "daily") return notes.filter((note) => Boolean(note.dailyDate));
  return notes.filter((note) => !note.dailyDate);
}

export function noteDisplayTitle(
  note: Pick<Note, "title" | "dailyDate">,
  untitledLabel: string,
): string {
  const title = note.title.trim();
  if (title.length > 0) return title;
  if (note.dailyDate && note.dailyDate.trim().length > 0) return note.dailyDate.trim();
  return untitledLabel;
}

export function countCharacters(content: string): number {
  return Array.from(content).length;
}

export function countWords(content: string): number {
  const trimmed = content.trim();
  if (trimmed.length === 0) return 0;
  return trimmed.split(/\s+/).filter(Boolean).length;
}

export function todayLocalDate(now = new Date()): string {
  const year = String(now.getFullYear()).padStart(4, "0");
  const month = String(now.getMonth() + 1).padStart(2, "0");
  const day = String(now.getDate()).padStart(2, "0");
  return `${year}-${month}-${day}`;
}

export function filterNotes(notes: Note[], query: string): Note[] {
  const needle = query.trim().toLowerCase();
  if (needle.length === 0) return notes;
  return notes.filter((note) => {
    if (note.title.toLowerCase().includes(needle)) return true;
    if (note.content.toLowerCase().includes(needle)) return true;
    if (note.dailyDate && note.dailyDate.toLowerCase().includes(needle)) return true;
    return false;
  });
}

export interface NoteGroup {
  key: "pinned" | "today" | "older";
  items: Note[];
}

function isSameLocalDay(timestampMs: number, reference = new Date()): boolean {
  const date = new Date(timestampMs);
  return (
    date.getFullYear() === reference.getFullYear() &&
    date.getMonth() === reference.getMonth() &&
    date.getDate() === reference.getDate()
  );
}

export function groupNotes(notes: Note[], reference = new Date()): NoteGroup[] {
  const pinned: Note[] = [];
  const today: Note[] = [];
  const older: Note[] = [];
  for (const note of notes) {
    if (note.pinned) {
      pinned.push(note);
    } else if (isSameLocalDay(note.updatedAt, reference)) {
      today.push(note);
    } else {
      older.push(note);
    }
  }
  const groups: NoteGroup[] = [];
  if (pinned.length > 0) groups.push({ key: "pinned", items: pinned });
  if (today.length > 0) groups.push({ key: "today", items: today });
  if (older.length > 0) groups.push({ key: "older", items: older });
  return groups;
}

export function flattenNoteGroups(groups: NoteGroup[]): Note[] {
  return groups.flatMap((group) => group.items);
}

export function noteRows(notes: Note[], query: string, filter: NoteFilter = "all"): Note[] {
  return flattenNoteGroups(groupNotes(filterNotesByCategory(filterNotes(notes, query), filter)));
}

export function formatNoteTimestamp(timestampMs: number, locale: string): string {
  try {
    return new Intl.DateTimeFormat(locale, {
      dateStyle: "short",
      timeStyle: "medium",
    }).format(new Date(timestampMs));
  } catch {
    return new Date(timestampMs).toLocaleString();
  }
}
