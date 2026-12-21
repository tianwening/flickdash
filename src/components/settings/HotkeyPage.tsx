import { formatShortcut, hotkeyDraftState } from "../../settings";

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
  const draftState = hotkeyDraftState(hotkeyDraft, appliedHotkey);

  return (
    <section className="settings-section">
      <h2>全局快捷键</h2>
      <div className="settings-row">
        <span className="settings-label">呼出面板</span>
        <input
          value={hotkeyDraft}
          onChange={(event) => setHotkeyDraft(event.target.value)}
          onKeyDown={(event) => {
            if (event.key === "Enter" && !event.nativeEvent.isComposing) {
              event.preventDefault();
              void applyHotkey();
            }
          }}
          aria-label="全局快捷键"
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
          {applying ? "应用中…" : "应用"}
        </button>
      </div>
      {draftState.hint ? <div className="settings-hint">{draftState.hint}</div> : null}
      <div className="settings-row">
        <span className="settings-label">当前生效</span>
        <span className="shortcut-display">{formatShortcut(appliedHotkey, platform)}</span>
        <button type="button" className="button" onClick={() => void restoreDefaultHotkey()}>
          恢复默认
        </button>
      </div>
      <p className="settings-note">
        写入格式：修饰键 + 主键，例如 ctrl+alt+space。新快捷键注册成功后才会保存；若被其他应用占用，原快捷键继续有效。
      </p>
    </section>
  );
}
