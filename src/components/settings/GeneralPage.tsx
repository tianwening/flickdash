import { useEffect, useState } from "react";
import { RotateCcw } from "lucide-react";
import { errorMessage, useI18n, type LocalePreference } from "../../i18n/i18n";
import { autostartSet, autostartStatus } from "../../ipc";
import { SUPPORTED_LOCALES } from "../../locales";
import { type EscapeBehavior, type Material, type Theme } from "../../settings/settings";
import {
  DARK_THEME_MAP,
  DARK_THEME_PRESETS,
  LIGHT_THEME_MAP,
  LIGHT_THEME_PRESETS,
  type DarkThemePreset,
  type LightThemePreset,
} from "../../settings/themes";
import type { MaterialStatus, Sensitivity } from "../../types";
import {
  SegmentedControl,
  SettingsCard,
  SettingsFootnote,
  SettingsGroupTitle,
  SettingsIconButton,
  SettingsRowC,
  SettingsSelect,
  SettingsSwitch,
} from "./Controls";
import { HotkeyTrigger } from "./InlineTriggers";
import { MaterialThumb, ThemeSwatch, ThemeThumb } from "./ThemeThumbs";
import {
  SET_CMD_COLS,
  SET_CONFLICT,
  SET_THUMBS,
} from "./styles";

const SENSITIVITIES: Sensitivity[] = ["low", "medium", "high"];

interface Props {
  platform?: string;
  theme: Theme;
  lightThemePreset?: LightThemePreset;
  darkThemePreset?: DarkThemePreset;
  material: Material;
  materialStatus: MaterialStatus | null;
  highRefresh?: boolean;
  sensitivity: Sensitivity;
  escapeBehavior: EscapeBehavior;
  historyEnabled: boolean;
  localePreference: LocalePreference;
  appliedHotkey?: string;
  hotkeyError?: string | null;
  onSaveHotkey?: (shortcut: string) => void;
  onRestoreDefaultHotkey?: () => void;
  changeTheme: (value: Theme) => void;
  changeLightThemePreset?: (value: LightThemePreset) => void;
  changeDarkThemePreset?: (value: DarkThemePreset) => void;
  onMaterialChange: (value: Material) => void;
  changeHighRefresh?: (enabled: boolean) => void;
  changeSensitivity: (value: Sensitivity) => void;
  changeEscapeBehavior: (value: EscapeBehavior) => void;
  changeHistoryEnabled: (enabled: boolean) => void;
  changeLocale: (value: LocalePreference) => void;
  initialAutostartEnabled?: boolean;
  initialAutostartError?: string | null;
}

export function GeneralPage({
  platform = "macos",
  theme,
  lightThemePreset = "default",
  darkThemePreset = "default",
  material,
  materialStatus,
  highRefresh = false,
  sensitivity,
  escapeBehavior,
  historyEnabled,
  localePreference,
  appliedHotkey,
  hotkeyError = null,
  onSaveHotkey,
  onRestoreDefaultHotkey,
  changeTheme,
  changeLightThemePreset,
  changeDarkThemePreset,
  onMaterialChange,
  changeHighRefresh,
  changeSensitivity,
  changeEscapeBehavior,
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

  const languages: { value: LocalePreference; label: string }[] = [
    { value: "system", label: t("settings.language.system") },
    ...SUPPORTED_LOCALES.map((entry) => ({
      value: entry.code as LocalePreference,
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

  const materialWarning =
    (materialStatus && !materialStatus.supported) ||
    materialStatus?.reason ||
    (materialStatus && materialStatus.effective !== material);

  return (
    <>
      <SettingsCard>
        <SettingsRowC
          label={t("settings.autostart.label")}
          sub={
            autostartError ? (
              <span className={SET_CONFLICT} role="alert">
                {autostartError}
              </span>
            ) : undefined
          }
        >
          <SettingsSwitch
            checked={autostartEnabled}
            disabled={autostartBusy}
            ariaLabel={t("settings.autostart.label")}
            onCheckedChange={toggleAutostart}
          />
        </SettingsRowC>

        {onSaveHotkey ? (
          <SettingsRowC
            label={t("settings.hotkey.toggleLabel")}
            sub={hotkeyError ? <span className={SET_CONFLICT}>{hotkeyError}</span> : undefined}
          >
            <div className={SET_CMD_COLS}>
              <HotkeyTrigger
                value={appliedHotkey || null}
                platform={platform}
                conflict={hotkeyError}
                onSave={(shortcut) => onSaveHotkey(shortcut)}
                onClear={() => onRestoreDefaultHotkey?.()}
              />
              {onRestoreDefaultHotkey ? (
                <SettingsIconButton
                  title={t("settings.action.restoreDefaultHotkey")}
                  ariaLabel={t("settings.action.restoreDefaultHotkey")}
                  onClick={onRestoreDefaultHotkey}
                >
                  <RotateCcw size={13} aria-hidden="true" />
                </SettingsIconButton>
              ) : null}
            </div>
          </SettingsRowC>
        ) : null}
      </SettingsCard>

      <SettingsGroupTitle>{t("settings.appearance.heading")}</SettingsGroupTitle>
      <SettingsCard>
        <SettingsRowC label={t("settings.theme.label")} tall>
          <div className={SET_THUMBS}>
            <ThemeThumb
              kind="auto"
              selected={theme === "auto"}
              label={t("settings.theme.auto")}
              lightPreset={lightThemePreset}
              darkPreset={darkThemePreset}
              onClick={() => changeTheme("auto")}
            />
            <ThemeThumb
              kind="light"
              selected={theme === "light"}
              label={t("settings.theme.light")}
              lightPreset={lightThemePreset}
              darkPreset={darkThemePreset}
              onClick={() => changeTheme("light")}
            />
            <ThemeThumb
              kind="dark"
              selected={theme === "dark"}
              label={t("settings.theme.dark")}
              lightPreset={lightThemePreset}
              darkPreset={darkThemePreset}
              onClick={() => changeTheme("dark")}
            />
          </div>
        </SettingsRowC>

        {changeLightThemePreset ? (
          <SettingsRowC label={t("settings.theme.lightPreset")}>
            <SettingsSelect
              value={lightThemePreset}
              options={LIGHT_THEME_PRESETS.map((id) => ({
                value: id,
                label: t(LIGHT_THEME_MAP[id].labelKey),
              }))}
              ariaLabel={t("settings.theme.lightPreset")}
              leading={
                <ThemeSwatch
                  swatch={LIGHT_THEME_MAP[lightThemePreset].swatch}
                  accent={LIGHT_THEME_MAP[lightThemePreset].accent}
                />
              }
              onChange={(value) => changeLightThemePreset(value as LightThemePreset)}
            />
          </SettingsRowC>
        ) : null}

        {changeDarkThemePreset ? (
          <SettingsRowC label={t("settings.theme.darkPreset")}>
            <SettingsSelect
              value={darkThemePreset}
              options={DARK_THEME_PRESETS.map((id) => ({
                value: id,
                label: t(DARK_THEME_MAP[id].labelKey),
              }))}
              ariaLabel={t("settings.theme.darkPreset")}
              leading={
                <ThemeSwatch
                  swatch={DARK_THEME_MAP[darkThemePreset].swatch}
                  accent={DARK_THEME_MAP[darkThemePreset].accent}
                />
              }
              onChange={(value) => changeDarkThemePreset(value as DarkThemePreset)}
            />
          </SettingsRowC>
        ) : null}

        <SettingsRowC
          label={t("settings.material.label")}
          sub={t("settings.material.desc")}
          tall
        >
          <div className={SET_THUMBS}>
            <MaterialThumb
              kind="glass"
              selected={material === "glass"}
              label={t("settings.material.glass")}
              onClick={() => onMaterialChange("glass")}
            />
            <MaterialThumb
              kind="solid"
              selected={material === "solid"}
              label={t("settings.material.solid")}
              onClick={() => onMaterialChange("solid")}
            />
          </div>
        </SettingsRowC>

        <SettingsRowC label={t("settings.language.label")}>
          <SettingsSelect
            value={localePreference}
            options={languages}
            ariaLabel={t("settings.language.label")}
            onChange={(value) => changeLocale(value as LocalePreference)}
          />
        </SettingsRowC>

        {platform === "macos" && changeHighRefresh ? (
          <SettingsRowC
            label={t("settings.highRefresh.label")}
            sub={t("settings.highRefresh.desc")}
          >
            <SettingsSwitch
              checked={highRefresh}
              ariaLabel={t("settings.highRefresh.label")}
              onCheckedChange={changeHighRefresh}
            />
          </SettingsRowC>
        ) : null}
      </SettingsCard>

      {materialWarning ? (
        <SettingsFootnote>
          {materialStatus && !materialStatus.supported
            ? t("settings.material.unsupported")
            : materialStatus?.reason
              ? materialStatus.reason
              : t("settings.material.fallback")}
        </SettingsFootnote>
      ) : null}

      <SettingsGroupTitle>{t("settings.search.heading")}</SettingsGroupTitle>
      <SettingsCard>
        <SettingsRowC
          label={t("settings.sensitivity.label")}
          sub={t("settings.sensitivity.desc")}
        >
          <SegmentedControl
            value={sensitivity}
            ariaLabel={t("settings.sensitivity.label")}
            options={SENSITIVITIES.map((value) => ({
              value,
              label: sensitivityText(value),
            }))}
            onChange={(value) => changeSensitivity(value)}
          />
        </SettingsRowC>

        <SettingsRowC
          label={t("settings.history.label")}
          sub={t("settings.history.note")}
        >
          <SettingsSwitch
            checked={historyEnabled}
            ariaLabel={t("settings.history.label")}
            onCheckedChange={changeHistoryEnabled}
          />
        </SettingsRowC>

        <SettingsRowC
          label={t("settings.escapeBehavior.label")}
          sub={t("settings.escapeBehavior.desc")}
        >
          <SettingsSelect
            value={escapeBehavior}
            ariaLabel={t("settings.escapeBehavior.label")}
            options={[
              { value: "clear-or-back", label: t("settings.escapeBehavior.clearOrBack") },
              { value: "navigate-back", label: t("settings.escapeBehavior.navigateBack") },
              { value: "close-window", label: t("settings.escapeBehavior.closeWindow") },
            ]}
            onChange={(value) => changeEscapeBehavior(value as EscapeBehavior)}
          />
        </SettingsRowC>
      </SettingsCard>
    </>
  );
}
