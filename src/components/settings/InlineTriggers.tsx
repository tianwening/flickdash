import { useEffect, useRef, useState } from "react";
import { X } from "lucide-react";
import { shortcutFromKeyEvent } from "../../settings/commandHotkeys";
import { useI18n } from "../../i18n/i18n";
import { formatShortcut } from "../../settings/settings";

interface AliasTriggerProps {
  value: string | null;
  onSave: (next: string) => void | Promise<void>;
  onClear: () => void | Promise<void>;
  disabled?: boolean;
  ariaLabel?: string;
}

export function AliasTrigger({
  value,
  onSave,
  onClear,
  disabled = false,
  ariaLabel,
}: AliasTriggerProps) {
  const { t } = useI18n();
  const [editing, setEditing] = useState(false);
  const [draft, setDraft] = useState(value ?? "");
  const inputRef = useRef<HTMLInputElement>(null);
  const cancelledRef = useRef(false);

  useEffect(() => {
    if (!editing) {
      setDraft(value ?? "");
    }
  }, [editing, value]);

  useEffect(() => {
    if (editing) {
      cancelledRef.current = false;
      inputRef.current?.focus();
      inputRef.current?.select();
    }
  }, [editing]);

  const commit = () => {
    if (cancelledRef.current) {
      cancelledRef.current = false;
      setEditing(false);
      return;
    }
    const trimmed = draft.trim();
    setEditing(false);
    if (!trimmed) {
      if (value) void onClear();
      return;
    }
    if (trimmed !== value) {
      void onSave(trimmed);
    }
  };

  if (editing) {
    return (
      <input
        ref={inputRef}
        type="text"
        className="h-7 w-[112px] rounded-[7px] border border-border-strong bg-sunken px-2 text-[12.5px] text-foreground focus:outline-none"
        value={draft}
        placeholder={t("settings.trigger.aliasPlaceholder")}
        aria-label={ariaLabel ?? t("settings.trigger.alias")}
        onChange={(event) => setDraft(event.target.value)}
        onBlur={commit}
        onKeyDown={(event) => {
          if (event.nativeEvent.isComposing) return;
          if (event.key === "Enter") {
            event.preventDefault();
            event.stopPropagation();
            commit();
          } else if (event.key === "Escape") {
            event.preventDefault();
            event.stopPropagation();
            cancelledRef.current = true;
            setDraft(value ?? "");
            setEditing(false);
          }
        }}
      />
    );
  }

  if (value) {
    return (
      <span className="group/trigger inline-flex items-center gap-1">
        <button
          type="button"
          disabled={disabled}
          className="rounded-[6px] px-1.5 py-0.5 font-mono text-[12.5px] text-foreground transition-colors hover:bg-sunken disabled:opacity-50"
          aria-label={ariaLabel ?? t("settings.trigger.alias")}
          onClick={() => setEditing(true)}
        >
          {value}
        </button>
        <button
          type="button"
          disabled={disabled}
          className="inline-flex h-4 w-4 items-center justify-center rounded text-faint-foreground opacity-0 transition-opacity hover:bg-sunken hover:text-foreground group-hover/trigger:opacity-100 focus:opacity-100 disabled:opacity-0"
          aria-label={t("settings.trigger.clear")}
          onClick={() => void onClear()}
        >
          <X size={11} aria-hidden="true" />
        </button>
      </span>
    );
  }

  return (
    <button
      type="button"
      disabled={disabled}
      className="rounded-[6px] px-1.5 py-0.5 text-[12.5px] text-faint-foreground transition-colors hover:bg-sunken hover:text-foreground disabled:opacity-50"
      aria-label={ariaLabel ?? t("settings.trigger.alias")}
      onClick={() => setEditing(true)}
    >
      {t("settings.trigger.alias")}
    </button>
  );
}

interface HotkeyTriggerProps {
  value: string | null;
  platform: string;
  conflict?: string | null;
  onSave: (shortcut: string) => void | Promise<void>;
  onClear: () => void | Promise<void>;
  disabled?: boolean;
  ariaLabel?: string;
}

export function HotkeyTrigger({
  value,
  platform,
  conflict = null,
  onSave,
  onClear,
  disabled = false,
  ariaLabel,
}: HotkeyTriggerProps) {
  const { t } = useI18n();
  const [recording, setRecording] = useState(false);
  const buttonRef = useRef<HTMLButtonElement>(null);

  useEffect(() => {
    if (!recording) return;
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.isComposing) return;
      if (event.key === "Escape") {
        event.preventDefault();
        event.stopPropagation();
        setRecording(false);
        return;
      }
      if ((event.key === "Backspace" || event.key === "Delete") && !event.metaKey && !event.ctrlKey && !event.altKey) {
        event.preventDefault();
        event.stopPropagation();
        setRecording(false);
        if (value) void onClear();
        return;
      }
      const recorded = shortcutFromKeyEvent(event);
      if (!recorded) return;
      event.preventDefault();
      event.stopPropagation();
      setRecording(false);
      void onSave(recorded);
    };
    window.addEventListener("keydown", onKeyDown, true);
    return () => window.removeEventListener("keydown", onKeyDown, true);
  }, [onClear, onSave, recording, value]);

  if (recording) {
    return (
      <button
        ref={buttonRef}
        type="button"
        className="rounded-[6px] bg-sunken px-2 py-0.5 text-[12px] font-medium text-primary"
        onBlur={() => setRecording(false)}
        onClick={() => setRecording(false)}
      >
        {t("settings.trigger.recording")}
      </button>
    );
  }

  if (value) {
    return (
      <span className="group/trigger inline-flex items-center gap-1">
        <button
          ref={buttonRef}
          type="button"
          disabled={disabled}
          title={conflict ?? undefined}
          className={
            conflict
              ? "rounded-[6px] px-1.5 py-0.5 font-mono text-[12.5px] font-medium text-destructive transition-colors hover:bg-sunken disabled:opacity-50"
              : "rounded-[6px] px-1.5 py-0.5 font-mono text-[12.5px] text-foreground transition-colors hover:bg-sunken disabled:opacity-50"
          }
          aria-label={ariaLabel ?? t("settings.trigger.addHotkey")}
          onClick={() => setRecording(true)}
        >
          {formatShortcut(value, platform)}
        </button>
        <button
          type="button"
          disabled={disabled}
          className="inline-flex h-4 w-4 items-center justify-center rounded text-faint-foreground opacity-0 transition-opacity hover:bg-sunken hover:text-foreground group-hover/trigger:opacity-100 focus:opacity-100 disabled:opacity-0"
          aria-label={t("settings.trigger.clear")}
          onClick={() => void onClear()}
        >
          <X size={11} aria-hidden="true" />
        </button>
      </span>
    );
  }

  return (
    <button
      ref={buttonRef}
      type="button"
      disabled={disabled}
      className="rounded-[6px] px-1.5 py-0.5 text-[12.5px] text-faint-foreground transition-colors hover:bg-sunken hover:text-foreground disabled:opacity-50"
      aria-label={ariaLabel ?? t("settings.trigger.addHotkey")}
      onClick={() => setRecording(true)}
    >
      {t("settings.trigger.addHotkey")}
    </button>
  );
}
