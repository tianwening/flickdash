import { useI18n } from "../../i18n";
import type { AliasView, TargetView } from "../../types";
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
    <>
      <section className="settings-section">
        <SettingsPageHeader
          title={
            editingAlias ? t("settings.aliases.editHeading") : t("settings.aliases.addHeading")
          }
        />
        <div className="settings-row">
          <input
            value={alias}
            onChange={(event) => setAlias(event.target.value)}
            aria-label={t("settings.aliases.aliasAria")}
            placeholder={t("settings.aliases.aliasPlaceholder")}
          />
          <input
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
          <div className="settings-hint">
            {aliasPreview
              ? t("settings.aliases.previewTarget", { title: aliasPreview.title })
              : t("settings.aliases.previewMissing")}
          </div>
        ) : null}
      </section>

      <section className="settings-section">
        <SettingsPageHeader title={t("settings.aliases.listHeading")} />
        {aliases.length === 0 ? (
          <div className="settings-empty">{t("settings.aliases.empty")}</div>
        ) : (
          <SettingsTable columns={columns} ariaLabel={t("settings.aliases.listHeading")}>
            {aliases.map((entry) => (
              <SettingsTableRow key={`${entry.commandId}:${entry.alias}`} columns={columns}>
                <span className="list-title">{entry.alias}</span>
                <span className={entry.missing ? "list-sub missing" : "list-sub"}>
                  {entry.missing ? t("settings.aliases.targetGone") : entry.title}
                </span>
                <span className="list-actions">
                  <button type="button" className="button ghost" onClick={() => editAlias(entry)}>
                    {t("common.edit")}
                  </button>
                  <button type="button" className="button ghost" onClick={() => dropAlias(entry)}>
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
