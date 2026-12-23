import { useI18n } from "../../i18n";
import type { HistoryView } from "../../types";
import { HistorySwitch } from "./Controls";
import { SettingsPageHeader } from "./SettingsPageHeader";
import { SettingsTable, SettingsTableRow } from "./SettingsTable";

interface Props {
  history: HistoryView[];
  historyEnabled: boolean;
  changeHistoryEnabled: (enabled: boolean) => void;
  clearHistory: () => void;
  removeHistoryEntry: (entry: HistoryView) => void;
}

export function HistoryPage({
  history,
  historyEnabled,
  changeHistoryEnabled,
  clearHistory,
  removeHistoryEntry,
}: Props) {
  const { t } = useI18n();
  const columns = [
    { id: "query", label: t("settings.table.query"), grow: 2 },
    { id: "usage", label: t("settings.table.usage"), grow: 1 },
    { id: "actions", label: t("settings.table.actions") },
  ];
  return (
    <>
      <section className="settings-section">
        <SettingsPageHeader
          title={t("settings.history.heading")}
          description={t("settings.history.note")}
          actions={
            <button type="button" className="button ghost" onClick={() => void clearHistory()}>
              {t("settings.history.clearAll")}
            </button>
          }
        />
        <div className="settings-row">
          <span className="settings-label">{t("settings.history.recordLabel")}</span>
          <HistorySwitch enabled={historyEnabled} onChange={changeHistoryEnabled} />
        </div>
      </section>

      <section className="settings-section">
        <SettingsPageHeader title={t("settings.history.listHeading")} />
        {history.length === 0 ? (
          <div className="settings-empty">{t("settings.history.empty")}</div>
        ) : (
          <SettingsTable columns={columns} ariaLabel={t("settings.history.listHeading")}>
            {history.map((entry) => (
              <SettingsTableRow key={entry.query} columns={columns}>
                <span className="list-title">{entry.query}</span>
                <span className="list-sub">
                  {t("settings.history.useCount", { count: entry.useCount })}
                </span>
                <span className="list-actions">
                  <button
                    type="button"
                    className="button ghost"
                    onClick={() => void removeHistoryEntry(entry)}
                  >
                    {t("common.delete")}
                  </button>
                </span>
              </SettingsTableRow>
            ))}
          </SettingsTable>
        )}
      </section>
    </>
  );
}
