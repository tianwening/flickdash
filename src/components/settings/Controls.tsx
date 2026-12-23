import { useI18n } from "../../i18n";

interface HistorySwitchProps {
  enabled: boolean;
  onChange: (enabled: boolean) => void;
}

export function HistorySwitch({ enabled, onChange }: HistorySwitchProps) {
  return (
    <button
      type="button"
      className={enabled ? "switch on" : "switch"}
      role="switch"
      aria-checked={enabled}
      onClick={() => onChange(!enabled)}
    >
      <span className="switch-knob" />
    </button>
  );
}

interface EditorButtonsProps {
  editing: boolean;
  saving: boolean;
  onSave: () => void;
  onCancel: () => void;
}

export function EditorButtons({ editing, saving, onSave, onCancel }: EditorButtonsProps) {
  const { t } = useI18n();
  return (
    <>
      <button type="button" className="button primary" onClick={() => onSave()} disabled={saving}>
        {editing ? t("common.save") : t("common.add")}
      </button>
      {editing ? (
        <button type="button" className="button" onClick={() => onCancel()}>
          {t("common.cancel")}
        </button>
      ) : null}
    </>
  );
}

interface EntryActionsProps {
  onEdit: () => void;
  onRemove: () => void;
}

export function EntryActions({ onEdit, onRemove }: EntryActionsProps) {
  const { t } = useI18n();
  return (
    <span className="list-actions">
      <button type="button" className="button ghost" onClick={() => onEdit()}>
        {t("common.edit")}
      </button>
      <button type="button" className="button ghost" onClick={() => onRemove()}>
        {t("common.delete")}
      </button>
    </span>
  );
}
