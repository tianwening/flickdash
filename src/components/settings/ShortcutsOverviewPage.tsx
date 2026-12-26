import { useState } from "react";
import { Search } from "lucide-react";
import { useI18n, translateText } from "../../i18n/i18n";
import { ListArtwork, type ArtName } from "../icons/Artwork";
import { WindowLayoutGlyph, isWindowLayoutCommandId } from "../icons/WindowLayoutGlyph";
import { builtinIconName } from "../icons/BuiltinIcons";
import { CommandIcon } from "./CommandIcon";
import { CommandListCard, type CommandRowData } from "./CommandListCard";
import { QuicklinkIcon } from "./QuicklinksSettingsPage";
import {
  SettingsCard,
  SettingsFootnote,
  SettingsGroupTitle,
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
  group: "app" | "clipboard" | "quicklinks" | "snippets" | "files" | "window" | "bookmarks" | "browser" | "extension" | "builtin";
  groupTitle?: string;
  target?: string;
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

function groupArt(entry: OverviewCommandEntry): ArtName {
  switch (entry.group) {
    case "app":
      return "apps";
    case "clipboard":
      return "clipboard";
    case "quicklinks":
      return "quicklinks";
    case "snippets":
      return "snippets";
    case "files":
      return "files";
    case "window":
      return "layout";
    case "bookmarks":
      return "bookmarks";
    case "extension":
      return "plugins";
    case "builtin":
      return builtinIconName(entry.id);
    default:
      return "generic";
  }
}

function groupIcon(entry: OverviewCommandEntry) {
  if (isWindowLayoutCommandId(entry.id)) return <WindowLayoutGlyph commandId={entry.id} />;
  return <ListArtwork name={groupArt(entry)} />;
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
      case "browser":
        return t("settings.nav.browser");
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
                <CommandIcon id={entry.id} size={24} fallback={groupIcon(entry)} />
              ) : entry.group === "quicklinks" && entry.target ? (
                <QuicklinkIcon target={entry.target} />
              ) : (
                groupIcon(entry)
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
