import { useI18n } from "../../i18n/i18n";
import type { Diagnostics } from "../../types";
import {
  SettingsButton,
  SettingsCard,
  SettingsGroupTitle,
  SettingsRowC,
} from "./Controls";
import {
  SET_CMD_COLS,
  SET_DOT,
  SET_DOT_WARN,
  SET_MUTED,
  SET_PATH,
} from "./styles";

interface AdvancedPageProps {
  platform: string;
  diagnosticsInfo: Diagnostics | null;
  rescanning?: boolean;
  onRevealPluginsDir?: () => void;
  onRescanAll?: () => void;
  onOpenImport?: () => void;
  onClearHistory?: () => void;
  onResetSettings?: () => void;
}

export function AdvancedPage({
  platform,
  diagnosticsInfo,
  rescanning = false,
  onRevealPluginsDir,
  onRescanAll,
  onOpenImport,
  onClearHistory,
  onResetSettings,
}: AdvancedPageProps) {
  const { t } = useI18n();
  const revealLabel =
    platform === "windows"
      ? t("settings.advanced.revealExplorer")
      : t("settings.advanced.revealFinder");

  return (
    <>
      <SettingsCard>
        <SettingsRowC
          label={t("settings.about.runtime")}
          sub={t("settings.advanced.runtimeHint")}
        >
          <span className={SET_MUTED}>
            <span className={`${SET_DOT}${diagnosticsInfo?.runtimeExists ? "" : ` ${SET_DOT_WARN}`}`} />
            {diagnosticsInfo?.runtimeExists
              ? t("settings.about.runtimeReady")
              : t("settings.about.runtimeMissing")}
          </span>
        </SettingsRowC>

        <SettingsRowC label={t("settings.about.pluginDir")}>
          <div className={SET_CMD_COLS}>
            <span className={SET_PATH} title={diagnosticsInfo?.pluginDir ?? undefined}>
              {diagnosticsInfo?.pluginDir ?? "—"}
            </span>
            {onRevealPluginsDir ? (
              <SettingsButton onClick={onRevealPluginsDir}>{revealLabel}</SettingsButton>
            ) : null}
          </div>
        </SettingsRowC>
      </SettingsCard>

      <SettingsGroupTitle>{t("settings.advanced.indexGroup")}</SettingsGroupTitle>
      <SettingsCard>
        <SettingsRowC label={t("settings.about.indexSize")}>
          <span className={SET_MUTED}>
            {diagnosticsInfo?.indexSize != null
              ? diagnosticsInfo.indexSize.toLocaleString()
              : "—"}
          </span>
        </SettingsRowC>

        <SettingsRowC
          label={t("settings.about.lastReady")}
          sub={t("settings.advanced.latencyHint")}
        >
          <span className={SET_MUTED}>
            {diagnosticsInfo?.lastReadyMs != null
              ? `${Math.round(diagnosticsInfo.lastReadyMs)} ms`
              : t("settings.about.noSamples")}
          </span>
        </SettingsRowC>

        <SettingsRowC
          label={t("settings.advanced.rebuildTitle")}
          sub={t("settings.advanced.rebuildDesc")}
        >
          <SettingsButton disabled={rescanning} onClick={onRescanAll}>
            {rescanning
              ? t("settings.page.apps.rescanning")
              : t("settings.advanced.rebuildAction")}
          </SettingsButton>
        </SettingsRowC>
      </SettingsCard>

      <SettingsGroupTitle>{t("settings.advanced.dataGroup")}</SettingsGroupTitle>
      <SettingsCard>
        <SettingsRowC
          label={t("settings.advanced.importTitle")}
          sub={t("settings.advanced.importDesc")}
        >
          <SettingsButton onClick={onOpenImport}>
            {t("settings.advanced.importAction")}
          </SettingsButton>
        </SettingsRowC>

        <SettingsRowC label={t("settings.advanced.clearHistoryTitle")}>
          <SettingsButton variant="danger" onClick={onClearHistory}>
            {t("settings.advanced.clearHistoryAction")}
          </SettingsButton>
        </SettingsRowC>

        <SettingsRowC
          label={t("settings.advanced.resetTitle")}
          sub={t("settings.advanced.resetDesc")}
        >
          <SettingsButton variant="danger" onClick={onResetSettings}>
            {t("settings.advanced.resetAction")}
          </SettingsButton>
        </SettingsRowC>
      </SettingsCard>
    </>
  );
}
