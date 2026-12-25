import { useEffect, useRef, useState } from "react";
import { Link2 } from "lucide-react";

import { useI18n } from "../i18n/i18n";
import { platformModifier } from "../interaction/contract";
import { openEditor } from "../settings/editorFocus";
import { validateLink } from "../settings/settings";
import { Button } from "./ui/button";

export type QuicklinkFormMode = "create" | "edit" | "duplicate";

interface QuicklinkFormDialogProps {
  open: boolean;
  mode: QuicklinkFormMode;
  initialTitle?: string;
  initialTarget?: string;
  platform: string;
  saving?: boolean;
  error?: string;
  onSave: (title: string, target: string) => void | Promise<void>;
  onClose: () => void;
}

export function QuicklinkFormDialog({
  open,
  mode,
  initialTitle = "",
  initialTarget = "",
  platform,
  saving = false,
  error = "",
  onSave,
  onClose,
}: QuicklinkFormDialogProps) {
  const { t } = useI18n();
  const [title, setTitle] = useState(initialTitle);
  const [target, setTarget] = useState(initialTarget);
  const [localError, setLocalError] = useState("");
  const titleInputRef = useRef<HTMLInputElement>(null);
  const targetInputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (!open) return;
    setTitle(initialTitle);
    setTarget(initialTarget);
    setLocalError("");
  }, [initialTarget, initialTitle, open]);

  useEffect(() => {
    if (!open) return;
    const closeEditor = openEditor();
    const frame = window.requestAnimationFrame(() => {
      titleInputRef.current?.focus();
      titleInputRef.current?.select();
    });
    return () => {
      window.cancelAnimationFrame(frame);
      closeEditor();
    };
  }, [open]);

  const handleSubmit = () => {
    if (saving) return;
    const validation = validateLink(title, target);
    if (!validation.ok) {
      setLocalError(validation.message);
      return;
    }
    setLocalError("");
    void onSave(title.trim(), target.trim());
  };

  useEffect(() => {
    if (!open) return;
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.isComposing) return;
      if (event.key === "Escape") {
        event.preventDefault();
        event.stopPropagation();
        onClose();
        return;
      }
      if (event.key === "Enter" && (event.metaKey || event.ctrlKey)) {
        event.preventDefault();
        event.stopPropagation();
        handleSubmit();
      }
    };
    window.addEventListener("keydown", onKeyDown, true);
    return () => window.removeEventListener("keydown", onKeyDown, true);
  });

  if (!open) return null;

  const heading =
    mode === "edit"
      ? t("settings.links.editHeading")
      : mode === "duplicate"
        ? t("action.duplicateLink")
        : t("settings.links.action.new");
  const primaryLabel = mode === "edit" ? t("common.save") : t("common.add");
  const displayError = error || localError;
  const submitHint = `${platformModifier(platform)}↵`;

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/40 p-4 backdrop-blur-xs"
      role="dialog"
      aria-modal="true"
      aria-label={heading}
      onMouseDown={(event) => {
        if (event.target === event.currentTarget) onClose();
      }}
    >
      <form
        className="w-[min(460px,100%)] rounded-[14px] border border-border-strong bg-background/95 p-5 shadow-2xl backdrop-blur-md"
        onSubmit={(event) => {
          event.preventDefault();
          handleSubmit();
        }}
      >
        <div className="flex items-center gap-2.5">
          <span
            className="inline-flex h-8 w-8 shrink-0 items-center justify-center rounded-lg bg-primary/12 text-primary"
            aria-hidden="true"
          >
            <Link2 size={16} />
          </span>
          <h2 className="m-0 text-[14px] font-semibold tracking-tight text-foreground">
            {heading}
          </h2>
        </div>

        <div className="mt-4 space-y-3">
          <label className="block">
            <span className="mb-1.5 block text-[12px] font-medium text-muted-foreground">
              {t("settings.links.titleAria")}
            </span>
            <input
              ref={titleInputRef}
              type="text"
              value={title}
              placeholder={t("settings.links.titlePlaceholder")}
              aria-label={t("settings.links.titleAria")}
              className="h-9 w-full rounded-[8px] border border-border bg-elevated px-3 text-[13px] text-foreground outline-none transition-colors placeholder:text-faint-foreground focus:border-primary/60 focus:ring-2 focus:ring-primary/25"
              onChange={(event) => {
                setTitle(event.target.value);
                if (localError) setLocalError("");
              }}
              onKeyDown={(event) => {
                if (event.nativeEvent.isComposing) return;
                if (event.key === "ArrowDown") {
                  event.preventDefault();
                  targetInputRef.current?.focus();
                }
              }}
            />
          </label>

          <label className="block">
            <span className="mb-1.5 block text-[12px] font-medium text-muted-foreground">
              {t("settings.links.targetAria")}
            </span>
            <input
              ref={targetInputRef}
              type="text"
              value={target}
              placeholder={t("settings.links.targetPlaceholder")}
              aria-label={t("settings.links.targetAria")}
              className="h-9 w-full rounded-[8px] border border-border bg-elevated px-3 font-mono text-[12.5px] text-foreground outline-none transition-colors placeholder:text-faint-foreground focus:border-primary/60 focus:ring-2 focus:ring-primary/25"
              onChange={(event) => {
                setTarget(event.target.value);
                if (localError) setLocalError("");
              }}
              onKeyDown={(event) => {
                if (event.nativeEvent.isComposing) return;
                if (event.key === "ArrowUp") {
                  event.preventDefault();
                  titleInputRef.current?.focus();
                }
              }}
            />
          </label>

          {displayError ? (
            <div className="text-[12px] leading-snug text-destructive" role="alert">
              {displayError}
            </div>
          ) : (
            <div className="text-[11.5px] leading-relaxed text-faint-foreground">
              {t("settings.links.note")}
            </div>
          )}
        </div>

        <div className="mt-5 flex items-center justify-end gap-2">
          <Button type="button" variant="secondary" size="sm" onClick={onClose}>
            {t("common.cancel")}
            <kbd className="fd-kbd ml-1">Esc</kbd>
          </Button>
          <Button type="submit" variant="default" size="sm" disabled={saving}>
            {primaryLabel}
            <kbd className="fd-kbd ml-1 border-white/25 bg-white/15 text-primary-foreground shadow-none">
              {submitHint}
            </kbd>
          </Button>
        </div>
      </form>
    </div>
  );
}
