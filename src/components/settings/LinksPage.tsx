import { useI18n } from "../../i18n";
import type { LinkView } from "../../types";
import { EditorButtons } from "./Controls";
import { SettingsPageHeader } from "./SettingsPageHeader";
import { SettingsTable, SettingsTableRow } from "./SettingsTable";

interface Props {
  links: LinkView[];
  linkTitle: string;
  linkTarget: string;
  editingLink: LinkView | null;
  savingLink: boolean;
  setLinkTitle: (value: string) => void;
  setLinkTarget: (value: string) => void;
  saveLink: () => void;
  editLink: (entry: LinkView | null) => void;
  dropLink: (entry: LinkView) => void;
}

export function LinksPage({
  links,
  linkTitle,
  linkTarget,
  editingLink,
  savingLink,
  setLinkTitle,
  setLinkTarget,
  saveLink,
  editLink,
  dropLink,
}: Props) {
  const { t } = useI18n();
  const columns = [
    { id: "title", label: t("settings.table.title"), grow: 1 },
    { id: "link", label: t("settings.table.link"), grow: 2 },
    { id: "actions", label: t("settings.table.actions") },
  ];
  return (
    <>
      <section className="settings-section">
        <SettingsPageHeader
          title={editingLink ? t("settings.links.editHeading") : t("settings.links.addHeading")}
        />
        <div className="settings-row">
          <input
            value={linkTitle}
            onChange={(event) => setLinkTitle(event.target.value)}
            aria-label={t("settings.links.titleAria")}
            placeholder={t("settings.links.titlePlaceholder")}
          />
          <input
            value={linkTarget}
            onChange={(event) => setLinkTarget(event.target.value)}
            aria-label={t("settings.links.targetAria")}
            placeholder={t("settings.links.targetPlaceholder")}
          />
          <EditorButtons
            editing={editingLink !== null}
            saving={savingLink}
            onSave={saveLink}
            onCancel={() => editLink(null)}
          />
        </div>
        <p className="settings-note">{t("settings.links.note")}</p>
      </section>

      <section className="settings-section">
        <SettingsPageHeader title={t("settings.links.listHeading")} />
        {links.length === 0 ? (
          <div className="settings-empty">{t("settings.links.empty")}</div>
        ) : (
          <SettingsTable columns={columns} ariaLabel={t("settings.links.listHeading")}>
            {links.map((entry) => (
              <SettingsTableRow key={entry.id} columns={columns}>
                <span className="list-title">{entry.title}</span>
                <span className={entry.valid ? "list-sub" : "list-sub missing"}>
                  {entry.valid
                    ? entry.target
                    : `${entry.target} · ${entry.error ?? t("settings.links.invalidUrl")}`}
                </span>
                <span className="list-actions">
                  <button type="button" className="button ghost" onClick={() => editLink(entry)}>
                    {t("common.edit")}
                  </button>
                  <button type="button" className="button ghost" onClick={() => dropLink(entry)}>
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
