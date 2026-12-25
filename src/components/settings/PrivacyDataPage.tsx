import { useI18n } from "../../i18n/i18n";
import {
  SettingsButton,
  SettingsCard,
  SettingsGroupTitle,
  SettingsRowC,
} from "./Controls";

interface PrivacyDataPageProps {
  platform: string;
  onOpenImport: () => void;
  onOpenClipboard: () => void;
  onOpenFiles: () => void;
  onClearHistory: () => void;
  onRevealDataDir: () => void;
  onResetSettings: () => void;
}

export function PrivacyDataPage({
  platform,
  onOpenImport,
  onOpenClipboard,
  onOpenFiles,
  onClearHistory,
  onRevealDataDir,
  onResetSettings,
}: PrivacyDataPageProps) {
  const { t } = useI18n();
  const revealLabel =
    platform === "windows"
      ? t("settings.advanced.revealExplorer")
      : t("settings.advanced.revealFinder");

  return (
    <>
      <SettingsCard>
        <SettingsRowC
          label={t("settings.privacy.localOnlyTitle")}
          sub={t("settings.privacy.localOnlyDesc")}
        >
          <span className="inline-flex items-center rounded-[5px] border border-border bg-sunken px-2 py-0.5 text-[11px] font-medium text-muted-foreground">
            {t("settings.privacy.localOnlyBadge")}
          </span>
        </SettingsRowC>
      </SettingsCard>

      <SettingsGroupTitle>{t("settings.page.privacy.importTitle")}</SettingsGroupTitle>
      <SettingsCard>
        <SettingsRowC
          label={t("settings.page.privacy.importTitle")}
          sub={t("settings.page.privacy.importDesc")}
        >
          <SettingsButton variant="primary" onClick={onOpenImport}>
            {t("settings.page.privacy.openImport")}
          </SettingsButton>
        </SettingsRowC>
      </SettingsCard>

      <SettingsGroupTitle>{t("settings.page.privacy.controlsHeading")}</SettingsGroupTitle>
      <SettingsCard>
        <SettingsRowC
          label={t("settings.page.privacy.clipboardLink")}
          sub={t("settings.privacy.enableDesc")}
        >
          <SettingsButton onClick={onOpenClipboard}>{t("footer.open")}</SettingsButton>
        </SettingsRowC>
        <SettingsRowC
          label={t("settings.page.privacy.filesLink")}
          sub={t("settings.privacy.rootsDesc")}
        >
          <SettingsButton onClick={onOpenFiles}>{t("footer.open")}</SettingsButton>
        </SettingsRowC>
      </SettingsCard>

      <SettingsGroupTitle>{t("settings.page.privacy.dataHeading")}</SettingsGroupTitle>
      <SettingsCard>
        <SettingsRowC label={t("settings.about.dataDir")}>
          <SettingsButton onClick={onRevealDataDir}>{revealLabel}</SettingsButton>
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
