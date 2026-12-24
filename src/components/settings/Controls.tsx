import { useI18n } from "../../i18n/i18n";
import { Button } from "../ui/button";
import { Switch } from "../ui/switch";

interface HistorySwitchProps {
  enabled: boolean;
  onChange: (enabled: boolean) => void;
}

export function HistorySwitch({ enabled, onChange }: HistorySwitchProps) {
  return (
    <Switch
      checked={enabled}
      onCheckedChange={(checked) => onChange(checked)}
    />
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
      <Button type="button" variant="default" size="sm" onClick={() => onSave()} disabled={saving}>
        {editing ? t("common.save") : t("common.add")}
      </Button>
      {editing ? (
        <Button type="button" variant="secondary" size="sm" onClick={() => onCancel()}>
          {t("common.cancel")}
        </Button>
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
    <span className="inline-flex items-center gap-1">
      <Button type="button" variant="ghost" size="xs" onClick={() => onEdit()}>
        {t("common.edit")}
      </Button>
      <Button type="button" variant="ghost" size="xs" onClick={() => onRemove()}>
        {t("common.delete")}
      </Button>
    </span>
  );
}
