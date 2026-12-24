import { LayoutGrid } from "lucide-react";
import { useI18n } from "../../i18n/i18n";
import { CommandListCard, type CommandRowData } from "./CommandListCard";
import {
  SettingsCard,
  SettingsFootnote,
  SettingsGroupTitle,
  SettingsHeroCard,
  SettingsIconTile,
} from "./Controls";

export interface LayoutCommandSummary {
  id: string;
  title: string;
  subtitle: string | null;
}

interface WindowLayoutSettingsPageProps {
  commands: LayoutCommandSummary[];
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

export function WindowLayoutSettingsPage({
  commands,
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
}: WindowLayoutSettingsPageProps) {
  const { t } = useI18n();

  const rows: CommandRowData[] = [
    {
      id: "builtin:window-layout",
      title: t("builtin.window-layout.title"),
      icon: (
        <SettingsIconTile color="sc-c-indigo" size="md">
          <LayoutGrid size={14} aria-hidden="true" />
        </SettingsIconTile>
      ),
      alias: aliasMap.get("builtin:window-layout") ?? null,
      shortcut: hotkeyMap.get("builtin:window-layout") ?? null,
      conflict: conflictMap.get("builtin:window-layout") ?? null,
    },
    ...commands.map((cmd) => ({
      id: cmd.id,
      title: cmd.title,
      icon: (
        <SettingsIconTile color="sc-c-indigo" size="md">
          <LayoutGrid size={14} aria-hidden="true" />
        </SettingsIconTile>
      ),
      alias: aliasMap.get(cmd.id) ?? null,
      shortcut: hotkeyMap.get(cmd.id) ?? null,
      conflict: conflictMap.get(cmd.id) ?? null,
    })),
  ];

  return (
    <>
      <SettingsHeroCard
        icon={
          <SettingsIconTile color="sc-c-indigo" size="lg">
            <LayoutGrid size={24} aria-hidden="true" />
          </SettingsIconTile>
        }
        title={t("settings.nav.window")}
        description={t("settings.page.window.subtitle")}
      />

      <SettingsGroupTitle>{t("settings.page.window.layoutsHeading")}</SettingsGroupTitle>
      <SettingsCard>
        <CommandListCard
          items={rows}
          platform={platform}
          selectedId={selectedId}
          emptyText={t("settings.page.window.empty")}
          onSelect={onSelect}
          onSaveAlias={onSaveAlias}
          onClearAlias={onClearAlias}
          onSaveHotkey={onSaveHotkey}
          onClearHotkey={onClearHotkey}
        />
      </SettingsCard>

      <SettingsFootnote>{t("settings.window.footnote")}</SettingsFootnote>
    </>
  );
}
