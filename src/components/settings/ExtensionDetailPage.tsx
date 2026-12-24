import { useEffect, useState } from "react";
import { Blocks } from "lucide-react";
import { errorMessage, useI18n } from "../../i18n/i18n";
import * as ipc from "../../ipc";
import type { LocalPlugin } from "../../types";
import type { PluginPreferencesManifest } from "../../types";
import { PluginPreferences } from "../PluginPreferences";
import { Badge } from "../ui/badge";
import { Button } from "../ui/button";
import { Switch } from "../ui/switch";
import { CommandListCard, type CommandRowData } from "./CommandListCard";
import { SettingsGroup, SettingsRow } from "./SettingsGroup";

interface ExtensionDetailPageProps {
  plugin: LocalPlugin;
  platform: string;
  selectedId: string | null;
  aliasMap: Map<string, string>;
  hotkeyMap: Map<string, string>;
  conflictMap: Map<string, string>;
  onSelect: (id: string) => void;
  onToggleEnabled: (id: string, enabled: boolean) => void | Promise<void>;
  onUninstall: (id: string) => void | Promise<void>;
  onSaveAlias: (commandId: string, alias: string) => void;
  onClearAlias: (commandId: string) => void;
  onSaveHotkey: (commandId: string, shortcut: string) => void;
  onClearHotkey: (commandId: string) => void;
  notify: (message: string, style?: "info" | "error" | "warning") => void;
}

export function ExtensionDetailPage({
  plugin,
  platform,
  selectedId,
  aliasMap,
  hotkeyMap,
  conflictMap,
  onSelect,
  onToggleEnabled,
  onUninstall,
  onSaveAlias,
  onClearAlias,
  onSaveHotkey,
  onClearHotkey,
  notify,
}: ExtensionDetailPageProps) {
  const { t } = useI18n();
  const [savedValues, setSavedValues] = useState<Record<string, unknown>>({});
  const [manifest, setManifest] = useState<PluginPreferencesManifest | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");

  useEffect(() => {
    let active = true;
    setError("");
    Promise.all([
      ipc.pluginPreferences(plugin.id).catch(() => ({})),
      ipc.pluginPreferencesManifest(plugin.id).catch(() => null),
    ])
      .then(([values, loadedManifest]) => {
        if (active) {
          setSavedValues(values);
          setManifest(loadedManifest);
        }
      })
      .catch((failure) => {
        if (active) setError(errorMessage(failure));
      });
    return () => {
      active = false;
    };
  }, [plugin.id]);

  const commandRows: CommandRowData[] = (manifest?.commands ?? []).map((command) => {
    const commandId = `plugin:${plugin.id}:${command.name}`;
    return {
      id: commandId,
      title: command.title || command.name,
      subtitle: command.name,
      icon: (
        <span className="inline-flex h-[30px] w-[30px] items-center justify-center rounded-[8px] bg-gradient-to-br from-purple-500 to-violet-700 text-white">
          <Blocks size={15} aria-hidden="true" />
        </span>
      ),
      alias: aliasMap.get(commandId) ?? null,
      shortcut: hotkeyMap.get(commandId) ?? null,
      conflict: conflictMap.get(commandId) ?? null,
    };
  });

  return (
    <div className="space-y-5">
      {error ? (
        <div className="rounded-control border border-destructive/30 bg-destructive/10 px-3 py-2 text-[12px] text-destructive" role="alert">
          {error}
        </div>
      ) : null}

      <SettingsGroup title={t("settings.nav.extensionsHeading")}>
        <SettingsRow
          title={manifest?.title || plugin.id}
          description={plugin.version ? `v${plugin.version}` : plugin.id}
        >
          <Button
            type="button"
            variant="ghost"
            size="xs"
            disabled={busy}
            className="text-destructive hover:text-destructive"
            onClick={() => {
              setBusy(true);
              Promise.resolve(onUninstall(plugin.id)).finally(() => setBusy(false));
            }}
          >
            {t("plugins.uninstall")}
          </Button>
          <Switch
            checked={plugin.enabled}
            disabled={busy}
            onCheckedChange={(checked) => {
              setBusy(true);
              Promise.resolve(onToggleEnabled(plugin.id, checked)).finally(() => setBusy(false));
            }}
          />
        </SettingsRow>
      </SettingsGroup>

      <SettingsGroup title={t("settings.commandsHeading")}>
        <CommandListCard
          items={commandRows}
          platform={platform}
          selectedId={selectedId}
          emptyText={t("settings.page.extension.noCommands")}
          onSelect={onSelect}
          onSaveAlias={onSaveAlias}
          onClearAlias={onClearAlias}
          onSaveHotkey={onSaveHotkey}
          onClearHotkey={onClearHotkey}
        />
      </SettingsGroup>

      <SettingsGroup title={t("settings.page.extension.preferencesGroup")}>
        <div className="p-3.5">
          <PluginPreferences
            extensionId={plugin.id}
            initialValues={savedValues}
            busy={busy}
            onSave={async (_id, values) => {
              setBusy(true);
              setError("");
              try {
                await ipc.pluginPreferences(plugin.id, values);
                setSavedValues(values);
                notify(t("settings.autoSaved"));
              } catch (failure) {
                setError(errorMessage(failure));
              } finally {
                setBusy(false);
              }
            }}
          />
        </div>
      </SettingsGroup>

      <SettingsGroup title={t("settings.page.extension.permissionsGroup")}>
        <SettingsRow
          title={t("settings.page.extension.isolationTitle")}
          description={plugin.id}
        >
          <Badge variant="success">{t("settings.page.extension.localBadge")}</Badge>
        </SettingsRow>
      </SettingsGroup>
    </div>
  );
}
