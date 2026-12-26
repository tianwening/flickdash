import { ExternalLink, RefreshCw, SunMoon } from "lucide-react";
import { useI18n } from "../i18n/i18n";
import type { PowerToysStatus } from "../ipc";
import {
  POWERTOYS_LIGHT_SWITCH_MODES,
  type PowerToysLightSwitchMode,
  type PowerToysLightSwitchStatus,
  type PowerToysModuleEntry,
} from "../lib/integrationsLogic";
import { BuiltinIcon } from "./icons/BuiltinIcons";
import { SegmentedControl, SettingsButton, SettingsSwitch } from "./settings/Controls";

interface PowerToysViewProps {
  status: PowerToysStatus | null;
  lightSwitch: PowerToysLightSwitchStatus;
  modules: readonly PowerToysModuleEntry[];
  loading: boolean;
  busyId: string | null;
  onRefresh: () => void;
  onOpenDownload: (url: string) => void;
  onToggleLightSwitch: () => void;
  onSetLightSwitchMode: (mode: PowerToysLightSwitchMode) => void;
  onToggleModule: (moduleId: string, enabled: boolean) => void;
}

export function PowerToysView({
  status,
  lightSwitch,
  modules,
  loading,
  busyId,
  onRefresh,
  onOpenDownload,
  onToggleLightSwitch,
  onSetLightSwitchMode,
  onToggleModule,
}: PowerToysViewProps) {
  const { t } = useI18n();

  if (!status || loading) {
    return (
      <div className="flex flex-1 items-center justify-center px-6 py-12 text-[13px] text-muted-foreground">
        {t("powertoys.loading")}
      </div>
    );
  }

  if (!status.supported) {
    return (
      <div className="flex flex-col items-center justify-center gap-3 px-6 py-12 text-center">
        <BuiltinIcon name="powertoys" size={38} />
        <div className="text-[14px] font-medium text-foreground">
          {t("powertoys.windowsOnlyTitle")}
        </div>
        <div className="max-w-[380px] text-[12px] text-muted-foreground">
          {t("powertoys.windowsOnlyDesc")}
        </div>
      </div>
    );
  }

  if (!status.installed) {
    return (
      <div className="flex flex-col items-center justify-center gap-3 px-6 py-12 text-center">
        <BuiltinIcon name="powertoys" size={38} />
        <div className="text-[14px] font-medium text-foreground">
          {t("powertoys.notInstalledTitle")}
        </div>
        <div className="max-w-[400px] text-[12px] text-muted-foreground">
          {t("powertoys.notInstalledDesc")}
        </div>
        <div className="mt-1 flex items-center gap-2">
          <SettingsButton onClick={() => onOpenDownload(status.downloadUrl)}>
            <span className="inline-flex items-center gap-1.5">
              <ExternalLink size={13} />
              {t("powertoys.installButton")}
            </span>
          </SettingsButton>
          <SettingsButton onClick={onRefresh}>
            <span className="inline-flex items-center gap-1.5">
              <RefreshCw size={13} />
              {t("powertoys.redetect")}
            </span>
          </SettingsButton>
        </div>
      </div>
    );
  }

  return (
    <div className="flex flex-col gap-3 px-3 pt-3 pb-[calc(var(--footer-h,44px)+12px)]">
      <section className="rounded-[10px] bg-elevated/70 p-3">
        <div className="mb-2.5 flex items-center justify-between gap-2">
          <div className="flex items-center gap-2">
            <SunMoon size={15} className="text-muted-foreground" />
            <div>
              <div className="text-[13px] font-medium text-foreground">
                {t("powertoys.lightSwitch.title")}
              </div>
              <div className="text-[11px] text-muted-foreground">
                {t("powertoys.lightSwitch.desc")}
              </div>
            </div>
          </div>
          <SettingsButton
            disabled={!status.hasLightSwitchCli || busyId === "light-switch-toggle"}
            onClick={onToggleLightSwitch}
          >
            {t("powertoys.lightSwitch.toggleNow")}
          </SettingsButton>
        </div>

        {status.hasLightSwitchCli ? (
          <SegmentedControl<PowerToysLightSwitchMode>
            value={lightSwitch.mode}
            ariaLabel={t("powertoys.lightSwitch.modeLabel")}
            options={POWERTOYS_LIGHT_SWITCH_MODES.map((mode) => ({
              value: mode.id,
              label: t(mode.labelKey),
            }))}
            onChange={onSetLightSwitchMode}
          />
        ) : (
          <div className="text-[12px] text-muted-foreground">
            {t("powertoys.lightSwitch.cliMissing")}
          </div>
        )}
      </section>

      <section className="rounded-[10px] bg-elevated/70 p-3">
        <div className="mb-2 flex items-center justify-between">
          <div className="text-[12px] font-medium text-muted-foreground">
            {t("powertoys.modules.title")}
          </div>
          <SettingsButton onClick={onRefresh}>
            <span className="inline-flex items-center gap-1">
              <RefreshCw size={12} />
              {t("powertoys.refresh")}
            </span>
          </SettingsButton>
        </div>
        {modules.length === 0 ? (
          <div className="py-2 text-[12px] text-muted-foreground">
            {t("powertoys.modules.empty")}
          </div>
        ) : (
          <div className="flex flex-col divide-y divide-border/50">
            {modules.map((mod) => (
              <div
                key={mod.id}
                className="flex items-center justify-between gap-3 py-2"
              >
                <div className="min-w-0 flex-1">
                  <div className="truncate text-[13px] font-medium text-foreground">
                    {mod.name}
                  </div>
                  <div className="truncate text-[11px] text-muted-foreground">
                    {mod.id}
                  </div>
                </div>
                <SettingsSwitch
                  checked={mod.enabled}
                  disabled={busyId === mod.id}
                  ariaLabel={mod.name}
                  onCheckedChange={(next) => onToggleModule(mod.id, next)}
                />
              </div>
            ))}
          </div>
        )}
      </section>
    </div>
  );
}
