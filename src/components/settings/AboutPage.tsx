import { useI18n } from "../../i18n/i18n";
import { formatShortcut } from "../../settings/settings";
import type { Diagnostics } from "../../types";
import { SettingsGroup, SettingsRow } from "./SettingsGroup";

interface Props {
  platform: string;
  diagnosticsInfo: Diagnostics | null;
  defaultHotkey: string;
}

export function AboutPage({
  platform,
  diagnosticsInfo,
  defaultHotkey,
}: Props) {
  const { t } = useI18n();
  const latencyText =
    diagnosticsInfo?.lastReadyMs != null
      ? `${diagnosticsInfo.lastReadyMs.toFixed(1)} ms${
          diagnosticsInfo.readyFailures
            ? t("settings.about.readyFailures", { count: diagnosticsInfo.readyFailures })
            : ""
        }`
      : t("settings.about.noSamples");
  return (
    <div className="space-y-5">
      <SettingsGroup title="Flickdash">
        <SettingsRow title={t("settings.about.version")}>
          <span className="font-mono text-[12.5px] text-muted-foreground">
            {diagnosticsInfo?.version ?? "0.1.0"}
          </span>
        </SettingsRow>
        <SettingsRow title={t("settings.about.platform")}>
          <span className="text-[12.5px] text-muted-foreground">
            {diagnosticsInfo?.platform ?? platform}
          </span>
        </SettingsRow>
        <SettingsRow title={t("settings.about.lastReady")}>
          <span className="font-mono text-[12.5px] text-muted-foreground">
            {latencyText}
          </span>
        </SettingsRow>
      </SettingsGroup>
      <p className="px-0.5 text-[12px] text-faint-foreground">
        {t("settings.about.note", {
          shortcut: formatShortcut(defaultHotkey, platform),
        })}
      </p>
    </div>
  );
}
