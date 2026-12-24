import { LayoutGrid } from "lucide-react";
import { useI18n } from "../../i18n/i18n";
import { CommandListCard, type CommandRowData } from "./CommandListCard";
import { SettingsGroup } from "./SettingsGroup";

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
      subtitle: t("builtin.window-layout.description"),
      icon: (
        <span className="inline-flex h-[30px] w-[30px] items-center justify-center rounded-[8px] bg-gradient-to-br from-indigo-500 to-indigo-600 text-white">
          <LayoutGrid size={15} aria-hidden="true" />
        </span>
      ),
      alias: aliasMap.get("builtin:window-layout") ?? null,
      shortcut: hotkeyMap.get("builtin:window-layout") ?? null,
      conflict: conflictMap.get("builtin:window-layout") ?? null,
    },
    ...commands.map((cmd) => ({
      id: cmd.id,
      title: cmd.title,
      subtitle: cmd.subtitle,
      icon: (
        <span className="inline-flex h-[30px] w-[30px] items-center justify-center rounded-[8px] bg-indigo-500/15 text-indigo-600 dark:text-indigo-400">
          <LayoutGrid size={14} aria-hidden="true" />
        </span>
      ),
      alias: aliasMap.get(cmd.id) ?? null,
      shortcut: hotkeyMap.get(cmd.id) ?? null,
      conflict: conflictMap.get(cmd.id) ?? null,
    })),
  ];

  return (
    <div className="space-y-5">
      <SettingsGroup title={t("settings.commandsHeading")}>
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
      </SettingsGroup>
    </div>
  );
}
