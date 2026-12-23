import { useI18n } from "../../i18n";
import { formatShortcut } from "../../settings";
import type { Diagnostics } from "../../types";
import { Card } from "../ui/card";
import { SettingsPageHeader } from "./SettingsPageHeader";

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
  return (
    <Card className="p-3.5">
      <SettingsPageHeader title="Flickdash" />
      <dl className="grid grid-cols-[120px_1fr] gap-x-4 gap-y-2 text-[13px]">
        <dt className="text-muted-foreground">{t("settings.about.version")}</dt>
        <dd className="text-foreground">{diagnosticsInfo?.version ?? "0.1.0"}</dd>
        <dt className="text-muted-foreground">{t("settings.about.platform")}</dt>
        <dd className="text-foreground">{diagnosticsInfo?.platform ?? platform}</dd>
        <dt className="text-muted-foreground">{t("settings.about.indexSize")}</dt>
        <dd className="text-foreground">{diagnosticsInfo?.indexSize ?? "—"}</dd>
        <dt className="text-muted-foreground">{t("settings.about.pluginDir")}</dt>
        <dd className="break-all font-mono text-[12px] text-foreground">
          {diagnosticsInfo?.pluginDir ?? "—"}
        </dd>
        <dt className="text-muted-foreground">{t("settings.about.runtime")}</dt>
        <dd className="text-foreground">
          {diagnosticsInfo?.runtimeExists
            ? t("settings.about.runtimeReady")
            : t("settings.about.runtimeMissing")}
        </dd>
        <dt className="text-muted-foreground">{t("settings.about.lastReady")}</dt>
        <dd className="text-foreground">
          {diagnosticsInfo?.lastReadyMs != null
            ? `${diagnosticsInfo.lastReadyMs.toFixed(1)} ms`
            : t("settings.about.noSamples")}
          {diagnosticsInfo?.readyFailures
            ? t("settings.about.readyFailures", { count: diagnosticsInfo.readyFailures })
            : ""}
        </dd>
      </dl>
      <p className="mt-3 text-[12px] text-muted-foreground">
        {t("settings.about.note", {
          shortcut: formatShortcut(defaultHotkey, platform),
        })}
      </p>
    </Card>
  );
}
