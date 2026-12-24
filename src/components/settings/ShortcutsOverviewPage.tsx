import { AppWindow, ArrowUpRight, Blocks, ClipboardList, FileSearch, LayoutGrid, Scissors, Bookmark } from "lucide-react";
import { useI18n, translateText } from "../../i18n/i18n";
import { formatShortcut } from "../../settings/settings";
import { CommandIcon } from "./CommandIcon";
import { CommandListCard, type CommandRowData } from "./CommandListCard";
import { SettingsGroup } from "./SettingsGroup";

export type ShortcutsFilter = "all" | "alias" | "hotkey" | "conflict";

export interface OverviewCommandEntry {
  id: string;
  title: string;
  group: "app" | "clipboard" | "quicklinks" | "snippets" | "files" | "window" | "bookmarks" | "extension" | "builtin";
  alias: string | null;
  shortcut: string | null;
  conflict: string | null;
}

interface ShortcutsOverviewPageProps {
  items: OverviewCommandEntry[];
  filter: ShortcutsFilter;
  platform: string;
  selectedId: string | null;
  onSelect: (id: string) => void;
  onJump: (entry: OverviewCommandEntry) => void;
}

function groupIcon(group: OverviewCommandEntry["group"]) {
  switch (group) {
    case "app":
      return (
        <span className="inline-flex h-[30px] w-[30px] items-center justify-center rounded-[8px] bg-gradient-to-br from-blue-500 to-blue-600 text-white">
          <AppWindow size={15} aria-hidden="true" />
        </span>
      );
    case "clipboard":
      return (
        <span className="inline-flex h-[30px] w-[30px] items-center justify-center rounded-[8px] bg-gradient-to-br from-amber-500 to-orange-600 text-white">
          <ClipboardList size={15} aria-hidden="true" />
        </span>
      );
    case "quicklinks":
      return (
        <span className="inline-flex h-[30px] w-[30px] items-center justify-center rounded-[8px] bg-gradient-to-br from-violet-500 to-purple-600 text-white">
          <ArrowUpRight size={15} aria-hidden="true" />
        </span>
      );
    case "snippets":
      return (
        <span className="inline-flex h-[30px] w-[30px] items-center justify-center rounded-[8px] bg-gradient-to-br from-rose-500 to-rose-600 text-white">
          <Scissors size={15} aria-hidden="true" />
        </span>
      );
    case "files":
      return (
        <span className="inline-flex h-[30px] w-[30px] items-center justify-center rounded-[8px] bg-gradient-to-br from-sky-500 to-sky-600 text-white">
          <FileSearch size={15} aria-hidden="true" />
        </span>
      );
    case "window":
      return (
        <span className="inline-flex h-[30px] w-[30px] items-center justify-center rounded-[8px] bg-gradient-to-br from-indigo-500 to-indigo-600 text-white">
          <LayoutGrid size={15} aria-hidden="true" />
        </span>
      );
    case "bookmarks":
      return (
        <span className="inline-flex h-[30px] w-[30px] items-center justify-center rounded-[8px] bg-gradient-to-br from-teal-500 to-teal-600 text-white">
          <Bookmark size={15} aria-hidden="true" />
        </span>
      );
    default:
      return (
        <span className="inline-flex h-[30px] w-[30px] items-center justify-center rounded-[8px] bg-gradient-to-br from-purple-500 to-violet-700 text-white">
          <Blocks size={15} aria-hidden="true" />
        </span>
      );
  }
}

export function ShortcutsOverviewPage({
  items,
  filter,
  platform,
  selectedId,
  onSelect,
  onJump,
}: ShortcutsOverviewPageProps) {
  const { t } = useI18n();

  const filtered = items.filter((entry) => {
    if (filter === "alias") return Boolean(entry.alias);
    if (filter === "hotkey") return Boolean(entry.shortcut);
    if (filter === "conflict") return Boolean(entry.conflict);
    return true;
  });

  const groupLabel = (group: OverviewCommandEntry["group"]) => {
    switch (group) {
      case "app":
        return t("settings.nav.apps");
      case "clipboard":
        return t("settings.nav.clipboard");
      case "quicklinks":
        return t("settings.nav.quicklinks");
      case "snippets":
        return t("settings.nav.snippets");
      case "files":
        return t("settings.nav.files");
      case "window":
        return t("settings.nav.window");
      case "bookmarks":
        return t("settings.nav.bookmarks");
      case "extension":
        return t("settings.nav.extensionsHeading");
      default:
        return t("settings.group.core");
    }
  };

  const rows: CommandRowData[] = filtered.map((entry) => ({
    id: entry.id,
    title: translateText(entry.title),
    subtitle: entry.conflict ?? groupLabel(entry.group),
    icon:
      entry.group === "app" ? (
        <CommandIcon id={entry.id} fallback={groupIcon(entry.group)} />
      ) : (
        groupIcon(entry.group)
      ),
    alias: entry.alias,
    shortcut: entry.shortcut ? formatShortcut(entry.shortcut, platform) : null,
    conflict: entry.conflict,
  }));

  return (
    <div className="space-y-5">
      <SettingsGroup title={t("settings.commandsHeading")}>
        <CommandListCard
          items={rows}
          platform={platform}
          selectedId={selectedId}
          emptyText={t("settings.page.shortcuts.empty")}
          readOnly
          onSelect={onSelect}
          onJump={(id) => {
            const match = filtered.find((entry) => entry.id === id);
            if (match) onJump(match);
          }}
        />
      </SettingsGroup>
    </div>
  );
}
