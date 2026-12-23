import { useI18n } from "../../i18n";
import type { LinkView } from "../../types";
import { EditorButtons, EntryActions } from "./Controls";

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
  return (
    <section className="settings-section">
      <h2>{editingLink ? t("settings.links.editHeading") : t("settings.links.addHeading")}</h2>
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
      {links.length === 0 ? (
        <div className="settings-empty">{t("settings.links.empty")}</div>
      ) : (
        <ul className="settings-list">
          {links.map((entry) => (
            <li key={entry.id}>
              <span className="list-main">
                <span className="list-title">{entry.title}</span>
                <span className={entry.valid ? "list-sub" : "list-sub missing"}>
                  {entry.valid
                    ? entry.target
                    : `${entry.target} · ${entry.error ?? t("settings.links.invalidUrl")}`}
                </span>
              </span>
              <EntryActions onEdit={() => editLink(entry)} onRemove={() => dropLink(entry)} />
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}
