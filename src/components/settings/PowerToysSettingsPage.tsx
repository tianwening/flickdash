import { useState } from "react";
import { ExternalLink, RefreshCw } from "lucide-react";
import { useI18n } from "../../i18n/i18n";
import type { PowerToysStatus } from "../../ipc";
import { CommandListCard, type CommandRowData } from "./CommandListCard";
import {
  SettingsArtTile,
  SettingsButton,
  SettingsCard,
  SettingsFootnote,
  SettingsGroupTitle,
  SettingsHeroCard,
  SettingsRowC,
  SettingsSwitch,
} from "./Controls";

interface PowerToysSettingsPageProps {
  platform: string;
  enabled: boolean;
  status: PowerToysStatus | null;
  selectedId: string | null;
  aliasMap: Map<string, string>;
  hotkeyMap: Map<string, string>;
  conflictMap: Map<string, string>;
  onEnabledChange: (enabled: boolean) => void;
  onRedetect: () => void;
  onOpenDownload: (url: string) => void;
  onSelect: (id: string) => void;
  onSaveAlias: (commandId: string, alias: string) => void;
  onClearAlias: (commandId: string) => void;
  onSaveHotkey: (commandId: string, shortcut: string) => void;
  onClearHotkey: (commandId: string) => void;
}

export function PowerToysSettingsPage({
  platform,
  enabled,
  status,
  selectedId,
  aliasMap,
  hotkeyMap,
  conflictMap,
  onEnabledChange,
  onRedetect,
  onOpenDownload,
  onSelect,
  onSaveAlias,
  onClearAlias,
  onSaveHotkey,
  onClearHotkey,
}: PowerToysSettingsPageProps) {
  const { t } = useI18n();
  const [needsInstallHint, setNeedsInstallHint] = useState(false);
  const installed = Boolean(status?.installed);
  const supported = Boolean(status?.supported);
  const downloadUrl =
    status?.downloadUrl ?? "https://learn.microsoft.com/windows/powertoys/install";

  const rows: CommandRowData[] = [
    {
      id: "builtin:powertoys",
      title: t("builtin.powertoys.title"),
      icon: <SettingsArtTile name="powertoys" size={24} />,
      alias: aliasMap.get("builtin:powertoys") ?? null,
      shortcut: hotkeyMap.get("builtin:powertoys") ?? null,
      conflict: conflictMap.get("builtin:powertoys") ?? null,
    },
  ];

  return (
    <>
      <SettingsHeroCard
        icon={<SettingsArtTile name="powertoys" size={34} />}
        title={t("settings.nav.powertoys")}
        description={t("settings.page.powertoys.subtitle")}
      />

      <SettingsGroupTitle>{t("settings.page.powertoys.integrationGroup")}</SettingsGroupTitle>
      <SettingsCard>
        <SettingsRowC
          label={t("settings.page.powertoys.enableLabel")}
          sub={
            !supported
              ? t("settings.page.powertoys.windowsOnlyDesc")
              : installed
                ? t("settings.page.powertoys.enableDesc")
                : t("settings.page.powertoys.notInstalledDesc")
          }
        >
          <SettingsSwitch
            checked={installed && enabled}
            disabled={!supported}
            ariaLabel={t("settings.page.powertoys.enableLabel")}
            onCheckedChange={(next) => {
              if (next && !installed) {
                setNeedsInstallHint(true);
                onEnabledChange(true);
                return;
              }
              setNeedsInstallHint(false);
              onEnabledChange(next);
            }}
          />
        </SettingsRowC>

        {supported && !installed && needsInstallHint ? (
          <div className="mx-4 mb-2 rounded-[8px] bg-foreground/[0.05] px-3 py-2 text-[12px] text-muted-foreground dark:bg-white/[0.07]">
            {t("settings.page.powertoys.installFirstNotice")}
          </div>
        ) : null}

        {supported ? (
          <SettingsRowC
            label={
              installed
                ? t("settings.page.powertoys.statusInstalled")
                : t("settings.page.powertoys.statusMissing")
            }
            sub={
              installed && status?.installDir
                ? status.installDir
                : t("settings.page.powertoys.installHint")
            }
          >
            <div className="flex items-center gap-2">
              {!installed ? (
                <SettingsButton onClick={() => onOpenDownload(downloadUrl)}>
                  <span className="inline-flex items-center gap-1.5">
                    <ExternalLink size={12} />
                    {t("powertoys.installButton")}
                  </span>
                </SettingsButton>
              ) : null}
              <SettingsButton onClick={onRedetect}>
                <span className="inline-flex items-center gap-1.5">
                  <RefreshCw size={12} />
                  {t("powertoys.redetect")}
                </span>
              </SettingsButton>
            </div>
          </SettingsRowC>
        ) : null}
      </SettingsCard>

      {platform === "windows" ? (
        <>
          <SettingsGroupTitle>{t("settings.commandsHeading")}</SettingsGroupTitle>
          <SettingsCard>
            <CommandListCard
              items={rows}
              platform={platform}
              selectedId={selectedId}
              emptyText={t("settings.page.powertoys.empty")}
              onSelect={onSelect}
              onSaveAlias={onSaveAlias}
              onClearAlias={onClearAlias}
              onSaveHotkey={onSaveHotkey}
              onClearHotkey={onClearHotkey}
            />
          </SettingsCard>
        </>
      ) : null}

      <SettingsFootnote>{t("settings.page.powertoys.footnote")}</SettingsFootnote>
    </>
  );
}
