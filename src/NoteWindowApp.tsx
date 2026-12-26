import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  Command,
  Copy,
  FilePlus,
  Layers,
  Pin,
  Plus,
  Trash2,
  CalendarDays,
  Type,
} from "lucide-react";

import * as ipc from "./ipc";
import { useI18n } from "./i18n/i18n";
import {
  countCharacters,
  countWords,
  noteDisplayTitle,
  todayLocalDate,
  type NoteCountMode,
} from "./lib/notes";
import type { Note } from "./types";

const SAVE_DEBOUNCE_MS = 300;
const FONT_SIZES = [13, 15, 17] as const;

function readInitialNoteId(): string | null {
  if (typeof window === "undefined") return null;
  const value = new URLSearchParams(window.location.search).get("id");
  return value && value.trim().length > 0 ? value.trim() : null;
}

export default function NoteWindowApp() {
  const { t } = useI18n();
  const [notes, setNotes] = useState<Note[]>([]);
  const [activeId, setActiveId] = useState<string | null>(readInitialNoteId);
  const [draft, setDraft] = useState("");
  const [countMode, setCountMode] = useState<NoteCountMode>("characters");
  const [fontSizeIndex, setFontSizeIndex] = useState(0);
  const [listOpen, setListOpen] = useState(false);
  const [actionsOpen, setActionsOpen] = useState(false);
  const [alwaysOnTop, setAlwaysOnTop] = useState(true);
  const [errorText, setErrorText] = useState<string | null>(null);

  const saveTimerRef = useRef<number | null>(null);
  const dirtyRef = useRef(false);
  const activeIdRef = useRef<string | null>(activeId);
  const draftRef = useRef(draft);
  const textareaRef = useRef<HTMLTextAreaElement | null>(null);

  useEffect(() => {
    activeIdRef.current = activeId;
  }, [activeId]);

  useEffect(() => {
    draftRef.current = draft;
  }, [draft]);

  const activeNote = useMemo(
    () => notes.find((note) => note.id === activeId) ?? null,
    [notes, activeId],
  );

  const flushSave = useCallback(async () => {
    if (saveTimerRef.current !== null) {
      window.clearTimeout(saveTimerRef.current);
      saveTimerRef.current = null;
    }
    if (!dirtyRef.current) return;
    const id = activeIdRef.current;
    if (!id) return;
    dirtyRef.current = false;
    try {
      const updated = await ipc.noteUpdate(id, draftRef.current);
      setNotes((prev) =>
        prev.map((item) => (item.id === updated.id ? updated : item)),
      );
      setErrorText(null);
    } catch {
      setErrorText(t("error.notes.save_failed"));
    }
  }, [t]);

  const loadNotes = useCallback(
    async (preferredId?: string | null) => {
      try {
        let list = await ipc.notesList();
        if (list.length === 0) {
          const created = await ipc.noteCreate("");
          list = [created];
        }
        setNotes(list);
        const targetId = preferredId ?? activeIdRef.current;
        const picked =
          (targetId ? list.find((item) => item.id === targetId) : null) ?? list[0];
        if (picked) {
          setActiveId(picked.id);
          if (!dirtyRef.current) {
            setDraft(picked.content);
          }
        }
        setErrorText(null);
      } catch {
        setErrorText(t("error.notes.load_failed"));
      }
    },
    [t],
  );

  useEffect(() => {
    void loadNotes(readInitialNoteId());
    let unlistenOpen: (() => void) | null = null;
    let unlistenChanged: (() => void) | null = null;
    void ipc
      .onEvent<{ noteId?: string | null }>("note://open", (payload) => {
        void flushSave().then(() => {
          setListOpen(false);
          setActionsOpen(false);
          void loadNotes(payload?.noteId ?? null);
          window.setTimeout(() => textareaRef.current?.focus(), 0);
        });
      })
      .then((fn) => {
        unlistenOpen = fn;
      });
    void ipc
      .onEvent<void>("notes://changed", () => {
        if (dirtyRef.current) return;
        void ipc.notesList().then((list) => {
          setNotes(list);
        });
      })
      .then((fn) => {
        unlistenChanged = fn;
      });
    return () => {
      if (saveTimerRef.current !== null) {
        window.clearTimeout(saveTimerRef.current);
      }
      unlistenOpen?.();
      unlistenChanged?.();
    };
  }, [flushSave, loadNotes]);

  const scheduleSave = useCallback(
    (nextContent: string) => {
      draftRef.current = nextContent;
      dirtyRef.current = true;
      if (saveTimerRef.current !== null) {
        window.clearTimeout(saveTimerRef.current);
      }
      saveTimerRef.current = window.setTimeout(() => {
        void flushSave();
      }, SAVE_DEBOUNCE_MS);
    },
    [flushSave],
  );

  const handleSelectNote = useCallback(
    async (note: Note) => {
      await flushSave();
      setActiveId(note.id);
      setDraft(note.content);
      setListOpen(false);
      setActionsOpen(false);
      textareaRef.current?.focus();
    },
    [flushSave],
  );

  const handleCreateNote = useCallback(async () => {
    await flushSave();
    try {
      const created = await ipc.noteCreate("");
      setNotes((prev) => [created, ...prev]);
      setActiveId(created.id);
      setDraft("");
      setListOpen(false);
      setActionsOpen(false);
      textareaRef.current?.focus();
    } catch {
      setErrorText(t("error.notes.create_failed"));
    }
  }, [flushSave, t]);

  const handleCreateDailyNote = useCallback(async () => {
    await flushSave();
    try {
      const daily = await ipc.noteCreateDaily(todayLocalDate());
      await loadNotes(daily.id);
      setListOpen(false);
      setActionsOpen(false);
      textareaRef.current?.focus();
    } catch {
      setErrorText(t("error.notes.create_failed"));
    }
  }, [flushSave, loadNotes, t]);

  const handleTogglePin = useCallback(async () => {
    if (!activeNote) return;
    await flushSave();
    try {
      const updated = await ipc.noteSetPinned(activeNote.id, !activeNote.pinned);
      setNotes((prev) => {
        const next = prev.map((item) => (item.id === updated.id ? updated : item));
        next.sort((a, b) => Number(b.pinned) - Number(a.pinned) || b.updatedAt - a.updatedAt);
        return next;
      });
      setActionsOpen(false);
    } catch {
      setErrorText(t("error.notes.save_failed"));
    }
  }, [activeNote, flushSave, t]);

  const handleCopyContent = useCallback(async () => {
    try {
      await ipc.clipWrite(draftRef.current);
      setActionsOpen(false);
    } catch {
      setErrorText(t("error.notes.save_failed"));
    }
  }, [t]);

  const handleDeleteNote = useCallback(
    async (targetId: string) => {
      await flushSave();
      try {
        await ipc.noteDelete(targetId);
        setActionsOpen(false);
        await loadNotes(targetId === activeIdRef.current ? null : activeIdRef.current);
      } catch {
        setErrorText(t("error.notes.delete_failed"));
      }
    },
    [flushSave, loadNotes, t],
  );

  const handleClose = useCallback(async () => {
    await flushSave();
    await ipc.noteClose();
  }, [flushSave]);

  const handleMinimize = useCallback(async () => {
    await flushSave();
    try {
      await getCurrentWindow().minimize();
    } catch {
      // ignore window errors outside Tauri runtime
    }
  }, [flushSave]);

  const handleToggleAlwaysOnTop = useCallback(async () => {
    const next = !alwaysOnTop;
    setAlwaysOnTop(next);
    try {
      await getCurrentWindow().setAlwaysOnTop(next);
    } catch {
      // ignore window errors outside Tauri runtime
    }
  }, [alwaysOnTop]);

  const startDrag = useCallback((event: React.MouseEvent<HTMLElement>) => {
    if (event.button !== 0) return;
    const target = event.target as HTMLElement | null;
    if (target?.closest("button, input, textarea, [data-no-drag]")) return;
    void getCurrentWindow().startDragging();
  }, []);

  const headerTitle = activeNote
    ? noteDisplayTitle({ title: activeNote.title, dailyDate: activeNote.dailyDate }, t("notes.untitled"))
    : t("notes.untitled");

  const countValue = countMode === "characters" ? countCharacters(draft) : countWords(draft);
  const countLabel =
    countMode === "characters"
      ? t("notes.count.characters", { count: countValue })
      : t("notes.count.words", { count: countValue });

  const fontSize = FONT_SIZES[fontSizeIndex] ?? FONT_SIZES[0];

  return (
    <div className="relative flex h-screen w-screen flex-col overflow-hidden rounded-[20px] border border-[var(--c-border)] bg-[var(--c-surface)]/90 text-[var(--c-text)] shadow-2xl backdrop-blur-xl">
      <header
        onMouseDown={startDrag}
        className="flex h-11 shrink-0 select-none items-center justify-between px-3.5"
      >
        <div className="flex items-center gap-2">
          <button
            type="button"
            onClick={() => void handleClose()}
            aria-label={t("notes.action.closeWindow")}
            title={t("notes.action.closeWindow")}
            className="h-3 w-3 rounded-full bg-[#ff5f57] transition-opacity hover:opacity-80"
          />
          <button
            type="button"
            onClick={() => void handleMinimize()}
            aria-label={t("notes.action.minimizeWindow")}
            title={t("notes.action.minimizeWindow")}
            className="h-3 w-3 rounded-full border border-[var(--c-border)] bg-[var(--c-text)]/10 transition-opacity hover:bg-[#febc2e]"
          />
          <button
            type="button"
            onClick={() => void handleToggleAlwaysOnTop()}
            aria-label={t("notes.action.alwaysOnTop")}
            title={t("notes.action.alwaysOnTop")}
            className={`h-3 w-3 rounded-full border transition-opacity ${
              alwaysOnTop
                ? "border-transparent bg-[var(--c-accent)]"
                : "border-[var(--c-border)] bg-[var(--c-text)]/10"
            }`}
          />
        </div>

        <div className="mx-3 min-w-0 flex-1 truncate text-center text-[13px] font-medium text-[var(--c-text-muted)]">
          {headerTitle}
        </div>

        <div className="flex items-center gap-0.5 rounded-full border border-[var(--c-border)] bg-[var(--c-surface)]/70 p-0.5 shadow-sm">
          <button
            type="button"
            onClick={() => {
              setActionsOpen((prev) => !prev);
              setListOpen(false);
            }}
            aria-label={t("notes.action.actions")}
            title={t("notes.action.actions")}
            className={`flex h-6 w-6 items-center justify-center rounded-full text-[var(--c-text)] transition-colors hover:bg-[var(--c-hover)] ${
              actionsOpen ? "bg-[var(--c-selected)]" : ""
            }`}
          >
            <Command size={13} />
          </button>
          <button
            type="button"
            onClick={() => {
              setListOpen((prev) => !prev);
              setActionsOpen(false);
            }}
            aria-label={t("notes.action.toggleList")}
            title={t("notes.action.toggleList")}
            className={`flex h-6 w-6 items-center justify-center rounded-full text-[var(--c-text)] transition-colors hover:bg-[var(--c-hover)] ${
              listOpen ? "bg-[var(--c-selected)]" : ""
            }`}
          >
            <Layers size={13} />
          </button>
          <button
            type="button"
            onClick={() => void handleCreateNote()}
            aria-label={t("notes.action.create")}
            title={t("notes.action.create")}
            className="flex h-6 w-6 items-center justify-center rounded-full text-[var(--c-text)] transition-colors hover:bg-[var(--c-hover)]"
          >
            <Plus size={14} />
          </button>
        </div>
      </header>

      <main className="relative flex min-h-0 flex-1 flex-col px-4 pb-1">
        <textarea
          ref={textareaRef}
          autoFocus
          value={draft}
          onChange={(event) => {
            const next = event.target.value;
            setDraft(next);
            scheduleSave(next);
          }}
          placeholder={t("notes.editor.placeholder")}
          style={{ fontSize: `${fontSize}px` }}
          className="h-full w-full resize-none bg-transparent leading-relaxed text-[var(--c-text)] placeholder:text-[var(--c-text-muted)] focus:outline-none"
        />

        {errorText ? (
          <div className="mb-1 rounded-md bg-red-500/10 px-2 py-1 text-[11px] text-red-500">
            {errorText}
          </div>
        ) : null}

        {listOpen ? (
          <div
            data-no-drag
            className="absolute right-2 top-0 z-20 max-h-[calc(100%-12px)] w-60 overflow-y-auto rounded-xl border border-[var(--c-border)] bg-[var(--c-surface)] py-1.5 pl-1.5 pr-3.5 shadow-xl"
          >
            {notes.length === 0 ? (
              <div className="px-2.5 py-4 text-center text-[12px] text-[var(--c-text-muted)]">
                {t("notes.list.empty")}
              </div>
            ) : (
              notes.map((note) => {
                const selected = note.id === activeId;
                const title = noteDisplayTitle(note, t("notes.untitled"));
                return (
                  <div
                    key={note.id}
                    className={`group flex items-center gap-1 rounded-lg px-2 py-1.5 text-[12px] ${
                      selected
                        ? "bg-[var(--c-selected)] text-[var(--c-text)]"
                        : "text-[var(--c-text)] hover:bg-[var(--c-hover)]"
                    }`}
                  >
                    <button
                      type="button"
                      onClick={() => void handleSelectNote(note)}
                      className="flex min-w-0 flex-1 items-center gap-1.5 text-left"
                    >
                      {note.pinned ? (
                        <Pin size={11} className="shrink-0 text-[var(--c-accent)]" />
                      ) : null}
                      <span className="truncate">{title}</span>
                    </button>
                    <button
                      type="button"
                      onClick={() => void handleDeleteNote(note.id)}
                      aria-label={t("notes.action.delete")}
                      className="hidden h-5 w-5 shrink-0 items-center justify-center rounded text-[var(--c-text-muted)] hover:bg-red-500/15 hover:text-red-500 group-hover:flex"
                    >
                      <Trash2 size={11} />
                    </button>
                  </div>
                );
              })
            )}
          </div>
        ) : null}

        {actionsOpen ? (
          <div
            data-no-drag
            className="absolute right-2 top-0 z-20 w-48 rounded-xl border border-[var(--c-border)] bg-[var(--c-surface)] p-1 shadow-xl"
          >
            <button
              type="button"
              onClick={() => void handleCreateNote()}
              className="flex w-full items-center gap-2 rounded-lg px-2.5 py-1.5 text-left text-[12px] hover:bg-[var(--c-hover)]"
            >
              <FilePlus size={13} />
              <span>{t("notes.action.create")}</span>
            </button>
            <button
              type="button"
              onClick={() => void handleCreateDailyNote()}
              className="flex w-full items-center gap-2 rounded-lg px-2.5 py-1.5 text-left text-[12px] hover:bg-[var(--c-hover)]"
            >
              <CalendarDays size={13} />
              <span>{t("notes.action.createDaily")}</span>
            </button>
            {activeNote ? (
              <>
                <button
                  type="button"
                  onClick={() => void handleTogglePin()}
                  className="flex w-full items-center gap-2 rounded-lg px-2.5 py-1.5 text-left text-[12px] hover:bg-[var(--c-hover)]"
                >
                  <Pin size={13} />
                  <span>
                    {activeNote.pinned ? t("notes.action.unpin") : t("notes.action.pin")}
                  </span>
                </button>
                <button
                  type="button"
                  onClick={() => void handleCopyContent()}
                  className="flex w-full items-center gap-2 rounded-lg px-2.5 py-1.5 text-left text-[12px] hover:bg-[var(--c-hover)]"
                >
                  <Copy size={13} />
                  <span>{t("notes.action.copy")}</span>
                </button>
                <button
                  type="button"
                  onClick={() => void handleDeleteNote(activeNote.id)}
                  className="flex w-full items-center gap-2 rounded-lg px-2.5 py-1.5 text-left text-[12px] text-red-500 hover:bg-red-500/10"
                >
                  <Trash2 size={13} />
                  <span>{t("notes.action.delete")}</span>
                </button>
              </>
            ) : null}
          </div>
        ) : null}
      </main>

      <footer className="relative flex h-9 shrink-0 select-none items-center justify-center px-3">
        <button
          type="button"
          onClick={() =>
            setCountMode((prev) => (prev === "characters" ? "words" : "characters"))
          }
          title={t("notes.count.toggleHint")}
          className="rounded-md px-2 py-0.5 text-[11px] text-[var(--c-text-muted)] transition-colors hover:bg-[var(--c-hover)] hover:text-[var(--c-text)]"
        >
          {countLabel}
        </button>

        <button
          type="button"
          onClick={() => setFontSizeIndex((prev) => (prev + 1) % FONT_SIZES.length)}
          aria-label={t("notes.action.toggleFontSize")}
          title={t("notes.action.toggleFontSize")}
          className="absolute right-3 flex h-6 w-6 items-center justify-center rounded-full border border-[var(--c-border)] bg-[var(--c-surface)]/80 text-[var(--c-text)] shadow-sm transition-colors hover:bg-[var(--c-hover)]"
        >
          <Type size={12} />
        </button>
      </footer>
    </div>
  );
}
