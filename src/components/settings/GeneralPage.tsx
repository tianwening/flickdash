import { useEffect, useState } from "react";
import { errorMessage, useI18n, type LocalePreference } from "../../i18n/i18n";
import { autostartSet, autostartStatus } from "../../ipc";
import { SUPPORTED_LOCALES } from "../../locales";
import { type Theme, type Material } from "../../settings/settings";
import type { MaterialStatus, Sensitivity } from "../../types";
import { Button } from "../ui/button";
import { Switch } from "../ui/switch";
import { HistorySwitch } from "./Controls";
import { HotkeyTrigger } from "./InlineTriggers";
import { SettingsGroup, SettingsRow } from "./SettingsGroup";

const SENSITIVITIES: Sensitivity[] = ["low", "medium", "high"];

interface Props {
  platform?: string;
  theme: Theme;
  material: Material;
  materialStatus: MaterialStatus | null;
  sensitivity: Sensitivity;
  historyEnabled: boolean;
  localePreference: LocalePreference;
  appliedHotkey?: string;
  onSaveHotkey?: (shortcut: string) => void;
  onRestoreDefaultHotkey?: () => void;
  changeTheme: (value: Theme) => void;
  onMaterialChange: (value: Material) => void;
  changeSensitivity: (value: Sensitivity) => void;
  changeHistoryEnabled: (enabled: boolean) => void;
  changeLocale: (value: LocalePreference) => void;
  initialAutostartEnabled?: boolean;
  initialAutostartError?: string | null;
}

export function GeneralPage({
  platform = "macos",
  theme,
  material,
  materialStatus,
  sensitivity,
  historyEnabled,
  localePreference,
  appliedHotkey,
  onSaveHotkey,
  onRestoreDefaultHotkey,
  changeTheme,
  onMaterialChange,
  changeSensitivity,
  changeHistoryEnabled,
  changeLocale,
  initialAutostartEnabled = false,
  initialAutostartError = null,
}: Props) {
  const { t } = useI18n();
  const [autostartEnabled, setAutostartEnabled] = useState(initialAutostartEnabled);
  const [autostartBusy, setAutostartBusy] = useState(false);
  const [autostartError, setAutostartError] = useState<string | null>(initialAutostartError);

  useEffect(() => {
    let cancelled = false;
    void autostartStatus()
      .then((res) => {
        if (!cancelled) {
          setAutostartEnabled(res.enabled);
          setAutostartError(null);
        }
      })
      .catch((err) => {
        if (!cancelled) setAutostartError(errorMessage(err));
      });
    return () => {
      cancelled = true;
    };
  }, []);

  const toggleAutostart = (checked: boolean) => {
    if (autostartBusy) return;
    setAutostartBusy(true);
    setAutostartError(null);
    void autostartSet(checked)
      .then((res) => {
        setAutostartEnabled(res.enabled);
      })
      .catch((err) => {
        setAutostartError(errorMessage(err));
      })
      .finally(() => {
        setAutostartBusy(false);
      });
  };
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
    <div className="space-y-5">
      <SettingsGroup title={t("settings.appearance.heading")}>
        <SettingsRow
          title={t("settings.theme.label")}
          description={t("settings.theme.desc")}
        >
          <div className="inline-flex items-center gap-0.5 rounded-control border border-border bg-sunken p-0.5">
            {themes.map((entry) => (
              <Button
                key={entry.id}
                type="button"
                size="xs"
                variant={theme === entry.id ? "default" : "ghost"}
                onClick={() => void changeTheme(entry.id)}
              >
                {entry.label}
              </Button>
            ))}
          </div>
        </SettingsRow>

        <SettingsRow
          title={t("settings.material.label")}
          description={t("settings.material.desc")}
        >
          <div className="inline-flex items-center gap-0.5 rounded-control border border-border bg-sunken p-0.5">
            {materials.map((entry) => (
              <Button
                key={entry.id}
                type="button"
                size="xs"
                variant={material === entry.id ? "default" : "ghost"}
                onClick={() => onMaterialChange(entry.id)}
              >
                {entry.label}
              </Button>
            ))}
          </div>
        </SettingsRow>

        <SettingsRow
          title={t("settings.language.label")}
          description={t("settings.language.desc")}
        >
          <div className="inline-flex items-center gap-0.5 rounded-control border border-border bg-sunken p-0.5">
            {languages.map((entry) => (
              <Button
                key={entry.id}
                type="button"
                size="xs"
                variant={localePreference === entry.id ? "default" : "ghost"}
                onClick={() => changeLocale(entry.id)}
              >
                {entry.label}
              </Button>
            ))}
          </div>
        </SettingsRow>

        {(materialStatus && !materialStatus.supported) ||
        materialStatus?.reason ||
        (materialStatus && materialStatus.effective !== material) ? (
          <div className="space-y-1 px-3.5 py-2.5 text-[12px] text-muted-foreground">
            {materialStatus && !materialStatus.supported ? (
              <p>{t("settings.material.unsupported")}</p>
            ) : null}
            {materialStatus?.reason ? <p>{materialStatus.reason}</p> : null}
            {materialStatus && materialStatus.effective !== material ? (
              <p>{t("settings.material.fallback")}</p>
            ) : null}
          </div>
        ) : null}
      </SettingsGroup>

      <SettingsGroup title={t("settings.search.heading")}>
        {onSaveHotkey ? (
          <SettingsRow
            title={t("settings.hotkey.toggleLabel")}
            description={t("settings.page.general.hotkeyDesc")}
          >
            <HotkeyTrigger
              value={appliedHotkey || null}
              platform={platform}
              onSave={(shortcut) => onSaveHotkey(shortcut)}
              onClear={() => onRestoreDefaultHotkey?.()}
            />
          </SettingsRow>
        ) : null}

        <SettingsRow
          title={t("settings.sensitivity.label")}
          description={t("settings.sensitivity.desc")}
        >
          <div className="inline-flex items-center gap-0.5 rounded-control border border-border bg-sunken p-0.5">
            {SENSITIVITIES.map((value) => (
              <Button
                key={value}
                type="button"
                size="xs"
                variant={sensitivity === value ? "default" : "ghost"}
                onClick={() => void changeSensitivity(value)}
              >
                {sensitivityText(value)}
              </Button>
            ))}
          </div>
        </SettingsRow>

        <SettingsRow
          title={t("settings.history.label")}
          description={t("settings.history.note")}
        >
          <HistorySwitch enabled={historyEnabled} onChange={changeHistoryEnabled} />
        </SettingsRow>

        <SettingsRow
          title={t("settings.autostart.label")}
          description={t("settings.autostart.note")}
        >
          <Switch
            checked={autostartEnabled}
            disabled={autostartBusy}
            onCheckedChange={(checked) => toggleAutostart(checked)}
          />
        </SettingsRow>

        {autostartError ? (
          <p className="px-3.5 py-2.5 text-[12px] text-destructive" role="alert">
            {autostartError}
          </p>
        ) : null}
      </SettingsGroup>
    </div>
  );
}
