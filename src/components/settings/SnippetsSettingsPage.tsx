import { useI18n } from "../../i18n/i18n";
import type { Snippet } from "../../types";
import { CommandListCard, type CommandRowData } from "./CommandListCard";
import {
  SettingsCard,
  SettingsGroupTitle,
  SettingsHeroCard,
  SettingsArtTile,
  SettingsRowC,
} from "./Controls";
import {
  SET_EMPTY_HINT,
  SET_ICON,
  SET_ICON_GRADIENTS,
  SET_ICON_SIZES,
  SET_MUTED,
} from "./styles";

interface SnippetsSettingsPageProps {
  snippets: Snippet[];
  platform: string;
  selectedId: string | null;
  aliasMap: Map<string, string>;
  hotkeyMap: Map<string, string>;
  conflictMap: Map<string, string>;
  onSelect: (id: string) => void;
  onSaveAlias: (commandId: string, alias: string) => void;
  onClearAlias: (commandId: string) => void;
  onSaveHotkey: (commandId: string, shortcut: string) => void;
  onClearHotkey: (commandId: string) => void;
}

export function SnippetsSettingsPage({
  snippets,
  platform,
  selectedId,
  aliasMap,
  hotkeyMap,
  conflictMap,
  onSelect,
  onSaveAlias,
  onClearAlias,
  onSaveHotkey,
  onClearHotkey,
}: SnippetsSettingsPageProps) {
  const { t } = useI18n();

  const commandRows: CommandRowData[] = [
    {
      id: "builtin:snippets",
      title: t("builtin.snippets.title"),
      icon: (
        <SettingsArtTile name="snippets" size={24} />
      ),
      alias: aliasMap.get("builtin:snippets") ?? null,
      shortcut: hotkeyMap.get("builtin:snippets") ?? null,
      conflict: conflictMap.get("builtin:snippets") ?? null,
    },
  ];

  return (
    <>
      <SettingsHeroCard
        icon={
        <SettingsArtTile name="snippets" size={34} />
        }
        title={t("settings.nav.snippets")}
        description={t("settings.page.snippets.subtitle")}
      />

      <SettingsGroupTitle>{t("settings.commandsHeading")}</SettingsGroupTitle>
      <SettingsCard>
        <CommandListCard
          items={commandRows}
          platform={platform}
          selectedId={selectedId}
          emptyText={t("snippets.empty")}
          onSelect={onSelect}
          onSaveAlias={onSaveAlias}
          onClearAlias={onClearAlias}
          onSaveHotkey={onSaveHotkey}
          onClearHotkey={onClearHotkey}
        />
      </SettingsCard>

      <SettingsGroupTitle>{t("settings.page.snippets.listHeading")}</SettingsGroupTitle>
      <SettingsCard>
        {snippets.length === 0 ? (
          <div className={SET_EMPTY_HINT}>{t("snippets.empty")}</div>
        ) : (
          snippets.map((snippet) => (
            <SettingsRowC
              key={snippet.id}
              indent
              leading={
                <span
                  className={`${SET_ICON} ${SET_ICON_SIZES.md} ${SET_ICON_GRADIENTS.pink}`}
                  style={{ fontSize: 11, fontWeight: 700 }}
                >
                  {(snippet.name || snippet.keyword || "@").slice(0, 1).toUpperCase()}
                </span>
              }
              label={snippet.name || snippet.keyword}
              sub={snippet.keyword}
            >
              <span className={SET_MUTED}>{snippet.body.slice(0, 32)}</span>
            </SettingsRowC>
          ))
        )}
      </SettingsCard>
    </>
  );
}
