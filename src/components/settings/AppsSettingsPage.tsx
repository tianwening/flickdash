import { useEffect, useState } from "react";
import { AppWindow, Search } from "lucide-react";
import { errorMessage, useI18n } from "../../i18n/i18n";
import { settingsGet, settingsSet } from "../../ipc";
import { CommandIcon } from "./CommandIcon";
import { CommandListCard, type CommandRowData } from "./CommandListCard";
import {
  SettingsButton,
  SettingsCard,
  SettingsFootnote,
  SettingsGroupTitle,
  SettingsHeroCard,
  SettingsIconTile,
  SettingsRowC,
  SettingsSwitch,
} from "./Controls";
import {
  SET_CMD_COLS,
  SET_CONFLICT,
  SET_MUTED,
  SET_SEARCH_FIELD,
} from "./styles";

const APPS_ENABLED_SETTING = "apps.enabled";
const APPS_INCLUDE_SYSTEM_SETTINGS_SETTING = "apps.include_system_settings";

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
  const [query, setQuery] = useState("");
  const [appsEnabled, setAppsEnabled] = useState(true);
  const [includeSystemSettings, setIncludeSystemSettings] = useState(false);
  const [toggleError, setToggleError] = useState("");
  const needle = query.trim().toLowerCase();

  useEffect(() => {
    let cancelled = false;
    void Promise.all([
      settingsGet(APPS_ENABLED_SETTING).catch(() => null),
      settingsGet(APPS_INCLUDE_SYSTEM_SETTINGS_SETTING).catch(() => null),
    ]).then(([enabledRaw, includeRaw]) => {
      if (cancelled) return;
      if (enabledRaw === "false") setAppsEnabled(false);
      else if (enabledRaw === "true") setAppsEnabled(true);
      if (includeRaw === "true") setIncludeSystemSettings(true);
      else if (includeRaw === "false") setIncludeSystemSettings(false);
    });
    return () => {
      cancelled = true;
    };
  }, []);

  const handleAppsEnabledChange = (next: boolean) => {
    const prev = appsEnabled;
    setToggleError("");
    setAppsEnabled(next);
    void settingsSet(APPS_ENABLED_SETTING, next ? "true" : "false").catch((failure) => {
      setAppsEnabled(prev);
      setToggleError(errorMessage(failure));
    });
  };

  const handleIncludeSystemSettingsChange = (next: boolean) => {
    const prev = includeSystemSettings;
    setToggleError("");
    setIncludeSystemSettings(next);
    void settingsSet(APPS_INCLUDE_SYSTEM_SETTINGS_SETTING, next ? "true" : "false").catch(
      (failure) => {
        setIncludeSystemSettings(prev);
        setToggleError(errorMessage(failure));
      },
    );
  };

  const filtered = apps.filter((entry) => {
    if (filter === "no-alias") return !entry.alias;
    if (filter === "recent") return entry.recent !== false;
    if (needle) {
      const hay = `${entry.title} ${entry.subtitle ?? ""} ${entry.alias ?? ""}`.toLowerCase();
      if (!hay.includes(needle)) return false;
    }
    return true;
  });

  const rows: CommandRowData[] = filtered.map((entry) => ({
    id: entry.id,
    title: entry.title,
    icon: (
      <CommandIcon
        id={entry.id}
        size={24}
        fallback={
          <SettingsIconTile color="blue" size="md">
            <AppWindow size={14} aria-hidden="true" />
          </SettingsIconTile>
        }
      />
    ),
    alias: entry.alias,
    shortcut: entry.shortcut,
    conflict: entry.conflict,
  }));

  return (
    <>
      <SettingsHeroCard
        icon={
          <SettingsIconTile color="blue" size="lg">
            <AppWindow size={24} aria-hidden="true" />
          </SettingsIconTile>
        }
        title={t("settings.nav.apps")}
        description={t("settings.page.apps.subtitle")}
        trailing={
          <SettingsSwitch
            checked={appsEnabled}
            ariaLabel={t("settings.nav.apps")}
            onCheckedChange={handleAppsEnabledChange}
          />
        }
      />

      {toggleError ? (
        <SettingsFootnote>
          <span className={SET_CONFLICT} role="alert">{toggleError}</span>
        </SettingsFootnote>
      ) : null}

      <SettingsGroupTitle>{t("settings.advanced.indexGroup")}</SettingsGroupTitle>
      <SettingsCard>
        <SettingsRowC label={t("settings.page.apps.indexedTitle")}>
          <div className={SET_CMD_COLS}>
            <span className={SET_MUTED}>
              {t("settings.page.apps.indexedCount", { count: indexedCount })}
            </span>
            <SettingsButton disabled={rescanning} onClick={onRescan}>
              {rescanning
                ? t("settings.page.apps.rescanning")
                : t("settings.page.apps.rescan")}
            </SettingsButton>
          </div>
        </SettingsRowC>
        <SettingsRowC label={t("settings.page.apps.includeSystemSettings")}>
          <SettingsSwitch
            checked={includeSystemSettings}
            ariaLabel={t("settings.page.apps.includeSystemSettings")}
            onCheckedChange={handleIncludeSystemSettingsChange}
          />
        </SettingsRowC>
      </SettingsCard>

      <SettingsGroupTitle>{t("settings.page.apps.listHeading")}</SettingsGroupTitle>
      <label className={SET_SEARCH_FIELD}>
        <Search size={14} aria-hidden="true" />
        <input
          type="text"
          value={query}
          placeholder={t("settings.page.apps.filterPlaceholder")}
          aria-label={t("settings.page.apps.filterPlaceholder")}
          onChange={(event) => setQuery(event.target.value)}
        />
      </label>

      <SettingsCard>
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
      </SettingsCard>
    </>
  );
}
