import { useState } from "react";
import { useI18n } from "../../i18n/i18n";
import { fileRootsPick } from "../../ipc";
import { formatDisplayPath } from "../../lib/fileSearchLogic";
import { CommandListCard, type CommandRowData } from "./CommandListCard";
import {
  SettingsAddRow,
  SettingsCard,
  SettingsFootnote,
  SettingsGroupTitle,
  SettingsHeroCard,
  SettingsArtTile,
  SettingsRemovableRow,
} from "./Controls";
import {
  SET_CONFLICT,
} from "./styles";

interface FilesSettingsPageProps {
  authorizedRoots: string[];
  truncated?: boolean;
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
  truncated = false,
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
  const [busy, setBusy] = useState(false);

  const handlePickRoot = async () => {
    if (busy) return;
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
        <SettingsArtTile name="files" size={24} />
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
          <SettingsArtTile name="files" size={34} />
        }
        title={t("settings.nav.files")}
        description={t("settings.page.files.subtitle")}
      />

      {error ? (
        <SettingsFootnote>
          <span className={SET_CONFLICT} role="alert">{error}</span>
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
              <SettingsArtTile name="files" size={24} />
            }
            label={formatDisplayPath(root)}
            removeLabel={t("common.remove")}
            onRemove={() => onRevokeRoot(root)}
          />
        ))}
        <SettingsAddRow
          label={t("settings.files.addFolder")}
          disabled={busy}
          onClick={() => void handlePickRoot()}
        />
      </SettingsCard>

      <SettingsFootnote>{t("settings.files.footnote")}</SettingsFootnote>
      {truncated && authorizedRoots.length > 0 ? (
        <SettingsFootnote>{t("files.notice.truncated")}</SettingsFootnote>
      ) : null}
    </>
  );
}
