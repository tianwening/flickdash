import { Scissors } from "lucide-react";
import { useI18n } from "../../i18n/i18n";
import type { Snippet } from "../../types";
import { CommandListCard, type CommandRowData } from "./CommandListCard";
import { SettingsGroup, SettingsRow } from "./SettingsGroup";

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
      subtitle: t("builtin.snippets.description"),
      icon: (
        <span className="inline-flex h-[30px] w-[30px] items-center justify-center rounded-[8px] bg-gradient-to-br from-rose-500 to-rose-600 text-white">
          <Scissors size={15} aria-hidden="true" />
        </span>
      ),
      alias: aliasMap.get("builtin:snippets") ?? null,
      shortcut: hotkeyMap.get("builtin:snippets") ?? null,
      conflict: conflictMap.get("builtin:snippets") ?? null,
    },
  ];

  return (
    <div className="space-y-5">
      <SettingsGroup title={t("settings.commandsHeading")}>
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
      </SettingsGroup>

      <SettingsGroup title={t("settings.page.snippets.listHeading")}>
        {snippets.length === 0 ? (
          <div className="px-3.5 py-6 text-center text-[12px] text-faint-foreground">
            {t("snippets.empty")}
          </div>
        ) : (
          snippets.map((snippet) => (
            <SettingsRow
              key={snippet.id}
              title={snippet.name || snippet.keyword}
              description={snippet.body}
            >
              <span className="rounded-[6px] bg-sunken px-2 py-0.5 font-mono text-[11.5px] text-muted-foreground">
                {snippet.keyword}
              </span>
            </SettingsRow>
          ))
        )}
      </SettingsGroup>
    </div>
  );
}
