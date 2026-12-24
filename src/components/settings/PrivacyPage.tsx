import { useI18n } from "../../i18n/i18n";
import type { HistoryView } from "../../types";
import { Badge } from "../ui/badge";
import { Button } from "../ui/button";
import { HistorySwitch } from "./Controls";
import { SettingsGroup, SettingsRow } from "./SettingsGroup";
import { SettingsTable, SettingsTableRow } from "./SettingsTable";

interface PrivacyPageProps {
  history: HistoryView[];
  historyEnabled: boolean;
  changeHistoryEnabled: (enabled: boolean) => void;
  clearHistory: () => void;
  removeHistoryEntry: (entry: HistoryView) => void;
}

export function PrivacyPage({
  history,
  historyEnabled,
  changeHistoryEnabled,
  clearHistory,
  removeHistoryEntry,
}: PrivacyPageProps) {
  const { t } = useI18n();
  const columns = [
    { id: "query", label: t("settings.table.query"), grow: 2 },
    { id: "usage", label: t("settings.table.usage"), grow: 1 },
    { id: "actions", label: t("settings.table.actions") },
  ];

  return (
    <div className="space-y-5">
      <SettingsGroup title={t("settings.privacy.storageGroup")}>
        <SettingsRow
          title={t("settings.privacy.localOnlyTitle")}
          description={t("settings.privacy.localOnlyDesc")}
        >
          <Badge variant="success">{t("settings.privacy.localOnlyBadge")}</Badge>
        </SettingsRow>

        <SettingsRow
          title={t("settings.history.recordLabel")}
          description={t("settings.history.note")}
        >
          <HistorySwitch enabled={historyEnabled} onChange={changeHistoryEnabled} />
        </SettingsRow>
      </SettingsGroup>

      <SettingsGroup
        title={t("settings.history.listHeading")}
        actions={
          <Button type="button" variant="ghost" size="xs" onClick={() => void clearHistory()}>
            {t("settings.history.clearAll")}
          </Button>
        }
      >
        {history.length === 0 ? (
          <div className="px-3.5 py-6 text-center text-[12px] text-faint-foreground">
            {t("settings.history.empty")}
          </div>
        ) : (
          <div className="p-2">
            <SettingsTable columns={columns} ariaLabel={t("settings.history.listHeading")}>
              {history.map((entry) => (
                <SettingsTableRow key={entry.query} columns={columns}>
                  <span className="font-medium text-foreground">{entry.query}</span>
                  <span className="text-muted-foreground">
                    {t("settings.history.useCount", { count: entry.useCount })}
                  </span>
                  <span className="inline-flex items-center gap-1">
                    <Button
                      type="button"
                      variant="ghost"
                      size="xs"
                      onClick={() => void removeHistoryEntry(entry)}
                    >
                      {t("common.delete")}
                    </Button>
                  </span>
                </SettingsTableRow>
              ))}
            </SettingsTable>
          </div>
        )}
      </SettingsGroup>
    </div>
  );
}
