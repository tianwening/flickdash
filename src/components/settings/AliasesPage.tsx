import { useI18n } from "../../i18n/i18n";
import type { AliasView, TargetView } from "../../types";
import { Button } from "../ui/button";
import { Card } from "../ui/card";
import { Input } from "../ui/input";
import { EditorButtons } from "./Controls";
import { SettingsPageHeader } from "./SettingsPageHeader";
import { SettingsTable, SettingsTableRow } from "./SettingsTable";

interface Props {
  aliases: AliasView[];
  alias: string;
  aliasTarget: string;
  aliasPreview: TargetView | null;
  editingAlias: AliasView | null;
  savingAlias: boolean;
  setAlias: (value: string) => void;
  setAliasTarget: (value: string) => void;
  saveAlias: () => void;
  editAlias: (entry: AliasView | null) => void;
  dropAlias: (entry: AliasView) => void;
}

export function AliasesPage({
  aliases,
  alias,
  aliasTarget,
  aliasPreview,
  editingAlias,
  savingAlias,
  setAlias,
  setAliasTarget,
  saveAlias,
  editAlias,
  dropAlias,
}: Props) {
  const { t } = useI18n();
  const columns = [
    { id: "name", label: t("settings.table.name"), grow: 1 },
    { id: "target", label: t("settings.table.target"), grow: 2 },
    { id: "actions", label: t("settings.table.actions") },
  ];
  return (
    <div className="space-y-4">
      <Card className="p-3.5">
        <SettingsPageHeader
          title={
            editingAlias ? t("settings.aliases.editHeading") : t("settings.aliases.addHeading")
          }
        />
        <div className="flex items-center gap-2">
          <Input
            value={alias}
            onChange={(event) => setAlias(event.target.value)}
            aria-label={t("settings.aliases.aliasAria")}
            placeholder={t("settings.aliases.aliasPlaceholder")}
          />
          <Input
            value={aliasTarget}
            onChange={(event) => setAliasTarget(event.target.value)}
            aria-label={t("settings.aliases.targetAria")}
            placeholder={t("settings.aliases.targetPlaceholder")}
          />
          <EditorButtons
            editing={editingAlias !== null}
            saving={savingAlias}
            onSave={saveAlias}
            onCancel={() => editAlias(null)}
          />
        </div>
        {aliasTarget.trim() ? (
          <div className="mt-2 text-[12px] text-muted-foreground">
            {aliasPreview
              ? t("settings.aliases.previewTarget", { title: aliasPreview.title })
              : t("settings.aliases.previewMissing")}
          </div>
        ) : null}
      </Card>

      <Card className="p-3.5">
        <SettingsPageHeader title={t("settings.aliases.listHeading")} />
        {aliases.length === 0 ? (
          <div className="rounded-control border border-dashed border-border py-6 text-center text-[12px] text-muted-foreground">
            {t("settings.aliases.empty")}
          </div>
        ) : (
          <SettingsTable columns={columns} ariaLabel={t("settings.aliases.listHeading")}>
            {aliases.map((entry) => (
              <SettingsTableRow key={`${entry.commandId}:${entry.alias}`} columns={columns}>
                <span className="font-medium text-foreground">{entry.alias}</span>
                <span
                  className={
                    entry.missing ? "text-destructive" : "text-muted-foreground"
                  }
                >
                  {entry.missing ? t("settings.aliases.targetGone") : entry.title}
                </span>
                <span className="inline-flex items-center gap-1">
                  <Button type="button" variant="ghost" size="xs" onClick={() => editAlias(entry)}>
                    {t("common.edit")}
                  </Button>
                  <Button type="button" variant="ghost" size="xs" onClick={() => dropAlias(entry)}>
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
