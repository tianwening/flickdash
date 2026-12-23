import { useEffect, useState } from "react";
import {
  detectHotkeyConflict,
  shortcutFromKeyEvent,
  type CommandHotkeyBinding,
} from "../../commandHotkeys";
import { commandHotkeyClear, commandHotkeySave, commandHotkeysList } from "../../ipc";
import { useI18n } from "../../i18n";
import { formatShortcut, hotkeyDraftState } from "../../settings";

import { errorMessage } from "../../i18n";
import { SettingsPageHeader } from "./SettingsPageHeader";
import { SettingsTable, SettingsTableRow } from "./SettingsTable";
interface Props {
  platform: string;
  hotkeyDraft: string;
  appliedHotkey: string;
  applying: boolean;
  setHotkeyDraft: (value: string) => void;
  applyHotkey: () => void;
  restoreDefaultHotkey: () => void;
}

export function HotkeyPage({
  platform,
  hotkeyDraft,
  appliedHotkey,
  applying,
  setHotkeyDraft,
  applyHotkey,
  restoreDefaultHotkey,
}: Props) {
  const { t } = useI18n();
  const draftState = hotkeyDraftState(hotkeyDraft, appliedHotkey);
  const [bindings, setBindings] = useState<CommandHotkeyBinding[]>([]);
  const [cmdIdDraft, setCmdIdDraft] = useState("");
  const [cmdShortcutDraft, setCmdShortcutDraft] = useState("");
  const [cmdError, setCmdError] = useState<string | null>(null);

  useEffect(() => {
    void commandHotkeysList()
      .then(setBindings)
      .catch(() => setBindings([]));
  }, []);

  const conflict =
    cmdIdDraft.trim() && cmdShortcutDraft.trim()
      ? detectHotkeyConflict(cmdIdDraft.trim(), cmdShortcutDraft, appliedHotkey, bindings)
      : null;
  const columns = [
    { id: "command", label: t("settings.table.command"), grow: 2 },
    { id: "shortcut", label: t("settings.table.shortcut"), grow: 1 },
    { id: "actions", label: t("settings.table.actions") },
  ];

  const saveBinding = async () => {
    const commandId = cmdIdDraft.trim();
    if (!commandId) return;
    const err = detectHotkeyConflict(commandId, cmdShortcutDraft, appliedHotkey, bindings);
    if (err) {
      setCmdError(err);
      return;
    }
    try {
      const saved = await commandHotkeySave(commandId, cmdShortcutDraft);
      setBindings((prev) => [
        ...prev.filter((item) => item.command_id !== saved.command_id),
        saved,
      ]);
      setCmdIdDraft("");
      setCmdShortcutDraft("");
      setCmdError(null);
    } catch (error) {
      setCmdError(errorMessage(error));
    }
  };

  const clearBinding = async (commandId: string) => {
    try {
      await commandHotkeyClear(commandId);
      setBindings((prev) => prev.filter((item) => item.command_id !== commandId));
    } catch (error) {
      setCmdError(errorMessage(error));
    }
  };

  return (
    <>
      <section className="settings-section">
        <SettingsPageHeader
          title={t("settings.hotkey.globalHeading")}
          description={t("settings.hotkey.note", { example: "ctrl+alt+space" })}
          actions={
            <button type="button" className="button" onClick={() => void restoreDefaultHotkey()}>
              {t("common.restoreDefault")}
            </button>
          }
        />
        <div className="settings-row">
          <span className="settings-label">{t("settings.hotkey.toggleLabel")}</span>
          <input
            value={hotkeyDraft}
            onChange={(event) => setHotkeyDraft(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === "Enter" && !event.nativeEvent.isComposing) {
                event.preventDefault();
                void applyHotkey();
              }
            }}
            aria-label={t("settings.hotkey.globalAria")}
            placeholder="ctrl+alt+space"
            spellCheck={false}
            autoComplete="off"
          />
          <button
            type="button"
            className="button primary"
            onClick={() => void applyHotkey()}
            disabled={applying || !draftState.dirty}
          >
            {applying ? t("common.applying") : t("common.apply")}
          </button>
        </div>
        {draftState.hint ? <div className="settings-hint">{draftState.hint}</div> : null}
        <div className="settings-row">
          <span className="settings-label">{t("settings.hotkey.currentLabel")}</span>
          <span className="shortcut-display">{formatShortcut(appliedHotkey, platform)}</span>
        </div>
      </section>

      <section className="settings-section">
        <SettingsPageHeader title={t("settings.hotkey.commandHeading")} />
        <div className="settings-row">
          <input
            value={cmdIdDraft}
            onChange={(event) => setCmdIdDraft(event.target.value)}
            aria-label={t("settings.hotkey.commandIdAria")}
            placeholder="app:notes"
            spellCheck={false}
            autoComplete="off"
          />
          <input
            value={cmdShortcutDraft}
            onChange={(event) => {
              setCmdShortcutDraft(event.target.value);
              setCmdError(null);
            }}
            onKeyDown={(event) => {
              if (event.nativeEvent.isComposing) return;
              const recorded = shortcutFromKeyEvent(event);
              if (recorded) {
                event.preventDefault();
                setCmdShortcutDraft(recorded);
                setCmdError(null);
              }
            }}
            aria-label={t("settings.hotkey.recordAria")}
            placeholder={t("settings.hotkey.recordPlaceholder")}
            spellCheck={false}
            autoComplete="off"
          />
          <button
            type="button"
            className="button"
            onClick={() => void saveBinding()}
            disabled={!cmdIdDraft.trim() || !cmdShortcutDraft.trim() || Boolean(conflict)}
          >
            {t("common.save")}
          </button>
        </div>
        {conflict || cmdError ? (
          <div className="settings-hint">{conflict ?? cmdError}</div>
        ) : null}
      </section>

      <section className="settings-section">
        <SettingsPageHeader title={t("settings.hotkey.listHeading")} />
        {bindings.length === 0 ? (
          <div className="settings-empty">{t("settings.hotkey.commandHeading")}</div>
        ) : (
          <SettingsTable columns={columns} ariaLabel={t("settings.hotkey.listHeading")}>
            {bindings.map((binding) => (
              <SettingsTableRow key={binding.command_id} columns={columns}>
                <span className="list-title">{binding.command_id}</span>
                <span className="shortcut-display">{formatShortcut(binding.shortcut, platform)}</span>
                <span className="list-actions">
                  <button
                    type="button"
                    className="button ghost"
                    onClick={() => void clearBinding(binding.command_id)}
                  >
                    {t("common.clear")}
                  </button>
                </span>
              </SettingsTableRow>
            ))}
          </SettingsTable>
        )}
      </section>
    </>
  );
}
