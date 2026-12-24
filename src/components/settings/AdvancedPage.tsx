import { useI18n } from "../../i18n/i18n";
import type { Diagnostics } from "../../types";
import { Badge } from "../ui/badge";
import { SettingsGroup, SettingsRow } from "./SettingsGroup";

interface AdvancedPageProps {
  diagnosticsInfo: Diagnostics | null;
}

export function AdvancedPage({ diagnosticsInfo }: AdvancedPageProps) {
  const { t } = useI18n();

  return (
    <div className="space-y-5">
      <SettingsGroup title={t("settings.advanced.diagnosticsGroup")}>
        <SettingsRow title={t("settings.about.runtime")}>
          <Badge variant={diagnosticsInfo?.runtimeExists ? "success" : "warning"}>
            {diagnosticsInfo?.runtimeExists
              ? t("settings.about.runtimeReady")
              : t("settings.about.runtimeMissing")}
          </Badge>
        </SettingsRow>
        <SettingsRow title={t("settings.about.indexSize")}>
          <span className="font-mono text-[12.5px] text-muted-foreground">
            {diagnosticsInfo?.indexSize ?? "—"}
          </span>
        </SettingsRow>
        <SettingsRow
          title={t("settings.about.pluginDir")}
          description={diagnosticsInfo?.pluginDir ?? "—"}
        >
          <span className="text-[11px] text-faint-foreground" />
        </SettingsRow>
      </SettingsGroup>
    </div>
  );
}
