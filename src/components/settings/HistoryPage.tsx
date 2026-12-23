import { useI18n } from "../../i18n";
import type { HistoryView } from "../../types";
import { HistorySwitch } from "./Controls";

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
  return (
    <section className="settings-section">
      <h2>{t("settings.history.heading")}</h2>
      <div className="settings-row">
        <span className="settings-label">{t("settings.history.recordLabel")}</span>
        <HistorySwitch enabled={historyEnabled} onChange={changeHistoryEnabled} />
        <button type="button" className="button ghost" onClick={() => void clearHistory()}>
          {t("settings.history.clearAll")}
        </button>
      </div>
      {history.length === 0 ? (
        <div className="settings-empty">{t("settings.history.empty")}</div>
      ) : (
        <ul className="settings-list">
          {history.map((entry) => (
            <li key={entry.query}>
              <span className="list-main">
                <span className="list-title">{entry.query}</span>
                <span className="list-sub">
                  {t("settings.history.useCount", { count: entry.useCount })}
                </span>
              </span>
              <button
                type="button"
                className="button ghost"
                onClick={() => void removeHistoryEntry(entry)}
              >
                {t("common.delete")}
              </button>
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}
