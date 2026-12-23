import { useI18n, type LocalePreference } from "../../i18n";
import { SUPPORTED_LOCALES } from "../../locales";
import { type Theme, type Material } from "../../settings";
import type { MaterialStatus, Sensitivity } from "../../types";
import { LocalTools } from '../LocalTools';
import { HistorySwitch } from "./Controls";

const SENSITIVITIES: Sensitivity[] = ["low", "medium", "high"];

interface Props {
  theme: Theme;
  material: Material;
  materialStatus: MaterialStatus | null;
  sensitivity: Sensitivity;
  historyEnabled: boolean;
  localePreference: LocalePreference;
  changeTheme: (value: Theme) => void;
  onMaterialChange: (value: Material) => void;
  changeSensitivity: (value: Sensitivity) => void;
  changeHistoryEnabled: (enabled: boolean) => void;
  changeLocale: (value: LocalePreference) => void;
}

export function GeneralPage({
  theme,
  material,
  materialStatus,
  sensitivity,
  historyEnabled,
  localePreference,
  changeTheme,
  onMaterialChange,
  changeSensitivity,
  changeHistoryEnabled,
  changeLocale,
}: Props) {
  const { t } = useI18n();
  const themes: { id: Theme; label: string }[] = [
    { id: "auto", label: t("settings.theme.auto") },
    { id: "light", label: t("settings.theme.light") },
    { id: "dark", label: t("settings.theme.dark") },
  ];
  const materials: { id: Material; label: string }[] = [
    { id: "glass", label: t("settings.material.glass") },
    { id: "solid", label: t("settings.material.solid") },
  ];
  const languages: { id: LocalePreference; label: string }[] = [
    { id: "system", label: t("settings.language.system") },
    ...SUPPORTED_LOCALES.map((entry) => ({
      id: entry.code as LocalePreference,
      label: entry.displayName,
    })),
  ];
  const sensitivityText = (value: Sensitivity) => {
    switch (value) {
      case "low":
        return t("settings.sensitivity.low");
      case "high":
        return t("settings.sensitivity.high");
      default:
        return t("settings.sensitivity.medium");
    }
  };
  return (
    <>
      <section className="settings-section">
        <h2>{t("settings.appearance.heading")}</h2>
        <div className="settings-row">
          <span className="settings-label">{t("settings.theme.label")}</span>
          <div className="segmented">
            {themes.map((entry) => (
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
          <span className="settings-label">{t("settings.material.label")}</span>
          <div className="segmented">
            {materials.map((entry) => (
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
        <div className="settings-row">
          <span className="settings-label">{t("settings.language.label")}</span>
          <div className="segmented">
            {languages.map((entry) => (
              <button
                key={entry.id}
                type="button"
                className={localePreference === entry.id ? "segment active" : "segment"}
                onClick={() => changeLocale(entry.id)}
              >
                {entry.label}
              </button>
            ))}
          </div>
        </div>
        {materialStatus && !materialStatus.supported ? (
          <p className="settings-note">{t("settings.material.unsupported")}</p>
        ) : null}
        {materialStatus?.reason ? (
          <p className="settings-note">{materialStatus.reason}</p>
        ) : null}
        {materialStatus && materialStatus.effective !== material ? (
          <p className="settings-note">{t("settings.material.fallback")}</p>
        ) : null}
      </section>
      <section className="settings-section">
        <h2>{t("settings.search.heading")}</h2>
        <div className="settings-row">
          <span className="settings-label">{t("settings.sensitivity.label")}</span>
          <div className="segmented">
            {SENSITIVITIES.map((value) => (
              <button
                key={value}
                type="button"
                className={sensitivity === value ? "segment active" : "segment"}
                onClick={() => void changeSensitivity(value)}
              >
                {sensitivityText(value)}
              </button>
            ))}
          </div>
        </div>
        <div className="settings-row">
          <span className="settings-label">{t("settings.history.label")}</span>
          <HistorySwitch enabled={historyEnabled} onChange={changeHistoryEnabled} />
        </div>
        <p className="settings-note">{t("settings.history.note")}</p>
      </section>
      <LocalTools />
    </>
  );
}
