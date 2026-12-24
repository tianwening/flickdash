import { ChevronRight, Zap } from "lucide-react";
import { useI18n } from "../../i18n/i18n";
import type { Diagnostics } from "../../types";
import {
  SettingsButton,
  SettingsCard,
  SettingsFootnote,
  SettingsIconButton,
  SettingsRowC,
} from "./Controls";

interface Props {
  platform: string;
  diagnosticsInfo: Diagnostics | null;
  defaultHotkey: string;
  onRevealDataDir?: () => void;
  onCheckUpdates?: () => void;
}

export function AboutPage({
  platform,
  diagnosticsInfo,
  onRevealDataDir,
  onCheckUpdates,
}: Props) {
  const { t } = useI18n();
  const osId = diagnosticsInfo?.platform ?? platform;
  const osLabel =
    osId === "macos"
      ? t("settings.about.os.macos")
      : osId === "windows"
        ? t("settings.about.os.windows")
        : osId === "linux"
          ? t("settings.about.os.linux")
          : osId;
  const arch = diagnosticsInfo?.arch ?? "";
  const archLabel =
    arch === "aarch64" || arch === "arm64"
      ? t("settings.about.arch.apple")
      : arch === "x86_64" || arch === "x86"
        ? t("settings.about.arch.intel")
        : arch;
  return (
    <>
      <div className="sc-about">
        <div className="sc-appicon">
          <Zap size={40} strokeWidth={2.2} aria-hidden="true" />
        </div>
        <h1>Flickdash</h1>
        <p>
          {t("settings.about.version")} {diagnosticsInfo?.version ?? "0.1.0"}
        </p>
        <SettingsButton onClick={onCheckUpdates}>
          {t("settings.about.checkUpdates")}
        </SettingsButton>
      </div>

      <SettingsCard>
        <SettingsRowC label={t("settings.about.platform")}>
          <span className="sc-muted">
            {[osLabel, archLabel].filter(Boolean).join(" · ")}
          </span>
        </SettingsRowC>

        <SettingsRowC
          label={t("settings.about.dataDir")}
          clickable={Boolean(onRevealDataDir)}
          onClick={onRevealDataDir}
        >
          <div className="sc-cmd-cols">
            <span className="sc-path" title={diagnosticsInfo?.dataDir ?? undefined}>
              {diagnosticsInfo?.dataDir ?? "—"}
            </span>
            <SettingsIconButton
              ghost
              ariaLabel={t("settings.about.dataDir")}
              onClick={onRevealDataDir}
            >
              <ChevronRight size={13} aria-hidden="true" />
            </SettingsIconButton>
          </div>
        </SettingsRowC>

        <SettingsRowC label={t("settings.about.licenses")}>
          <span className="sc-icon-btn ghost">
            <ChevronRight size={13} aria-hidden="true" />
          </span>
        </SettingsRowC>
      </SettingsCard>

      <SettingsFootnote>{t("settings.about.localPrivacyNote")}</SettingsFootnote>
    </>
  );
}
