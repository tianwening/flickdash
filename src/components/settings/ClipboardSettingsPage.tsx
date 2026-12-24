import { useState } from "react";
import { ClipboardList } from "lucide-react";
import { useI18n } from "../../i18n/i18n";
import { addExcludedApp, clampRetention, type PrivacyPolicyConfig } from "../../settings/privacyPolicy";
import { CommandListCard, type CommandRowData } from "./CommandListCard";
import {
  SettingsAddRow,
  SettingsButton,
  SettingsCard,
  SettingsFootnote,
  SettingsGroupTitle,
  SettingsHeroCard,
  SettingsIconTile,
  SettingsRemovableRow,
  SettingsRowC,
  SettingsSelect,
  SettingsSwitch,
} from "./Controls";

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
  const [addingApp, setAddingApp] = useState(false);

  const patch = (partial: Partial<PrivacyPolicyConfig>) => {
    onUpdate({ ...value, ...partial });
  };

  const handleAddApp = () => {
    const next = addExcludedApp(value.excludedApps, appInput);
    if (next !== value.excludedApps) {
      patch({ excludedApps: next });
    }
    setAppInput("");
    setAddingApp(false);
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
      icon: (
        <SettingsIconTile color="sc-c-orange" size="md">
          <ClipboardList size={14} aria-hidden="true" />
        </SettingsIconTile>
      ),
      alias: aliasMap?.get("builtin:clipboard-history") ?? null,
      shortcut: hotkeyMap?.get("builtin:clipboard-history") ?? null,
      conflict: conflictMap?.get("builtin:clipboard-history") ?? null,
    },
  ];

  return (
    <>
      <SettingsHeroCard
        icon={
          <SettingsIconTile color="sc-c-orange" size="lg">
            <ClipboardList size={24} aria-hidden="true" />
          </SettingsIconTile>
        }
        title={t("settings.nav.clipboard")}
        description={t("settings.page.clipboard.subtitle")}
        trailing={
          <SettingsSwitch
            checked={value.enabled}
            ariaLabel={t("settings.privacy.enableTitle")}
            onCheckedChange={(enabled) => patch({ enabled })}
          />
        }
      />

      {error ? (
        <SettingsFootnote>
          <span className="sc-conflict-text" role="alert">{error}</span>
        </SettingsFootnote>
      ) : null}

      {onSaveAlias && onSaveHotkey ? (
        <>
          <SettingsGroupTitle>{t("settings.commandsHeading")}</SettingsGroupTitle>
          <SettingsCard>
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
          </SettingsCard>
        </>
      ) : null}

      <SettingsGroupTitle>{t("settings.clipboard.captureGroup")}</SettingsGroupTitle>
      <SettingsCard>
        <SettingsRowC
          label={t("settings.privacy.pauseTitle")}
          sub={t("settings.privacy.pauseDesc")}
        >
          <SettingsSwitch
            checked={value.paused}
            ariaLabel={t("settings.privacy.pauseTitle")}
            onCheckedChange={(paused) => patch({ paused })}
          />
        </SettingsRowC>

        <SettingsRowC label={t("settings.clipboard.retentionLabel")}>
          <SettingsSelect
            value={retentionValue}
            ariaLabel={t("settings.clipboard.retentionLabel")}
            options={RETENTION_PRESETS.map((preset) => ({
              value: preset.seconds,
              label: t(preset.labelKey),
            }))}
            onChange={(raw) => {
              const next = clampRetention(Number(raw), value.maxItems);
              patch(next);
            }}
          />
        </SettingsRowC>

        <SettingsRowC label={t("settings.privacy.maxItemsLabel")}>
          <SettingsSelect
            value={value.maxItems}
            ariaLabel={t("settings.privacy.maxItemsLabel")}
            options={maxItemsOptions.map((count) => ({
              value: count,
              label: t("settings.clipboard.maxItemsPreset", { count }),
            }))}
            onChange={(raw) => {
              const next = clampRetention(value.maxAgeSeconds, Number(raw));
              patch(next);
            }}
          />
        </SettingsRowC>
      </SettingsCard>

      <SettingsGroupTitle>{t("settings.privacy.excludedHeading")}</SettingsGroupTitle>
      <SettingsCard>
        {value.excludedApps.map((app) => (
          <SettingsRemovableRow
            key={app}
            leading={
              <span
                className="sc-ico md sc-c-gray"
                style={{ fontSize: 11, fontWeight: 700 }}
              >
                {app.slice(0, 2).toUpperCase()}
              </span>
            }
            label={app}
            removeLabel={t("common.remove")}
            onRemove={() => handleRemoveApp(app)}
          />
        ))}
        {addingApp ? (
          <div className="sc-inline-form">
            <input
              type="text"
              autoFocus
              className="sc-inline-input"
              style={{ flex: 1, minWidth: 160 }}
              placeholder={t("settings.privacy.excludedPlaceholder")}
              value={appInput}
              onChange={(event) => setAppInput(event.target.value)}
              onKeyDown={(event) => {
                if (event.key === "Enter" && !event.nativeEvent.isComposing) {
                  event.preventDefault();
                  handleAddApp();
                } else if (event.key === "Escape") {
                  setAddingApp(false);
                  setAppInput("");
                }
              }}
            />
            <SettingsButton variant="primary" onClick={handleAddApp}>
              {t("common.add")}
            </SettingsButton>
            <SettingsButton
              onClick={() => {
                setAddingApp(false);
                setAppInput("");
              }}
            >
              {t("common.cancel")}
            </SettingsButton>
          </div>
        ) : (
          <SettingsAddRow
            label={t("settings.clipboard.addApp")}
            onClick={() => setAddingApp(true)}
          />
        )}
      </SettingsCard>

      <SettingsFootnote>{t("settings.clipboard.footnote")}</SettingsFootnote>
    </>
  );
}
