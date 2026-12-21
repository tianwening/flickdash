import { sensitivityLabel, type Theme, type Material } from "../../settings";
import type { MaterialStatus, Sensitivity } from "../../types";
import { LocalTools } from '../LocalTools';
import { HistorySwitch } from "./Controls";

const SENSITIVITIES: Sensitivity[] = ["low", "medium", "high"];
const THEMES: { id: Theme; label: string }[] = [
  { id: "auto", label: "跟随系统" },
  { id: "light", label: "浅色" },
  { id: "dark", label: "深色" },
];

const MATERIALS: { id: Material; label: string }[] = [
  { id: "glass", label: "毛玻璃" },
  { id: "solid", label: "实色" },
];

interface Props {
  theme: Theme;
  material: Material;
  materialStatus: MaterialStatus | null;
  sensitivity: Sensitivity;
  historyEnabled: boolean;
  changeTheme: (value: Theme) => void;
  onMaterialChange: (value: Material) => void;
  changeSensitivity: (value: Sensitivity) => void;
  changeHistoryEnabled: (enabled: boolean) => void;
}

export function GeneralPage({
  theme,
  material,
  materialStatus,
  sensitivity,
  historyEnabled,
  changeTheme,
  onMaterialChange,
  changeSensitivity,
  changeHistoryEnabled,
}: Props) {
  return (
    <>
      <section className="settings-section">
        <h2>外观</h2>
        <div className="settings-row">
          <span className="settings-label">主题</span>
          <div className="segmented">
            {THEMES.map((entry) => (
              <button
                key={entry.id}
                type="button"
                className={theme === entry.id ? "segment active" : "segment"}
                onClick={() => void changeTheme(entry.id)}
              >
                {entry.label}
              </button>
            ))}
          </div>
        </div>
        <div className="settings-row">
          <span className="settings-label">材质</span>
          <div className="segmented">
            {MATERIALS.map((entry) => (
              <button
                key={entry.id}
                type="button"
                className={material === entry.id ? "segment active" : "segment"}
                onClick={() => onMaterialChange(entry.id)}
              >
                {entry.label}
              </button>
            ))}
          </div>
        </div>
        {materialStatus && !materialStatus.supported ? (
          <p className="settings-note">此系统没有可用的桌面材质，已使用实色面板。</p>
        ) : null}
        {materialStatus?.reason ? (
          <p className="settings-note">{materialStatus.reason}</p>
        ) : null}
        {materialStatus && materialStatus.effective !== material ? (
          <p className="settings-note">毛玻璃没有生效，当前使用实色面板。</p>
        ) : null}
      </section>
      <section className="settings-section">
        <h2>搜索</h2>
        <div className="settings-row">
          <span className="settings-label">匹配灵敏度</span>
          <div className="segmented">
            {SENSITIVITIES.map((value) => (
              <button
                key={value}
                type="button"
                className={sensitivity === value ? "segment active" : "segment"}
                onClick={() => void changeSensitivity(value)}
              >
                {sensitivityLabel(value)}
              </button>
            ))}
          </div>
        </div>
        <div className="settings-row">
          <span className="settings-label">记录搜索历史</span>
          <HistorySwitch enabled={historyEnabled} onChange={changeHistoryEnabled} />
        </div>
        <p className="settings-note">关闭后不再记录新的搜索词，已有记录保留在「搜索历史」中。</p>
      </section>
      <LocalTools />
    </>
  );
}
