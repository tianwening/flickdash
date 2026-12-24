import { useI18n } from "../../i18n/i18n";
import type { HistoryView } from "../../types";
import { Button } from "../ui/button";
import { Card } from "../ui/card";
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
    <div className="space-y-4">
      <Card className="p-3.5">
        <SettingsPageHeader
          title={t("settings.history.heading")}
          description={t("settings.history.note")}
          actions={
            <Button type="button" variant="ghost" size="sm" onClick={() => void clearHistory()}>
              {t("settings.history.clearAll")}
            </Button>
          }
        />
        <div className="flex items-center justify-between gap-3">
          <span className="text-[13px] text-foreground">{t("settings.history.recordLabel")}</span>
          <HistorySwitch enabled={historyEnabled} onChange={changeHistoryEnabled} />
        </div>
      </Card>

      <Card className="p-3.5">
        <SettingsPageHeader title={t("settings.history.listHeading")} />
        {history.length === 0 ? (
          <div className="rounded-control border border-dashed border-border py-6 text-center text-[12px] text-muted-foreground">
            {t("settings.history.empty")}
          </div>
        ) : (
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
        )}
      </Card>
    </div>
  );
}
