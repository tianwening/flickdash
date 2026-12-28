import { useEffect, useState } from "react";
import { useI18n } from "../../i18n/i18n";
import { platformModifier } from "../../interaction/contract";
import { openEditor } from "../../settings/editorFocus";
import { addExcludedApp, clampRetention, type PrivacyPolicyConfig } from "../../settings/privacyPolicy";
import { CommandListCard, type CommandRowData } from "./CommandListCard";
import {
  SettingsAddRow,
  SettingsButton,
  SettingsCard,
  SettingsFootnote,
  SettingsGroupTitle,
  SettingsHeroCard,
  SettingsArtTile,
  SettingsRemovableRow,
  SettingsRowC,
  SettingsSelect,
  SettingsSwitch,
} from "./Controls";
import {
  SET_CONFLICT,
  SET_ICON,
  SET_ICON_GRADIENTS,
  SET_ICON_SIZES,
  SET_ROW,
  SET_SEARCH_FIELD,
  SET_SEARCH_INPUT,
} from "./styles";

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

const MAX_ITEMS_PRESETS = [25, 50, 100, 200];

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

  // The field owns the keyboard while it is open: Escape cancels it and the
  // arrow keys stay in the text.
  useEffect(() => {
    if (!addingApp) return;
    return openEditor();
  }, [addingApp]);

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
        <SettingsArtTile name="clipboard" size={24} />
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
        <SettingsArtTile name="clipboard" size={34} />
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
          <span className={SET_CONFLICT} role="alert">{error}</span>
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
        {value.excludedApps.map((app) => value.protectedApps?.includes(app) ? (
          <div key={app} className={SET_ROW}>
            <span className="flex-1">{app}</span>
            <span className="text-muted-foreground">{t("settings.privacy.protected")}</span>
          </div>
        ) : (
          <SettingsRemovableRow
            key={app}
            leading={
              <span
                className={`${SET_ICON} ${SET_ICON_SIZES.md} ${SET_ICON_GRADIENTS.gray}`}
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
          <div
            className={SET_ROW}
            onKeyDown={(event) => {
              if (event.nativeEvent.isComposing) return;
              if (event.key === "Escape") {
                event.preventDefault();
                event.stopPropagation();
                setAddingApp(false);
                setAppInput("");
                return;
              }
              if (event.key === "Enter") {
                event.preventDefault();
                handleAddApp();
              }
            }}
          >
            <label className={`${SET_SEARCH_FIELD} mb-0! min-w-[160px] flex-1`}>
              <input
                type="text"
                className={SET_SEARCH_INPUT}
                autoFocus
                placeholder={t("settings.privacy.excludedPlaceholder")}
                value={appInput}
                onChange={(event) => setAppInput(event.target.value)}
              />
            </label>
            <SettingsButton variant="primary" onClick={handleAddApp}>
              {t("common.add")}
              <kbd className="fd-kbd">{`${platformModifier(platform)}↵`}</kbd>
            </SettingsButton>
            <SettingsButton
              onClick={() => {
                setAddingApp(false);
                setAppInput("");
              }}
            >
              {t("common.cancel")}
              <kbd className="fd-kbd">Esc</kbd>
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
