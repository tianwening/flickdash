import { Link2, MoreHorizontal } from "lucide-react";
import { useFavicon } from "../../hooks/useFavicon";
import { useI18n } from "../../i18n/i18n";
import { normalizeHost } from "../../lib/favicon";
import type { LinkView } from "../../types";
import { QuicklinkFormDialog } from "../QuicklinkFormDialog";
import { CommandListCard, type CommandRowData } from "./CommandListCard";
import {
  SettingsAddRow,
  SettingsCard,
  SettingsFootnote,
  SettingsGroupTitle,
  SettingsHeroCard,
  SettingsIconButton,
  SettingsIconTile,
} from "./Controls";

function QuicklinkIcon({ target }: { target: string }) {
  const favicon = useFavicon(normalizeHost(target));
  if (favicon) {
    return (
      <img
        src={favicon}
        alt=""
        aria-hidden="true"
        className="size-6 shrink-0 rounded-[6px] object-contain"
      />
    );
  }
  return (
    <SettingsIconTile color="purple" size="md">
      <Link2 size={14} aria-hidden="true" />
    </SettingsIconTile>
  );
}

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
  addingLink: boolean;
  duplicatingLink?: boolean;
  savingLink: boolean;
  formError?: string;
  onSelect: (id: string) => void;
  onOpenActions: (id: string) => void;
  setAddingLink: (adding: boolean) => void;
  setLinkTitle: (value: string) => void;
  setLinkTarget: (value: string) => void;
  saveLink: (title?: string, target?: string) => void;
  editLink: (entry: LinkView | null) => void;
  cancelForm?: () => void;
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
  addingLink,
  duplicatingLink = false,
  savingLink,
  formError = "",
  onSelect,
  onOpenActions,
  setAddingLink,
  setLinkTitle,
  setLinkTarget,
  saveLink,
  editLink,
  cancelForm,
  onSaveAlias,
  onClearAlias,
  onSaveHotkey,
  onClearHotkey,
}: QuicklinksSettingsPageProps) {
  const { t } = useI18n();
  const showForm = addingLink || Boolean(editingLink);
  const formMode = editingLink ? "edit" : duplicatingLink ? "duplicate" : "create";
  const closeForm = () => {
    if (cancelForm) {
      cancelForm();
      return;
    }
    editLink(null);
    setAddingLink(false);
  };

  const rows: CommandRowData[] = links.map((link) => {
    const commandId = link.id.startsWith("link:") ? link.id : `link:${link.id}`;
    return {
      id: commandId,
      title: link.title,
      subtitle: link.valid ? link.target : `${link.target} · ${link.error ?? t("settings.links.invalidUrl")}`,
      icon: <QuicklinkIcon target={link.target} />,
      alias: aliasMap.get(commandId) ?? null,
      shortcut: hotkeyMap.get(commandId) ?? null,
      conflict: conflictMap.get(commandId) ?? null,
      badge: (
        <SettingsIconButton
          ghost
          title={t("settings.links.action.menuAria")}
          ariaLabel={t("settings.links.action.menuAria")}
          onClick={() => onOpenActions(commandId)}
        >
          <MoreHorizontal size={14} aria-hidden="true" />
        </SettingsIconButton>
      ),
    };
  });

  return (
    <>
      <SettingsHeroCard
        icon={
          <SettingsIconTile color="purple" size="lg">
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
        <SettingsAddRow
          label={t("settings.quicklinks.addRow")}
          onClick={() => {
            editLink(null);
            setLinkTitle("");
            setLinkTarget("");
            setAddingLink(true);
          }}
        />
      </SettingsCard>

      <SettingsFootnote>{t("settings.links.note")}</SettingsFootnote>

      <QuicklinkFormDialog
        open={showForm}
        mode={formMode}
        initialTitle={linkTitle}
        initialTarget={linkTarget}
        platform={platform}
        saving={savingLink}
        error={formError}
        onSave={(nextTitle, nextTarget) => {
          setLinkTitle(nextTitle);
          setLinkTarget(nextTarget);
          saveLink(nextTitle, nextTarget);
        }}
        onClose={closeForm}
      />
    </>
  );
}
