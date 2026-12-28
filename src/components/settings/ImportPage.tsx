import { useState } from "react";
import { useI18n } from "../../i18n/i18n";
import type { ToastStyle } from "../../launcher/toasts";
import { Migration } from "../Migration";
import { SettingsCard, SettingsFootnote, SettingsHeroCard, SettingsArtTile, SettingsRowC } from "./Controls";
import { loadLastImport } from "./importHistory";

interface Props {
  onImported: () => void;
  notify: (message: string, style?: ToastStyle) => void;
}

export function ImportPage({ onImported, notify }: Props) {
  const { t } = useI18n();
  const [last, setLast] = useState(loadLastImport);
  return (
    <>
      <SettingsHeroCard
        icon={<SettingsArtTile name="import" size={34} />}
        title={t("settings.import.rowTitle")}
        description={t("settings.import.rowSubtitle")}
      />
      <SettingsCard>
        <div className="px-4 py-3">
          <Migration notify={notify} onImported={() => { setLast(loadLastImport()); onImported(); }} />
        </div>
      </SettingsCard>
      <SettingsFootnote>{t("settings.import.conflictNote")}</SettingsFootnote>
      {last ? (
        <SettingsCard>
          <SettingsRowC label={t("settings.import.lastImportHeading")}
            sub={t("settings.import.lastImportSummary", {
              file: last.sourceFile, created: last.created, updated: last.updated, skipped: last.skipped,
            })} />
        </SettingsCard>
      ) : null}
    </>
  );
}
