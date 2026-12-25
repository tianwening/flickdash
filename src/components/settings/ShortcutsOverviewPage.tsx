import { useState } from "react";
import {
  AppWindow,
  ArrowUpRight,
  Blocks,
  Bookmark,
  ClipboardList,
  FileSearch,
  LayoutGrid,
  Scissors,
  Search,
} from "lucide-react";
import { useI18n, translateText } from "../../i18n/i18n";
import { CommandIcon } from "./CommandIcon";
import { CommandListCard, type CommandRowData } from "./CommandListCard";
import {
  SettingsCard,
  SettingsFootnote,
  SettingsGroupTitle,
  SettingsIconTile,
  type IconColorClass,
} from "./Controls";
import {
  SET_EMPTY_HINT,
  SET_GROW,
  SET_LIST_HEAD,
  SET_SEARCH_FIELD,
} from "./styles";

export type ShortcutsFilter = "all" | "alias" | "hotkey" | "conflict";

export interface OverviewCommandEntry {
  id: string;
  title: string;
  group: "app" | "clipboard" | "quicklinks" | "snippets" | "files" | "window" | "bookmarks" | "extension" | "builtin";
  groupTitle?: string;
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
  onSaveAlias?: (id: string, alias: string) => void;
  onClearAlias?: (id: string) => void;
  onSaveHotkey?: (id: string, shortcut: string) => void;
  onClearHotkey?: (id: string) => void;
}

function groupColor(group: OverviewCommandEntry["group"]): IconColorClass {
  switch (group) {
    case "app":
      return "blue";
    case "clipboard":
      return "orange";
    case "quicklinks":
      return "purple";
    case "snippets":
      return "pink";
    case "files":
      return "cyan";
    case "window":
      return "indigo";
    case "bookmarks":
      return "teal";
    default:
      return "gray";
  }
}

function groupIcon(group: OverviewCommandEntry["group"]) {
  const color = groupColor(group);
  switch (group) {
    case "app":
      return (
        <SettingsIconTile color={color} size="md">
          <AppWindow size={14} aria-hidden="true" />
        </SettingsIconTile>
      );
    case "clipboard":
      return (
        <SettingsIconTile color={color} size="md">
          <ClipboardList size={14} aria-hidden="true" />
        </SettingsIconTile>
      );
    case "quicklinks":
      return (
        <SettingsIconTile color={color} size="md">
          <ArrowUpRight size={14} aria-hidden="true" />
        </SettingsIconTile>
      );
    case "snippets":
      return (
        <SettingsIconTile color={color} size="md">
          <Scissors size={14} aria-hidden="true" />
        </SettingsIconTile>
      );
    case "files":
      return (
        <SettingsIconTile color={color} size="md">
          <FileSearch size={14} aria-hidden="true" />
        </SettingsIconTile>
      );
    case "window":
      return (
        <SettingsIconTile color={color} size="md">
          <LayoutGrid size={14} aria-hidden="true" />
        </SettingsIconTile>
      );
    case "bookmarks":
      return (
        <SettingsIconTile color={color} size="md">
          <Bookmark size={14} aria-hidden="true" />
        </SettingsIconTile>
      );
    default:
      return (
        <SettingsIconTile color={color} size="md">
          <Blocks size={14} aria-hidden="true" />
        </SettingsIconTile>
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
  onSaveAlias,
  onClearAlias,
  onSaveHotkey,
  onClearHotkey,
}: ShortcutsOverviewPageProps) {
  const { t } = useI18n();
  const [query, setQuery] = useState("");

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

  const needle = query.trim().toLowerCase();
  const filtered = items.filter((entry) => {
    if (filter === "alias" && !entry.alias) return false;
    if (filter === "hotkey" && !entry.shortcut) return false;
    if (filter === "conflict" && !entry.conflict) return false;
    if (!needle) return true;
    const label = entry.groupTitle ?? groupLabel(entry.group);
    const hay = `${translateText(entry.title)} ${label} ${entry.alias ?? ""} ${entry.shortcut ?? ""}`.toLowerCase();
    return hay.includes(needle);
  });

  const grouped = new Map<string, OverviewCommandEntry[]>();
  for (const entry of filtered) {
    const key = entry.groupTitle ?? groupLabel(entry.group);
    const bucket = grouped.get(key) ?? [];
    bucket.push(entry);
    grouped.set(key, bucket);
  }

  const editable = Boolean(onSaveAlias && onSaveHotkey);

  return (
    <>
      <label className={SET_SEARCH_FIELD}>
        <Search size={14} aria-hidden="true" />
        <input
          type="text"
          value={query}
          placeholder={t("settings.page.shortcuts.searchPlaceholder")}
          aria-label={t("settings.page.shortcuts.searchPlaceholder")}
          onChange={(event) => setQuery(event.target.value)}
        />
      </label>

      <div className={SET_LIST_HEAD}>
        <span className={SET_GROW}>{t("settings.table.command")}</span>
        <span style={{ width: 92, textAlign: "right" }}>{t("settings.trigger.aliasColumn")}</span>
        <span style={{ width: 124, textAlign: "right" }}>{t("settings.trigger.hotkeyColumn")}</span>
      </div>

      {grouped.size === 0 ? (
        <div className={SET_EMPTY_HINT}>{t("settings.page.shortcuts.empty")}</div>
      ) : (
        Array.from(grouped.entries()).map(([heading, entries]) => {
          const rows: CommandRowData[] = entries.map((entry) => ({
            id: entry.id,
            title: translateText(entry.title),
            icon:
              entry.group === "app" ? (
                <CommandIcon id={entry.id} size={24} fallback={groupIcon(entry.group)} />
              ) : (
                groupIcon(entry.group)
              ),
            alias: entry.alias,
            shortcut: entry.shortcut,
            conflict: entry.conflict,
          }));
          return (
            <div key={heading}>
              <SettingsGroupTitle>{heading}</SettingsGroupTitle>
              <SettingsCard>
                <CommandListCard
                  items={rows}
                  platform={platform}
                  selectedId={selectedId}
                  emptyText={t("settings.page.shortcuts.empty")}
                  readOnly={!editable}
                  onSelect={onSelect}
                  onSaveAlias={onSaveAlias}
                  onClearAlias={onClearAlias}
                  onSaveHotkey={onSaveHotkey}
                  onClearHotkey={onClearHotkey}
                  onJump={(id) => {
                    const match = entries.find((entry) => entry.id === id);
                    if (match) onJump(match);
                  }}
                />
              </SettingsCard>
            </div>
          );
        })
      )}

      <SettingsFootnote>{t("settings.page.shortcuts.footnote")}</SettingsFootnote>
    </>
  );
}
