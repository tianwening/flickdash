import { ChevronRight } from "lucide-react";
import flickdashMark from "../../assets/flickdash-mark.svg";
import { useI18n } from "../../i18n/i18n";
import type { Diagnostics } from "../../types";
import {
  SettingsButton,
  SettingsCard,
  SettingsFootnote,
  SettingsRowC,
} from "./Controls";
import {
  SET_ABOUT,
  SET_ABOUT_TEXT,
  SET_ABOUT_TITLE,
  SET_APPICON,
  SET_CMD_COLS,
  SET_ICON_AFFORDANCE,
  SET_MUTED,
  SET_PATH,
} from "./styles";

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
      <div className={SET_ABOUT}>
        <img
          src={flickdashMark}
          alt=""
          aria-hidden="true"
          className={SET_APPICON}
        />
        <h1 className={SET_ABOUT_TITLE}>Flickdash</h1>
        <p className={SET_ABOUT_TEXT}>
          {t("settings.about.version")} {diagnosticsInfo?.version ?? "0.1.0"}
        </p>
        <SettingsButton onClick={onCheckUpdates}>
          {t("settings.about.checkUpdates")}
        </SettingsButton>
      </div>

      <SettingsCard>
        <SettingsRowC label={t("settings.about.platform")}>
          <span className={SET_MUTED}>
            {[osLabel, archLabel].filter(Boolean).join(" · ")}
          </span>
        </SettingsRowC>

        <SettingsRowC
          label={t("settings.about.dataDir")}
          clickable={Boolean(onRevealDataDir)}
          onClick={onRevealDataDir}
        >
          <div className={SET_CMD_COLS}>
            <span className={SET_PATH} title={diagnosticsInfo?.dataDir ?? undefined}>
              {diagnosticsInfo?.dataDir ?? "—"}
            </span>
            <span className={SET_ICON_AFFORDANCE} aria-hidden="true">
              <ChevronRight size={13} aria-hidden="true" />
            </span>
          </div>
        </SettingsRowC>

        <SettingsRowC label={t("settings.about.licenses")}>
          <span className={SET_ICON_AFFORDANCE}>
            <ChevronRight size={13} aria-hidden="true" />
          </span>
        </SettingsRowC>
      </SettingsCard>

      <SettingsFootnote>{t("settings.about.localPrivacyNote")}</SettingsFootnote>
    </>
  );
}
