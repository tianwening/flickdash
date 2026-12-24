import { useState } from "react";
import { FileSearch, Folder } from "lucide-react";
import { useI18n } from "../../i18n/i18n";
import { fileRootsPick } from "../../ipc";
import { CommandListCard, type CommandRowData } from "./CommandListCard";
import {
  SettingsAddRow,
  SettingsCard,
  SettingsFootnote,
  SettingsGroupTitle,
  SettingsHeroCard,
  SettingsIconTile,
  SettingsRemovableRow,
} from "./Controls";

interface FilesSettingsPageProps {
  authorizedRoots: string[];
  onAuthorizeRoot: (root: string) => void;
  onRevokeRoot: (root: string) => void;
  error?: string;
  platform?: string;
  selectedId?: string | null;
  aliasMap?: Map<string, string>;
  hotkeyMap?: Map<string, string>;
  conflictMap?: Map<string, string>;
  onSelect?: (id: string) => void;
  onSaveAlias?: (commandId: string, alias: string) => void;
  onClearAlias?: (commandId: string) => void;
  onSaveHotkey?: (commandId: string, shortcut: string) => void;
  onClearHotkey?: (commandId: string) => void;
}

export function FilesSettingsPage({
  authorizedRoots,
  onAuthorizeRoot,
  onRevokeRoot,
  error = "",
  platform = "macos",
  selectedId = null,
  aliasMap,
  hotkeyMap,
  conflictMap,
  onSelect,
  onSaveAlias,
  onClearAlias,
  onSaveHotkey,
  onClearHotkey,
}: FilesSettingsPageProps) {
  const { t } = useI18n();
  const [, setBusy] = useState(false);

  const handlePickRoot = async () => {
    setBusy(true);
    try {
      const picked = await fileRootsPick();
      if (picked) onAuthorizeRoot(picked);
    } finally {
      setBusy(false);
    }
  };

  const commandRows: CommandRowData[] = [
    {
      id: "builtin:file-search",
      title: t("builtin.file-search.title"),
      icon: (
        <SettingsIconTile color="sc-c-cyan" size="md">
          <FileSearch size={14} aria-hidden="true" />
        </SettingsIconTile>
      ),
      alias: aliasMap?.get("builtin:file-search") ?? null,
      shortcut: hotkeyMap?.get("builtin:file-search") ?? null,
      conflict: conflictMap?.get("builtin:file-search") ?? null,
    },
  ];

  return (
    <>
      <SettingsHeroCard
        icon={
          <SettingsIconTile color="sc-c-cyan" size="lg">
            <FileSearch size={24} aria-hidden="true" />
          </SettingsIconTile>
        }
        title={t("settings.nav.files")}
        description={t("settings.page.files.subtitle")}
      />

      {error ? (
        <SettingsFootnote>
          <span className="sc-conflict-text" role="alert">{error}</span>
        </SettingsFootnote>
      ) : null}

      {onSaveAlias && onSaveHotkey ? (
        <>
          <SettingsGroupTitle>{t("settings.commandsHeading")}</SettingsGroupTitle>
          <SettingsCard>
            <CommandListCard
              items={commandRows}
              platform={platform}
              selectedId={selectedId}
              emptyText={t("settings.page.shortcuts.empty")}
              onSelect={onSelect}
              onSaveAlias={onSaveAlias}
              onClearAlias={onClearAlias}
              onSaveHotkey={onSaveHotkey}
              onClearHotkey={onClearHotkey}
            />
          </SettingsCard>
        </>
      ) : null}

      <SettingsGroupTitle>{t("settings.privacy.rootsHeading")}</SettingsGroupTitle>
      <SettingsCard>
        {authorizedRoots.map((root) => (
          <SettingsRemovableRow
            key={root}
            leading={
              <SettingsIconTile color="sc-c-cyan" size="md">
                <Folder size={14} aria-hidden="true" />
              </SettingsIconTile>
            }
            label={root}
            removeLabel={t("common.remove")}
            onRemove={() => onRevokeRoot(root)}
          />
        ))}
        <SettingsAddRow
          label={t("settings.files.addFolder")}
          onClick={() => void handlePickRoot()}
        />
      </SettingsCard>

      <SettingsFootnote>{t("settings.files.footnote")}</SettingsFootnote>
    </>
  );
}
