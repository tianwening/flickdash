import { useState } from "react";
import { ClipboardList } from "lucide-react";
import { useI18n } from "../../i18n/i18n";
import { addExcludedApp, clampRetention, type PrivacyPolicyConfig } from "../../settings/privacyPolicy";
import { Button } from "../ui/button";
import { Input } from "../ui/input";
import { CommandListCard, type CommandRowData } from "./CommandListCard";
import { HistorySwitch } from "./Controls";
import { SettingsGroup, SettingsRow } from "./SettingsGroup";

interface ClipboardSettingsPageProps {
  value: PrivacyPolicyConfig;
  onUpdate: (next: PrivacyPolicyConfig) => void;
  error?: string;
  platform?: string;
  selectedId?: string | null;
  aliasMap?: Map<string, string>;
  hotkeyMap?: Map<string, string>;
  conflictMap?: Map<string, string>;
  onSelect?: (id: string) => void;
  onSaveAlias?: (commandId: string, alias: string) => void;
  onClearAlias?: (commandId: string) => void;
  onSaveHotkey?: (commandId: string, shortcut: string) => void;
  onClearHotkey?: (commandId: string) => void;
}

const RETENTION_PRESETS = [
  { seconds: 86400, labelKey: "settings.clipboard.retentionPreset.day" as const },
  { seconds: 604800, labelKey: "settings.clipboard.retentionPreset.week" as const },
  { seconds: 2592000, labelKey: "settings.clipboard.retentionPreset.month" as const },
  { seconds: 0, labelKey: "settings.clipboard.retentionPreset.unlimited" as const },
];

const MAX_ITEMS_PRESETS = [100, 200, 500, 1000];

function nearestRetentionPreset(seconds: number): number {
  if (seconds <= 0) return 0;
  if (seconds <= 86400) return 86400;
  if (seconds <= 604800) return 604800;
  return 2592000;
}

export function ClipboardSettingsPage({
  value,
  onUpdate,
  error = "",
  platform = "macos",
  selectedId = null,
  aliasMap,
  hotkeyMap,
  conflictMap,
  onSelect,
  onSaveAlias,
  onClearAlias,
  onSaveHotkey,
  onClearHotkey,
}: ClipboardSettingsPageProps) {
  const { t } = useI18n();
  const [appInput, setAppInput] = useState("");

  const patch = (partial: Partial<PrivacyPolicyConfig>) => {
    onUpdate({ ...value, ...partial });
  };

  const handleAddApp = () => {
    const next = addExcludedApp(value.excludedApps, appInput);
    if (next !== value.excludedApps) {
      patch({ excludedApps: next });
    }
    setAppInput("");
  };

  const handleRemoveApp = (app: string) => {
    patch({ excludedApps: value.excludedApps.filter((item) => item !== app) });
  };

  const retentionValue = nearestRetentionPreset(value.maxAgeSeconds);
  const maxItemsOptions = MAX_ITEMS_PRESETS.includes(value.maxItems)
    ? MAX_ITEMS_PRESETS
    : [...MAX_ITEMS_PRESETS, value.maxItems].sort((a, b) => a - b);

  const commandRows: CommandRowData[] = [
    {
      id: "builtin:clipboard-history",
      title: t("builtin.clipboard-history.title"),
      subtitle: t("builtin.clipboard-history.description"),
      icon: (
        <span className="inline-flex h-[30px] w-[30px] items-center justify-center rounded-[8px] bg-gradient-to-br from-amber-500 to-orange-600 text-white">
          <ClipboardList size={15} aria-hidden="true" />
        </span>
      ),
      alias: aliasMap?.get("builtin:clipboard-history") ?? null,
      shortcut: hotkeyMap?.get("builtin:clipboard-history") ?? null,
      conflict: conflictMap?.get("builtin:clipboard-history") ?? null,
    },
  ];

  return (
    <div className="space-y-5">
      {error ? (
        <div className="rounded-control border border-destructive/30 bg-destructive/10 px-3 py-2 text-[12px] text-destructive" role="alert">
          {error}
        </div>
      ) : null}

      <SettingsGroup title={t("settings.clipboard.captureGroup")}>
        <SettingsRow
          title={t("settings.privacy.enableTitle")}
          description={t("settings.privacy.enableDesc")}
        >
          <HistorySwitch enabled={value.enabled} onChange={(enabled) => patch({ enabled })} />
        </SettingsRow>

        <SettingsRow
          title={t("settings.privacy.pauseTitle")}
          description={t("settings.privacy.pauseDesc")}
        >
          <HistorySwitch enabled={value.paused} onChange={(paused) => patch({ paused })} />
        </SettingsRow>

        <SettingsRow title={t("settings.clipboard.retentionLabel")}>
          <select
            aria-label={t("settings.clipboard.retentionLabel")}
            className="h-8 rounded-control border border-border bg-sunken px-2.5 text-[12.5px] text-foreground focus-visible:border-primary/60 focus-visible:outline-none"
            value={retentionValue}
            onChange={(event) => {
              const next = clampRetention(Number(event.target.value), value.maxItems);
              patch(next);
            }}
          >
            {RETENTION_PRESETS.map((preset) => (
              <option key={preset.seconds} value={preset.seconds}>
                {t(preset.labelKey)}
              </option>
            ))}
          </select>
        </SettingsRow>

        <SettingsRow title={t("settings.privacy.maxItemsLabel")}>
          <select
            aria-label={t("settings.privacy.maxItemsLabel")}
            className="h-8 rounded-control border border-border bg-sunken px-2.5 text-[12.5px] text-foreground focus-visible:border-primary/60 focus-visible:outline-none"
            value={value.maxItems}
            onChange={(event) => {
              const next = clampRetention(value.maxAgeSeconds, Number(event.target.value));
              patch(next);
            }}
          >
            {maxItemsOptions.map((count) => (
              <option key={count} value={count}>
                {t("settings.clipboard.maxItemsPreset", { count })}
              </option>
            ))}
          </select>
        </SettingsRow>
      </SettingsGroup>

      {onSaveAlias && onSaveHotkey ? (
        <SettingsGroup title={t("settings.commandsHeading")}>
          <CommandListCard
            items={commandRows}
            platform={platform}
            selectedId={selectedId}
            emptyText={t("settings.page.shortcuts.empty")}
            onSelect={onSelect}
            onSaveAlias={onSaveAlias}
            onClearAlias={onClearAlias}
            onSaveHotkey={onSaveHotkey}
            onClearHotkey={onClearHotkey}
          />
        </SettingsGroup>
      ) : null}

      <SettingsGroup title={t("settings.privacy.excludedHeading")}>
        <div className="flex items-center gap-2 px-3.5 py-3">
          <Input
            type="text"
            placeholder={t("settings.privacy.excludedPlaceholder")}
            value={appInput}
            onChange={(event) => setAppInput(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === "Enter" && !event.nativeEvent.isComposing) {
                event.preventDefault();
                handleAddApp();
              }
            }}
          />
          <Button type="button" variant="default" size="sm" onClick={handleAddApp}>
            {t("common.add")}
          </Button>
        </div>
        {value.excludedApps.map((app) => (
          <div key={app} className="flex items-center justify-between gap-2 px-3.5 py-2 text-[13px]">
            <span className="truncate text-foreground">{app}</span>
            <Button type="button" variant="ghost" size="xs" onClick={() => handleRemoveApp(app)}>
              {t("common.remove")}
            </Button>
          </div>
        ))}
      </SettingsGroup>
    </div>
  );
}
