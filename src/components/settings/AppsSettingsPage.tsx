import { AppWindow } from "lucide-react";
import { useI18n } from "../../i18n/i18n";
import { Button } from "../ui/button";
import { CommandIcon } from "./CommandIcon";
import { CommandListCard, type CommandRowData } from "./CommandListCard";
import { SettingsGroup, SettingsRow } from "./SettingsGroup";

export type AppsFilter = "all" | "recent" | "no-alias";

export interface AppCommandEntry {
  id: string;
  title: string;
  subtitle: string | null;
  alias: string | null;
  shortcut: string | null;
  conflict: string | null;
  recent?: boolean;
}

interface AppsSettingsPageProps {
  apps: AppCommandEntry[];
  indexedCount: number;
  filter: AppsFilter;
  platform: string;
  selectedId: string | null;
  rescanning: boolean;
  onSelect: (id: string) => void;
  onRescan: () => void;
  onSaveAlias: (id: string, alias: string) => void;
  onClearAlias: (id: string) => void;
  onSaveHotkey: (id: string, shortcut: string) => void;
  onClearHotkey: (id: string) => void;
}

export function AppsSettingsPage({
  apps,
  indexedCount,
  filter,
  platform,
  selectedId,
  rescanning,
  onSelect,
  onRescan,
  onSaveAlias,
  onClearAlias,
  onSaveHotkey,
  onClearHotkey,
}: AppsSettingsPageProps) {
  const { t } = useI18n();

  const filtered = apps.filter((entry) => {
    if (filter === "no-alias") return !entry.alias;
    if (filter === "recent") return entry.recent !== false;
    return true;
  });

  const rows: CommandRowData[] = filtered.map((entry) => ({
    id: entry.id,
    title: entry.title,
    subtitle: entry.subtitle,
    icon: (
      <CommandIcon
        id={entry.id}
        fallback={
          <span className="inline-flex h-[30px] w-[30px] items-center justify-center rounded-[8px] bg-gradient-to-br from-blue-500 to-blue-600 text-white">
            <AppWindow size={15} aria-hidden="true" />
          </span>
        }
      />
    ),
    alias: entry.alias,
    shortcut: entry.shortcut,
    conflict: entry.conflict,
  }));

  return (
    <div className="space-y-5">
      <SettingsGroup title={t("settings.nav.apps")}>
        <SettingsRow
          title={t("settings.page.apps.indexedTitle")}
          description={t("settings.page.apps.indexedCount", { count: indexedCount })}
        >
          <Button
            type="button"
            variant="ghost"
            size="xs"
            disabled={rescanning}
            onClick={onRescan}
          >
            {rescanning
              ? t("settings.page.apps.rescanning")
              : t("settings.page.apps.rescan")}
          </Button>
        </SettingsRow>
      </SettingsGroup>

      <SettingsGroup title={t("settings.commandsHeading")}>
        <CommandListCard
          items={rows}
          platform={platform}
          selectedId={selectedId}
          emptyText={t("settings.page.apps.empty")}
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
