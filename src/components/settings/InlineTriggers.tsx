import { useEffect, useRef, useState } from "react";
import { shortcutFromKeyEvent } from "../../settings/commandHotkeys";
import { useI18n } from "../../i18n/i18n";
import { formatShortcutParts } from "../../settings/settings";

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
      <span className="sc-alias">
        <input
          ref={inputRef}
          type="text"
          value={draft}
          maxLength={24}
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
      </span>
    );
  }

  if (value) {
    return (
      <button
        type="button"
        disabled={disabled}
        className="sc-alias"
        aria-label={ariaLabel ?? t("settings.trigger.alias")}
        onClick={(event) => {
          event.stopPropagation();
          setEditing(true);
        }}
      >
        {value}
      </button>
    );
  }

  return (
    <button
      type="button"
      disabled={disabled}
      className="sc-alias empty"
      aria-label={ariaLabel ?? t("settings.trigger.alias")}
      onClick={(event) => {
        event.stopPropagation();
        setEditing(true);
      }}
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
        className="sc-hotkey rec"
        onBlur={() => setRecording(false)}
        onClick={(event) => {
          event.stopPropagation();
          setRecording(false);
        }}
      >
        {t("settings.trigger.recording")}
      </button>
    );
  }

  if (value) {
    const tokens = formatShortcutParts(value, platform);
    return (
      <button
        ref={buttonRef}
        type="button"
        disabled={disabled}
        title={conflict ?? undefined}
        className={`sc-hotkey${conflict ? " conflict" : ""}`}
        aria-label={ariaLabel ?? t("settings.trigger.addHotkey")}
        onClick={(event) => {
          event.stopPropagation();
          setRecording(true);
        }}
      >
        {tokens.map((token, idx) => (
          <kbd key={`${token}-${idx}`}>{token}</kbd>
        ))}
      </button>
    );
  }

  return (
    <button
      ref={buttonRef}
      type="button"
      disabled={disabled}
      className="sc-hotkey empty"
      aria-label={ariaLabel ?? t("settings.trigger.addHotkey")}
      onClick={(event) => {
        event.stopPropagation();
        setRecording(true);
      }}
    >
      {t("settings.trigger.addHotkey")}
    </button>
  );
}
