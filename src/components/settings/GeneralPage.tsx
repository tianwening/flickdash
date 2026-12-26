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
  ThumbOption,
} from "./Controls";
import { HotkeyTrigger } from "./InlineTriggers";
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
            <ThumbOption
              selected={theme === "auto"}
              label={t("settings.theme.auto")}
              picClass="auto"
              onClick={() => changeTheme("auto")}
            />
            <ThumbOption
              selected={theme === "light"}
              label={t("settings.theme.light")}
              picClass="light"
              onClick={() => changeTheme("light")}
            />
            <ThumbOption
              selected={theme === "dark"}
              label={t("settings.theme.dark")}
              picClass="dark"
              onClick={() => changeTheme("dark")}
            />
          </div>
        </SettingsRowC>

        {changeLightThemePreset ? (
          <SettingsRowC label={t("settings.theme.lightPreset")}>
            <div
              className="flex flex-wrap items-center justify-end gap-1.5"
              role="group"
              aria-label={t("settings.theme.lightPreset")}
            >
              {LIGHT_THEME_PRESETS.map((id) => {
                const preset = LIGHT_THEME_MAP[id];
                const active = lightThemePreset === id;
                const label = t(preset.labelKey);
                return (
                  <button
                    key={id}
                    type="button"
                    aria-label={label}
                    aria-pressed={active}
                    title={label}
                    onClick={() => changeLightThemePreset(id)}
                    className={`relative flex h-6 w-6 shrink-0 items-center justify-center rounded-full border transition focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-primary/50 ${
                      active
                        ? "scale-105 border-primary ring-2 ring-primary/25"
                        : "border-foreground/15 hover:scale-105 hover:border-foreground/35"
                    }`}
                    style={{ backgroundColor: preset.swatch }}
                  >
                    <span
                      className="h-2 w-2 rounded-full"
                      style={{ backgroundColor: preset.accent }}
                      aria-hidden="true"
                    />
                  </button>
                );
              })}
            </div>
          </SettingsRowC>
        ) : null}

        {changeDarkThemePreset ? (
          <SettingsRowC label={t("settings.theme.darkPreset")}>
            <div
              className="flex flex-wrap items-center justify-end gap-1.5"
              role="group"
              aria-label={t("settings.theme.darkPreset")}
            >
              {DARK_THEME_PRESETS.map((id) => {
                const preset = DARK_THEME_MAP[id];
                const active = darkThemePreset === id;
                const label = t(preset.labelKey);
                return (
                  <button
                    key={id}
                    type="button"
                    aria-label={label}
                    aria-pressed={active}
                    title={label}
                    onClick={() => changeDarkThemePreset(id)}
                    className={`relative flex h-6 w-6 shrink-0 items-center justify-center rounded-full border transition focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-primary/50 ${
                      active
                        ? "scale-105 border-primary ring-2 ring-primary/25"
                        : "border-foreground/15 hover:scale-105 hover:border-foreground/35"
                    }`}
                    style={{ backgroundColor: preset.swatch }}
                  >
                    <span
                      className="h-2 w-2 rounded-full"
                      style={{ backgroundColor: preset.accent }}
                      aria-hidden="true"
                    />
                  </button>
                );
              })}
            </div>
          </SettingsRowC>
        ) : null}

        <SettingsRowC
          label={t("settings.material.label")}
          sub={t("settings.material.desc")}
          tall
        >
          <div className={SET_THUMBS}>
            <ThumbOption
              selected={material === "glass"}
              label={t("settings.material.glass")}
              picClass="glass"
              onClick={() => onMaterialChange("glass")}
            />
            <ThumbOption
              selected={material === "solid"}
              label={t("settings.material.solid")}
              picClass="solid"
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
