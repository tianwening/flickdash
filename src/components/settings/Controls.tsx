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
  return (
    <>
      <button type="button" className="button primary" onClick={() => onSave()} disabled={saving}>
        {editing ? "保存" : "添加"}
      </button>
      {editing ? (
        <button type="button" className="button" onClick={() => onCancel()}>
          取消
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
  return (
    <span className="list-actions">
      <button type="button" className="button ghost" onClick={() => onEdit()}>
        编辑
      </button>
      <button type="button" className="button ghost" onClick={() => onRemove()}>
        删除
      </button>
    </span>
  );
}
