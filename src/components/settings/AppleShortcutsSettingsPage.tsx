import { useI18n } from "../../i18n/i18n";
import { platformModifier } from "../../interaction/contract";
import { CommandListCard, type CommandRowData } from "./CommandListCard";
import {
  SettingsArtTile,
  SettingsCard,
  SettingsFootnote,
  SettingsGroupTitle,
  SettingsHeroCard,
  SettingsRowC,
  SettingsSwitch,
} from "./Controls";

interface AppleShortcutsSettingsPageProps {
  platform: string;
  enabled: boolean;
  available: boolean;
  selectedId: string | null;
  aliasMap: Map<string, string>;
  hotkeyMap: Map<string, string>;
  conflictMap: Map<string, string>;
  onEnabledChange: (enabled: boolean) => void;
  onSelect: (id: string) => void;
  onSaveAlias: (commandId: string, alias: string) => void;
  onClearAlias: (commandId: string) => void;
  onSaveHotkey: (commandId: string, shortcut: string) => void;
  onClearHotkey: (commandId: string) => void;
}

export function AppleShortcutsSettingsPage({
  platform,
  enabled,
  available,
  selectedId,
  aliasMap,
  hotkeyMap,
  conflictMap,
  onEnabledChange,
  onSelect,
  onSaveAlias,
  onClearAlias,
  onSaveHotkey,
  onClearHotkey,
}: AppleShortcutsSettingsPageProps) {
  const { t } = useI18n();
  const mod = platformModifier(platform);
  const filterShortcut = platform === "windows" ? `${mod}+P` : `${mod}P`;
  const actionShortcut = platform === "windows" ? `${mod}+K` : `${mod}K`;

  const rows: CommandRowData[] = [
    {
      id: "builtin:apple-shortcuts",
      title: t("builtin.apple-shortcuts.title"),
      icon: <SettingsArtTile name="apple-shortcuts" size={24} />,
      alias: aliasMap.get("builtin:apple-shortcuts") ?? null,
      shortcut: hotkeyMap.get("builtin:apple-shortcuts") ?? null,
      conflict: conflictMap.get("builtin:apple-shortcuts") ?? null,
    },
  ];

  return (
    <>
      <SettingsHeroCard
        icon={<SettingsArtTile name="apple-shortcuts" size={34} />}
        title={t("settings.nav.appleShortcuts")}
        description={t("settings.page.appleShortcuts.subtitle")}
      />

      <SettingsGroupTitle>{t("settings.page.appleShortcuts.integrationGroup")}</SettingsGroupTitle>
      <SettingsCard>
        <SettingsRowC
          label={t("settings.page.appleShortcuts.enableLabel")}
          sub={
            available
              ? t("settings.page.appleShortcuts.enableDesc")
              : t("settings.page.appleShortcuts.unavailableDesc")
          }
        >
          <SettingsSwitch
            checked={enabled}
            disabled={!available}
            ariaLabel={t("settings.page.appleShortcuts.enableLabel")}
            onCheckedChange={onEnabledChange}
          />
        </SettingsRowC>
      </SettingsCard>

      {platform === "macos" ? (
        <>
          <SettingsGroupTitle>{t("settings.commandsHeading")}</SettingsGroupTitle>
          <SettingsCard>
            <CommandListCard
              items={rows}
              platform={platform}
              selectedId={selectedId}
              emptyText={t("settings.page.appleShortcuts.empty")}
              onSelect={onSelect}
              onSaveAlias={onSaveAlias}
              onClearAlias={onClearAlias}
              onSaveHotkey={onSaveHotkey}
              onClearHotkey={onClearHotkey}
            />
          </SettingsCard>
        </>
      ) : null}

      <SettingsFootnote>
        {t("settings.page.appleShortcuts.footnote", { filterShortcut, actionShortcut })}
      </SettingsFootnote>
    </>
  );
}
