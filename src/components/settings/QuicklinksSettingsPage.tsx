import { useState } from "react";
import { Link2, X } from "lucide-react";
import { useI18n } from "../../i18n/i18n";
import type { LinkView } from "../../types";
import { CommandListCard, type CommandRowData } from "./CommandListCard";
import {
  SettingsAddRow,
  SettingsButton,
  SettingsCard,
  SettingsFootnote,
  SettingsGroupTitle,
  SettingsHeroCard,
  SettingsIconButton,
  SettingsIconTile,
} from "./Controls";

interface QuicklinksSettingsPageProps {
  links: LinkView[];
  platform: string;
  selectedId: string | null;
  aliasMap: Map<string, string>;
  hotkeyMap: Map<string, string>;
  conflictMap: Map<string, string>;
  linkTitle: string;
  linkTarget: string;
  editingLink: LinkView | null;
  savingLink: boolean;
  onSelect: (id: string) => void;
  setLinkTitle: (value: string) => void;
  setLinkTarget: (value: string) => void;
  saveLink: () => void;
  editLink: (entry: LinkView | null) => void;
  dropLink: (entry: LinkView) => void;
  onSaveAlias: (commandId: string, alias: string) => void;
  onClearAlias: (commandId: string) => void;
  onSaveHotkey: (commandId: string, shortcut: string) => void;
  onClearHotkey: (commandId: string) => void;
}

export function QuicklinksSettingsPage({
  links,
  platform,
  selectedId,
  aliasMap,
  hotkeyMap,
  conflictMap,
  linkTitle,
  linkTarget,
  editingLink,
  savingLink,
  onSelect,
  setLinkTitle,
  setLinkTarget,
  saveLink,
  editLink,
  dropLink,
  onSaveAlias,
  onClearAlias,
  onSaveHotkey,
  onClearHotkey,
}: QuicklinksSettingsPageProps) {
  const { t } = useI18n();
  const [adding, setAdding] = useState(false);
  const showForm = adding || Boolean(editingLink);

  const rows: CommandRowData[] = links.map((link) => {
    const commandId = link.id.startsWith("link:") ? link.id : `link:${link.id}`;
    return {
      id: commandId,
      title: link.title,
      subtitle: link.valid ? link.target : `${link.target} · ${link.error ?? t("settings.links.invalidUrl")}`,
      icon: (
        <SettingsIconTile color="sc-c-purple" size="md">
          <Link2 size={14} aria-hidden="true" />
        </SettingsIconTile>
      ),
      alias: aliasMap.get(commandId) ?? null,
      shortcut: hotkeyMap.get(commandId) ?? null,
      conflict: conflictMap.get(commandId) ?? null,
      badge: (
        <SettingsIconButton
          ghost
          className="sc-hide-hover"
          title={t("common.delete")}
          ariaLabel={t("common.delete")}
          onClick={() => dropLink(link)}
        >
          <X size={13} aria-hidden="true" />
        </SettingsIconButton>
      ),
    };
  });

  return (
    <>
      <SettingsHeroCard
        icon={
          <SettingsIconTile color="sc-c-purple" size="lg">
            <Link2 size={24} aria-hidden="true" />
          </SettingsIconTile>
        }
        title={t("settings.nav.quicklinks")}
        description={t("settings.page.quicklinks.subtitle")}
      />

      <SettingsGroupTitle>{t("settings.nav.quicklinks")}</SettingsGroupTitle>
      <SettingsCard>
        <CommandListCard
          items={rows}
          platform={platform}
          selectedId={selectedId}
          emptyText={t("settings.links.empty")}
          onSelect={onSelect}
          onSaveAlias={onSaveAlias}
          onClearAlias={onClearAlias}
          onSaveHotkey={onSaveHotkey}
          onClearHotkey={onClearHotkey}
        />
        {showForm ? (
          <div className="sc-inline-form" style={{ borderTop: "0.5px solid var(--sc-sep)" }}>
            <input
              className="sc-inline-input"
              style={{ width: 150 }}
              value={linkTitle}
              autoFocus
              onChange={(event) => setLinkTitle(event.target.value)}
              aria-label={t("settings.links.titleAria")}
              placeholder={t("settings.links.titlePlaceholder")}
            />
            <input
              className="sc-inline-input"
              style={{ flex: 1, minWidth: 180 }}
              value={linkTarget}
              onChange={(event) => setLinkTarget(event.target.value)}
              aria-label={t("settings.links.targetAria")}
              placeholder={t("settings.links.targetPlaceholder")}
              onKeyDown={(event) => {
                if (event.key === "Enter" && !event.nativeEvent.isComposing) {
                  event.preventDefault();
                  saveLink();
                  setAdding(false);
                } else if (event.key === "Escape") {
                  editLink(null);
                  setAdding(false);
                }
              }}
            />
            <SettingsButton
              variant="primary"
              disabled={savingLink}
              onClick={() => {
                saveLink();
                setAdding(false);
              }}
            >
              {editingLink ? t("common.save") : t("common.add")}
            </SettingsButton>
            <SettingsButton
              onClick={() => {
                editLink(null);
                setAdding(false);
              }}
            >
              {t("common.cancel")}
            </SettingsButton>
          </div>
        ) : (
          <SettingsAddRow
            label={t("settings.quicklinks.addRow")}
            onClick={() => {
              editLink(null);
              setAdding(true);
            }}
          />
        )}
      </SettingsCard>

      <SettingsFootnote>{t("settings.links.note")}</SettingsFootnote>
    </>
  );
}
