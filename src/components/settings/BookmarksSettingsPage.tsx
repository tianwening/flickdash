import { Bookmark } from "lucide-react";
import { useI18n } from "../../i18n/i18n";
import { CommandListCard, type CommandRowData } from "./CommandListCard";
import { SettingsGroup, SettingsRow } from "./SettingsGroup";

interface BookmarksSettingsPageProps {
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

export function BookmarksSettingsPage({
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
}: BookmarksSettingsPageProps) {
  const { t } = useI18n();

  const rows: CommandRowData[] = [
    {
      id: "builtin:bookmarks",
      title: t("builtin.bookmarks.title"),
      subtitle: t("builtin.bookmarks.description"),
      icon: (
        <span className="inline-flex h-[30px] w-[30px] items-center justify-center rounded-[8px] bg-gradient-to-br from-teal-500 to-teal-600 text-white">
          <Bookmark size={15} aria-hidden="true" />
        </span>
      ),
      alias: aliasMap.get("builtin:bookmarks") ?? null,
      shortcut: hotkeyMap.get("builtin:bookmarks") ?? null,
      conflict: conflictMap.get("builtin:bookmarks") ?? null,
    },
  ];

  return (
    <div className="space-y-5">
      <SettingsGroup title={t("settings.commandsHeading")}>
        <CommandListCard
          items={rows}
          platform={platform}
          selectedId={selectedId}
          emptyText={t("settings.page.bookmarks.empty")}
          onSelect={onSelect}
          onSaveAlias={onSaveAlias}
          onClearAlias={onClearAlias}
          onSaveHotkey={onSaveHotkey}
          onClearHotkey={onClearHotkey}
        />
      </SettingsGroup>

      <SettingsGroup title={t("settings.page.bookmarks.sourceGroup")}>
        <SettingsRow
          title={t("settings.page.bookmarks.sourceTitle")}
          description={t("settings.page.bookmarks.sourceDesc")}
        >
          <span className="text-[12px] text-faint-foreground">
            {t("settings.privacy.localOnlyBadge")}
          </span>
        </SettingsRow>
      </SettingsGroup>
    </div>
  );
}
