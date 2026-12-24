import { useEffect, useState } from "react";
import { errorMessage, useI18n, type LocalePreference } from "../../i18n";
import { autostartSet, autostartStatus } from "../../ipc";
import { SUPPORTED_LOCALES } from "../../locales";
import { type Theme, type Material } from "../../settings";
import type { MaterialStatus, Sensitivity } from "../../types";
import { LocalTools } from '../LocalTools';
import { Button } from "../ui/button";
import { Card } from "../ui/card";
import { Switch } from "../ui/switch";
import { HistorySwitch } from "./Controls";
import { SettingsPageHeader } from "./SettingsPageHeader";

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
  initialAutostartEnabled?: boolean;
  initialAutostartError?: string | null;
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
    <div className="space-y-4">
      <Card className="space-y-3 p-3.5">
        <SettingsPageHeader title={t("settings.appearance.heading")} />
        <div className="flex items-center justify-between gap-3">
          <span className="text-[13px] text-foreground">{t("settings.theme.label")}</span>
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
        </div>
        <div className="flex items-center justify-between gap-3">
          <span className="text-[13px] text-foreground">{t("settings.material.label")}</span>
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
        </div>
        <div className="flex items-center justify-between gap-3">
          <span className="text-[13px] text-foreground">{t("settings.language.label")}</span>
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
        </div>
        {materialStatus && !materialStatus.supported ? (
          <p className="text-[12px] text-muted-foreground">{t("settings.material.unsupported")}</p>
        ) : null}
        {materialStatus?.reason ? (
          <p className="text-[12px] text-muted-foreground">{materialStatus.reason}</p>
        ) : null}
        {materialStatus && materialStatus.effective !== material ? (
          <p className="text-[12px] text-muted-foreground">{t("settings.material.fallback")}</p>
        ) : null}
      </Card>
      <Card className="space-y-3 p-3.5">
        <SettingsPageHeader title={t("settings.search.heading")} />
        <div className="flex items-center justify-between gap-3">
          <span className="text-[13px] text-foreground">{t("settings.sensitivity.label")}</span>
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
        </div>
        <div className="flex items-center justify-between gap-3">
          <span className="text-[13px] text-foreground">{t("settings.history.label")}</span>
          <HistorySwitch enabled={historyEnabled} onChange={changeHistoryEnabled} />
        </div>
        <p className="text-[12px] text-muted-foreground">{t("settings.history.note")}</p>
        <div className="flex items-center justify-between gap-3">
          <span className="text-[13px] text-foreground">{t("settings.autostart.label")}</span>
          <Switch
            checked={autostartEnabled}
            disabled={autostartBusy}
            onCheckedChange={(checked) => toggleAutostart(checked)}
          />
        </div>
        <p className="text-[12px] text-muted-foreground">{t("settings.autostart.note")}</p>
        {autostartError ? (
          <p className="text-[12px] text-destructive" role="alert">
            {autostartError}
          </p>
        ) : null}
      </Card>
      <LocalTools />
    </div>
  );
}
