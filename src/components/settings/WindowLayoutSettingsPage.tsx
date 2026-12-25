import {
  ArrowLeft,
  ArrowRight,
  Columns3,
  LayoutGrid,
  Maximize2,
  Minimize2,
  Move,
  PanelBottom,
  PanelLeft,
  PanelRight,
  PanelTop,
  Square,
} from "lucide-react";
import { useI18n } from "../../i18n/i18n";
import { CommandListCard, type CommandRowData } from "./CommandListCard";
import {
  SettingsCard,
  SettingsFootnote,
  SettingsGroupTitle,
  SettingsHeroCard,
  SettingsArtTile,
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

function layoutIconFor(id: string) {
  if (id.includes("left-half")) return <PanelLeft size={14} aria-hidden="true" />;
  if (id.includes("right-half")) return <PanelRight size={14} aria-hidden="true" />;
  if (id.includes("top-half")) return <PanelTop size={14} aria-hidden="true" />;
  if (id.includes("bottom-half")) return <PanelBottom size={14} aria-hidden="true" />;
  if (id.includes("maximize")) return <Maximize2 size={14} aria-hidden="true" />;
  if (id.includes("restore")) return <Minimize2 size={14} aria-hidden="true" />;
  if (id.includes("center-third") || id.includes("left-third") || id.includes("right-third") || id.includes("two-thirds")) {
    return <Columns3 size={14} aria-hidden="true" />;
  }
  if (id.includes("center")) return <Square size={13} aria-hidden="true" />;
  if (id.includes("next-screen")) return <ArrowRight size={14} aria-hidden="true" />;
  if (id.includes("previous-screen")) return <ArrowLeft size={14} aria-hidden="true" />;
  if (id.includes("quarter")) return <LayoutGrid size={14} aria-hidden="true" />;
  return <Move size={14} aria-hidden="true" />;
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
        <SettingsArtTile name="layout" size={24} />
      ),
      alias: aliasMap.get("builtin:window-layout") ?? null,
      shortcut: hotkeyMap.get("builtin:window-layout") ?? null,
      conflict: conflictMap.get("builtin:window-layout") ?? null,
    },
    ...commands.map((cmd) => ({
      id: cmd.id,
      title: cmd.title,
      icon: (
        <SettingsIconTile color="indigo" size="md">
          {layoutIconFor(cmd.id)}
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
          <SettingsArtTile name="layout" size={34} />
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
