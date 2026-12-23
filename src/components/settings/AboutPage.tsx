import { useI18n } from "../../i18n";
import { formatShortcut } from "../../settings";
import type { Diagnostics } from "../../types";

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
    <section className="settings-section">
      <h2>Flickdash</h2>
      <dl className="about-grid">
        <dt>{t("settings.about.version")}</dt>
        <dd>{diagnosticsInfo?.version ?? "0.1.0"}</dd>
        <dt>{t("settings.about.platform")}</dt>
        <dd>{diagnosticsInfo?.platform ?? platform}</dd>
        <dt>{t("settings.about.indexSize")}</dt>
        <dd>{diagnosticsInfo?.indexSize ?? "—"}</dd>
        <dt>{t("settings.about.pluginDir")}</dt>
        <dd className="about-path">{diagnosticsInfo?.pluginDir ?? "—"}</dd>
        <dt>{t("settings.about.runtime")}</dt>
        <dd>
          {diagnosticsInfo?.runtimeExists
            ? t("settings.about.runtimeReady")
            : t("settings.about.runtimeMissing")}
        </dd>
        <dt>{t("settings.about.lastReady")}</dt>
        <dd>
          {diagnosticsInfo?.lastReadyMs != null
            ? `${diagnosticsInfo.lastReadyMs.toFixed(1)} ms`
            : t("settings.about.noSamples")}
          {diagnosticsInfo?.readyFailures
            ? t("settings.about.readyFailures", { count: diagnosticsInfo.readyFailures })
            : ""}
        </dd>
      </dl>
      <p className="settings-note">
        {t("settings.about.note", {
          shortcut: formatShortcut(defaultHotkey, platform),
        })}
      </p>
    </section>
  );
}
