import { useI18n } from "../../i18n/i18n";
import { windowOpenAccessibilitySettings } from "../../ipc";
import { WINDOW_GAP_OPTIONS, type WindowGap } from "../../settings/settings";
import { WindowLayoutGlyph } from "../icons/WindowLayoutGlyph";
import { CommandListCard, type CommandRowData } from "./CommandListCard";
import {
  SegmentedControl,
  SettingsButton,
  SettingsCard,
  SettingsFootnote,
  SettingsGroupTitle,
  SettingsHeroCard,
  SettingsArtTile,
  SettingsRowC,
} from "./Controls";

export interface LayoutCommandSummary {
  id: string;
  title: string;
  subtitle: string | null;
}

interface WindowLayoutSettingsPageProps {
  commands: LayoutCommandSummary[];
  platform: string;
  windowGap: WindowGap;
  onWindowGapChange: (value: WindowGap) => void;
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
  windowGap,
  onWindowGapChange,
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
        <SettingsArtTile name="layout" size={24} />
      ),
      alias: aliasMap.get("builtin:window-layout") ?? null,
      shortcut: hotkeyMap.get("builtin:window-layout") ?? null,
      conflict: conflictMap.get("builtin:window-layout") ?? null,
    },
    ...commands.map((cmd) => ({
      id: cmd.id,
      title: cmd.title,
      icon: <WindowLayoutGlyph commandId={cmd.id} />,
      alias: aliasMap.get(cmd.id) ?? null,
      shortcut: hotkeyMap.get(cmd.id) ?? null,
      conflict: conflictMap.get(cmd.id) ?? null,
    })),
  ];

  return (
    <>
      <SettingsHeroCard
        icon={
          <SettingsArtTile name="layout" size={34} />
        }
        title={t("settings.nav.window")}
        description={t("settings.page.window.subtitle")}
      />

      <SettingsGroupTitle>{t("settings.window.gap.heading")}</SettingsGroupTitle>
      <SettingsCard>
        <SettingsRowC
          label={t("settings.window.gap.label")}
          sub={t("settings.window.gap.desc")}
        >
          <SegmentedControl
            value={windowGap}
            ariaLabel={t("settings.window.gap.label")}
            options={WINDOW_GAP_OPTIONS.map((value) => ({
              value,
              label: t("settings.window.gap.px", { value }),
            }))}
            onChange={onWindowGapChange}
          />
        </SettingsRowC>
        {platform === "macos" ? (
          <SettingsRowC
            label={t("settings.window.permission.label")}
            sub={t("settings.window.permission.desc")}
          >
            <SettingsButton
              onClick={() => {
                void windowOpenAccessibilitySettings();
              }}
            >
              {t("settings.window.permission.open")}
            </SettingsButton>
          </SettingsRowC>
        ) : null}
      </SettingsCard>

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
