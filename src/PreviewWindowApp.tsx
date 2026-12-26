import { useCallback, useEffect, useRef, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { FileText, Folder, X } from "lucide-react";

import {
  fileOpen,
  filePreviewImage,
  filePreviewText,
  fileReveal,
  onEvent,
  previewClose,
  type FileTextPreview,
} from "./ipc";
import { useI18n } from "./i18n/i18n";

const IMAGE_EXTENSIONS = new Set([
  "png",
  "jpg",
  "jpeg",
  "gif",
  "webp",
  "svg",
  "bmp",
  "ico",
]);

interface PreviewTarget {
  path: string;
  name: string;
}

type PreviewPayload =
  | { status: "loading"; path: string }
  | { status: "image"; path: string; url: string }
  | { status: "text"; path: string; data: FileTextPreview }
  | { status: "empty"; path: string };

function readInitialPath(): string {
  if (typeof window === "undefined") return "";
  return new URLSearchParams(window.location.search).get("path")?.trim() ?? "";
}

function nameOfPath(path: string): string {
  const separator = Math.max(path.lastIndexOf("/"), path.lastIndexOf("\\"));
  return separator >= 0 ? path.slice(separator + 1) : path;
}

function isImagePath(path: string): boolean {
  const label = nameOfPath(path);
  const dot = label.lastIndexOf(".");
  if (dot <= 0 || dot === label.length - 1) return false;
  return IMAGE_EXTENSIONS.has(label.slice(dot + 1).toLowerCase());
}

export default function PreviewWindowApp() {
  const { t } = useI18n();
  const [target, setTarget] = useState<PreviewTarget>(() => {
    const path = readInitialPath();
    return { path, name: nameOfPath(path) };
  });
  const [payload, setPayload] = useState<PreviewPayload>(() => ({
    status: "loading",
    path: readInitialPath(),
  }));
  const scrollRef = useRef<HTMLDivElement | HTMLPreElement | null>(null);

  useEffect(() => {
    let disposed = false;
    void onEvent<{ path: string; name: string }>("preview://open", (payload) => {
      if (disposed) return;
      setTarget({ path: payload.path, name: payload.name || nameOfPath(payload.path) });
    });
    return () => {
      disposed = true;
    };
  }, []);

  useEffect(() => {
    // The window is created and shown from the launcher, so the web view may
    // not hold the key focus yet. Without it the window is visible but every
    // key (Escape included) goes nowhere.
    window.focus();
    document.body.focus();
  }, []);

  useEffect(() => {
    const path = target.path;
    if (!path) {
      setPayload({ status: "empty", path });
      return;
    }
    let cancelled = false;
    setPayload({ status: "loading", path });
    const load = isImagePath(path)
      ? filePreviewImage(path).then((url) =>
          url ? { status: "image" as const, path, url } : { status: "empty" as const, path },
        )
      : filePreviewText(path).then((data) =>
          data
            ? { status: "text" as const, path, data }
            : { status: "empty" as const, path },
        );
    void load
      .then((next) => {
        if (!cancelled) setPayload(next);
      })
      .catch(() => {
        if (!cancelled) setPayload({ status: "empty", path });
      });
    return () => {
      cancelled = true;
    };
  }, [target.path]);

  useEffect(() => {
    if (scrollRef.current) {
      scrollRef.current.scrollTop = 0;
    }
  }, [target.path]);

  const close = useCallback(() => {
    // The Rust side closes the window by label. Asking the window API for
    // "the current window" is ambiguous in a multi-window app and can
    // silently do nothing, so it is only the fallback.
    void previewClose().catch(() =>
      getCurrentWindow()
        .close()
        .catch(() => undefined),
    );
  }, []);

  useEffect(() => {
    const handleKeyDown = (event: KeyboardEvent) => {
      if (event.isComposing || event.keyCode === 229) return;
      const hasNoMod = !event.metaKey && !event.ctrlKey && !event.altKey;
      const isModY =
        (event.metaKey || event.ctrlKey) &&
        !event.altKey &&
        !event.shiftKey &&
        event.key.toLowerCase() === "y";
      const isSpace =
        hasNoMod && (event.key === " " || event.code === "Space");
      if (event.key === "Escape" || isSpace || isModY) {
        event.preventDefault();
        close();
        return;
      }
      if (event.key === "Enter" && hasNoMod && target.path) {
        event.preventDefault();
        void fileOpen(target.path).catch(() => undefined);
        return;
      }
      if (hasNoMod && scrollRef.current) {
        const container = scrollRef.current;
        const lineStep = 80;
        const pageStep = Math.max(160, Math.round(container.clientHeight * 0.85));
        const moves: Record<string, number> = {
          ArrowDown: lineStep,
          ArrowUp: -lineStep,
          PageDown: pageStep,
          PageUp: -pageStep,
        };
        if (event.key in moves) {
          event.preventDefault();
          container.scrollBy({ top: moves[event.key] });
          return;
        }
        if (event.key === "Home") {
          event.preventDefault();
          container.scrollTo({ top: 0 });
          return;
        }
        if (event.key === "End") {
          event.preventDefault();
          container.scrollTo({ top: container.scrollHeight });
        }
      }
    };
    window.addEventListener("keydown", handleKeyDown, true);
    return () => window.removeEventListener("keydown", handleKeyDown, true);
  }, [close, target.path]);

  const activePayload: PreviewPayload =
    payload.path === target.path ? payload : { status: "loading", path: target.path };
  const isDirectory = target.path.endsWith("/") || target.path.endsWith("\\");

  return (
    <div className="flex h-screen w-screen flex-col overflow-hidden bg-background text-foreground">
      <div className="flex shrink-0 items-center justify-between gap-3 border-b border-border/70 px-4 py-2.5">
        <div className="flex min-w-0 items-center gap-2.5">
          {isDirectory ? (
            <Folder className="h-4 w-4 shrink-0 text-muted-foreground" aria-hidden="true" />
          ) : (
            <FileText className="h-4 w-4 shrink-0 text-muted-foreground" aria-hidden="true" />
          )}
          <div className="min-w-0">
            <div className="truncate text-sm font-medium">{target.name}</div>
            <div className="truncate text-[11px] text-muted-foreground">{target.path}</div>
          </div>
        </div>
        <div className="flex shrink-0 items-center gap-2">
          {target.path ? (
            <>
              <button
                type="button"
                onClick={() => void fileReveal(target.path).catch(() => undefined)}
                className="rounded-md border border-border/80 px-2.5 py-1 text-xs transition-colors hover:bg-accent"
              >
                {t("files.action.reveal")}
              </button>
              <button
                type="button"
                onClick={() => void fileOpen(target.path).catch(() => undefined)}
                className="rounded-md bg-accent px-2.5 py-1 text-xs font-medium transition-opacity hover:opacity-90"
              >
                {t("files.action.open")}
              </button>
            </>
          ) : null}
          <button
            type="button"
            onClick={close}
            aria-label={t("files.preview.closeAria")}
            className="inline-flex h-7 w-7 items-center justify-center rounded-md text-muted-foreground transition-colors hover:bg-accent hover:text-foreground"
          >
            <X className="h-4 w-4" aria-hidden="true" />
          </button>
        </div>
      </div>

      <div className="flex min-h-0 flex-1 flex-col overflow-hidden">
        {activePayload.status === "loading" ? (
          <div className="flex flex-1 items-center justify-center p-8 text-sm text-muted-foreground">
            {t("files.preview.loading")}
          </div>
        ) : activePayload.status === "image" ? (
          <div
            ref={(node) => {
              scrollRef.current = node;
            }}
            tabIndex={-1}
            className="flex min-h-0 flex-1 items-center justify-center overflow-hidden p-4 outline-none"
          >
            <img
              src={activePayload.url}
              alt={target.name}
              className="h-full w-full object-contain"
            />
          </div>
        ) : activePayload.status === "text" ? (
          <div className="flex min-h-0 flex-1 flex-col overflow-hidden">
            {activePayload.data.truncated ? (
              <div className="shrink-0 border-b border-border/60 px-4 py-1.5 text-[11px] text-muted-foreground">
                {t("files.preview.truncated")}
              </div>
            ) : null}
            <pre
              ref={(node) => {
                scrollRef.current = node;
              }}
              tabIndex={-1}
              className="min-h-0 flex-1 overflow-auto p-4 font-mono text-xs leading-relaxed whitespace-pre-wrap break-words outline-none"
            >
              {activePayload.data.content}
            </pre>
          </div>
        ) : (
          <div className="flex flex-1 flex-col items-center justify-center gap-1.5 p-10 text-center">
            <div className="text-sm font-medium">{t("files.preview.unavailable")}</div>
            <div className="text-xs text-muted-foreground">{t("files.preview.unavailableHint", { mod: "⌘" })}</div>
          </div>
        )}
      </div>
    </div>
  );
}
