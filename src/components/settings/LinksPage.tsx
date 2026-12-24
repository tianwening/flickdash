import { useI18n } from "../../i18n/i18n";
import type { LinkView } from "../../types";
import { Button } from "../ui/button";
import { Card } from "../ui/card";
import { Input } from "../ui/input";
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
    { id: "actions", label: t("settings.table.actions"), width: 112, noTruncate: true },
  ];
  return (
    <div className="space-y-4">
      <Card className="p-3.5">
        <SettingsPageHeader
          title={editingLink ? t("settings.links.editHeading") : t("settings.links.addHeading")}
        />
        <div className="flex items-center gap-2">
          <Input
            value={linkTitle}
            onChange={(event) => setLinkTitle(event.target.value)}
            aria-label={t("settings.links.titleAria")}
            placeholder={t("settings.links.titlePlaceholder")}
          />
          <Input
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
        <p className="mt-2 text-[12px] text-muted-foreground">{t("settings.links.note")}</p>
      </Card>

      <Card className="p-3.5">
        <SettingsPageHeader title={t("settings.links.listHeading")} />
        {links.length === 0 ? (
          <div className="rounded-control border border-dashed border-border py-6 text-center text-[12px] text-muted-foreground">
            {t("settings.links.empty")}
          </div>
        ) : (
          <SettingsTable columns={columns} ariaLabel={t("settings.links.listHeading")}>
            {links.map((entry) => (
              <SettingsTableRow key={entry.id} columns={columns}>
                <span className="font-medium text-foreground" title={entry.title}>
                  {entry.title}
                </span>
                <span
                  className={entry.valid ? "text-muted-foreground" : "text-destructive"}
                  title={entry.target}
                >
                  {entry.valid
                    ? entry.target
                    : `${entry.target} · ${entry.error ?? t("settings.links.invalidUrl")}`}
                </span>
                <span className="inline-flex items-center justify-end gap-1">
                  <Button type="button" variant="ghost" size="xs" onClick={() => editLink(entry)}>
                    {t("common.edit")}
                  </Button>
                  <Button type="button" variant="ghost" size="xs" onClick={() => dropLink(entry)}>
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
