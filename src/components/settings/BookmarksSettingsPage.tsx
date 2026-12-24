import { Bookmark } from "lucide-react";
import { useEffect, useState } from "react";
import { useI18n } from "../../i18n/i18n";
import { bookmarkBrowsers, settingsGet, settingsSet } from "../../ipc";
import { CommandListCard, type CommandRowData } from "./CommandListCard";
import {
  SettingsCard,
  SettingsFootnote,
  SettingsGroupTitle,
  SettingsHeroCard,
  SettingsIconTile,
  SettingsRowC,
  SettingsSwitch,
} from "./Controls";

const BOOKMARK_BROWSERS_SETTING = "bookmarks.browsers";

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
  const [browsers, setBrowsers] = useState<
    { browser: string; profiles: string[]; count: number }[]
  >([]);
  const [enabled, setEnabled] = useState<string[] | null>(null);

  useEffect(() => {
    let cancelled = false;
    void bookmarkBrowsers()
      .then((rows) => {
        if (!cancelled) setBrowsers(rows);
      })
      .catch(() => undefined);
    void settingsGet(BOOKMARK_BROWSERS_SETTING)
      .then((raw) => {
        if (cancelled) return;
        if (!raw) {
          setEnabled(null);
          return;
        }
        try {
          const parsed = JSON.parse(raw);
          setEnabled(Array.isArray(parsed) ? parsed.map(String) : null);
        } catch {
          setEnabled(null);
        }
      })
      .catch(() => undefined);
    return () => {
      cancelled = true;
    };
  }, []);

  const isEnabled = (browser: string) =>
    enabled === null ? true : enabled.includes(browser);

  const toggleBrowser = (browser: string, next: boolean) => {
    const current = enabled ?? browsers.map((row) => row.browser);
    const updated = next
      ? Array.from(new Set([...current, browser]))
      : current.filter((id) => id !== browser);
    setEnabled(updated);
    void settingsSet(BOOKMARK_BROWSERS_SETTING, JSON.stringify(updated)).catch(
      () => setEnabled(enabled),
    );
  };

  const rows: CommandRowData[] = [
    {
      id: "builtin:bookmarks",
      title: t("builtin.bookmarks.title"),
      icon: (
        <SettingsIconTile color="sc-c-teal" size="md">
          <Bookmark size={14} aria-hidden="true" />
        </SettingsIconTile>
      ),
      alias: aliasMap.get("builtin:bookmarks") ?? null,
      shortcut: hotkeyMap.get("builtin:bookmarks") ?? null,
      conflict: conflictMap.get("builtin:bookmarks") ?? null,
    },
  ];

  return (
    <>
      <SettingsHeroCard
        icon={
          <SettingsIconTile color="sc-c-teal" size="lg">
            <Bookmark size={24} aria-hidden="true" />
          </SettingsIconTile>
        }
        title={t("settings.nav.bookmarks")}
        description={t("settings.page.bookmarks.subtitle")}
      />

      <SettingsGroupTitle>{t("settings.commandsHeading")}</SettingsGroupTitle>
      <SettingsCard>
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
      </SettingsCard>

      <SettingsGroupTitle>
        {t("settings.page.bookmarks.browserGroup")}
      </SettingsGroupTitle>
      <SettingsCard>
        {browsers.length === 0 ? (
          <SettingsRowC label={t("settings.page.bookmarks.browserEmpty")} />
        ) : (
          browsers.map((row) => {
            const label =
              row.browser === "chrome"
                ? t("settings.page.bookmarks.browser.chrome")
                : row.browser === "edge"
                  ? t("settings.page.bookmarks.browser.edge")
                  : row.browser === "brave"
                    ? t("settings.page.bookmarks.browser.brave")
                    : row.browser === "arc"
                      ? t("settings.page.bookmarks.browser.arc")
                      : row.browser === "vivaldi"
                        ? t("settings.page.bookmarks.browser.vivaldi")
                        : row.browser === "firefox"
                          ? t("settings.page.bookmarks.browser.firefox")
                          : row.browser;
            const detail = [
              t("settings.page.bookmarks.browserCount", { count: row.count }),
              row.profiles.length
                ? t("settings.page.bookmarks.browserProfile", {
                    profile: row.profiles.join("、"),
                  })
                : "",
            ]
              .filter(Boolean)
              .join(" · ");
            return (
              <SettingsRowC
                key={row.browser}
                label={label}
                sub={detail}
              >
                <SettingsSwitch
                  checked={isEnabled(row.browser)}
                  ariaLabel={label}
                  onCheckedChange={(next) => toggleBrowser(row.browser, next)}
                />
              </SettingsRowC>
            );
          })
        )}
      </SettingsCard>
      <SettingsFootnote>{t("settings.page.bookmarks.sourceDesc")}</SettingsFootnote>
    </>
  );
}
