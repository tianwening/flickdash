import { useI18n } from "../../i18n";
import type { AliasView, TargetView } from "../../types";
import { EditorButtons, EntryActions } from "./Controls";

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
  return (
    <section className="settings-section">
      <h2>{editingAlias ? t("settings.aliases.editHeading") : t("settings.aliases.addHeading")}</h2>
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
      {aliases.length === 0 ? (
        <div className="settings-empty">{t("settings.aliases.empty")}</div>
      ) : (
        <ul className="settings-list">
          {aliases.map((entry) => (
            <li key={`${entry.commandId}:${entry.alias}`}>
              <span className="list-main">
                <span className="list-title">{entry.alias}</span>
                <span className={entry.missing ? "list-sub missing" : "list-sub"}>
                  {entry.missing ? t("settings.aliases.targetGone") : entry.title}
                </span>
              </span>
              <EntryActions onEdit={() => editAlias(entry)} onRemove={() => dropAlias(entry)} />
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}
