import { Type } from "lucide-react";
import { useI18n } from "../../i18n/i18n";
import type { Snippet } from "../../types";
import { CommandListCard, type CommandRowData } from "./CommandListCard";
import {
  SettingsCard,
  SettingsGroupTitle,
  SettingsHeroCard,
  SettingsIconTile,
  SettingsRowC,
} from "./Controls";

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
        <SettingsIconTile color="sc-c-pink" size="md">
          <Type size={14} aria-hidden="true" />
        </SettingsIconTile>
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
          <SettingsIconTile color="sc-c-pink" size="lg">
            <Type size={24} aria-hidden="true" />
          </SettingsIconTile>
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
          <div className="sc-empty-hint">{t("snippets.empty")}</div>
        ) : (
          snippets.map((snippet) => (
            <SettingsRowC
              key={snippet.id}
              indent
              leading={
                <span
                  className="sc-ico md sc-c-pink"
                  style={{ fontSize: 11, fontWeight: 700 }}
                >
                  {(snippet.name || snippet.keyword || "@").slice(0, 1).toUpperCase()}
                </span>
              }
              label={snippet.name || snippet.keyword}
              sub={snippet.keyword}
            >
              <span className="sc-muted">{snippet.body.slice(0, 32)}</span>
            </SettingsRowC>
          ))
        )}
      </SettingsCard>
    </>
  );
}
