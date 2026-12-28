import { useEffect, useState } from "react";
import { Blocks, ChevronRight, ShieldCheck } from "lucide-react";
import { errorMessage, useI18n } from "../../i18n/i18n";
import type { ToastStyle } from "../../launcher/toasts";
import * as ipc from "../../ipc";
import type { PluginPermissionStatus, StoreExtensionView } from "../../ipc";
import type { LocalPlugin } from "../../types";
import type { PluginPreferencesManifest } from "../../types";
import {
  extensionUpdateConfirmation,
  permissionLabel,
} from "../../lib/pluginPermissions";
import { PluginPreferences } from "../PluginPreferences";
import { CommandIcon, pluginIconColor } from "./CommandIcon";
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
  SET_CONFLICT,
  SET_ICON_AFFORDANCE,
  SET_MUTED,
} from "./styles";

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
  onOpenStore?: () => void;
  availableUpdate?: StoreExtensionView | null;
  onUpdateExtension?: (entry: StoreExtensionView) => void | Promise<void>;
  onRequestConfirm?: (options: {
    title: string;
    message: string;
    primaryTitle?: string;
    destructive?: boolean;
    onConfirm: () => void;
  }) => void;
  onSaveAlias: (commandId: string, alias: string) => void;
  onClearAlias: (commandId: string) => void;
  onSaveHotkey: (commandId: string, shortcut: string) => void;
  onClearHotkey: (commandId: string) => void;
  notify: (message: string, style?: ToastStyle) => void;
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
  onOpenStore,
  availableUpdate = null,
  onUpdateExtension,
  onRequestConfirm,
  onSaveAlias,
  onClearAlias,
  onSaveHotkey,
  onClearHotkey,
  notify,
}: ExtensionDetailPageProps) {
  const { t } = useI18n();
  const [savedValues, setSavedValues] = useState<Record<string, unknown>>({});
  const [manifest, setManifest] = useState<PluginPreferencesManifest | null>(null);
  const [permissions, setPermissions] = useState<PluginPermissionStatus[]>([]);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");

  useEffect(() => {
    let active = true;
    setError("");
    Promise.all([
      ipc.pluginPreferences(plugin.id).catch(() => ({})),
      ipc.pluginPreferencesManifest(plugin.id).catch(() => null),
      ipc.pluginPermissions(plugin.id).catch(() => []),
    ])
      .then(([values, loadedManifest, loadedPermissions]) => {
        if (active) {
          setSavedValues(values);
          setManifest(loadedManifest);
          setPermissions(loadedPermissions);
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
      icon: (
        <CommandIcon
          id={commandId}
          size={24}
          fallback={
            <SettingsIconTile color={pluginIconColor(commandId)} size="md">
              <Blocks size={14} aria-hidden="true" />
            </SettingsIconTile>
          }
        />
      ),
      alias: aliasMap.get(commandId) ?? null,
      shortcut: hotkeyMap.get(commandId) ?? null,
      conflict: conflictMap.get(commandId) ?? null,
    };
  });

  const heroColor = pluginIconColor(plugin.id);
  const firstCommandId = manifest?.commands?.[0]
    ? `plugin:${plugin.id}:${manifest.commands[0].name}`
    : `plugin:${plugin.id}`;

  const metaParts = [
    plugin.version ? `v${plugin.version}` : null,
    availableUpdate?.extension.author ?? null,
    t("settings.page.extension.localBadge"),
  ]
    .filter(Boolean)
    .join(" · ");

  const networkHosts = manifest?.network ?? [];
  // The update row already carries the installed manifest metadata read by
  // the host. Prefer it so a click before the local manifest finishes loading
  // cannot mistake every new permission for an added one and re-grant it.
  const currentPermissions =
    availableUpdate?.installedPermissions !== undefined
      ? availableUpdate.installedPermissions
      : manifest?.permissions;
  const currentNetwork =
    availableUpdate?.installedNetwork !== undefined
      ? availableUpdate.installedNetwork
      : manifest?.network;
  const hasCurrentMetadata =
    availableUpdate?.installedPermissions !== undefined || manifest !== null;
  const updateConfirmation =
    availableUpdate && hasCurrentMetadata
    ? extensionUpdateConfirmation(
        t,
        availableUpdate.extension.name,
        {
          permissions: currentPermissions,
          network: currentNetwork,
        },
        availableUpdate.extension,
      )
    : null;
  const updateUpgrade = updateConfirmation?.upgrade ?? null;

  const runUpdate = (grantPermissions: string[] = []) => {
    if (!availableUpdate || !onUpdateExtension) return;
    setBusy(true);
    setError("");
    Promise.resolve(onUpdateExtension(availableUpdate))
      .then(async () => {
        for (const permission of grantPermissions) {
          await ipc.pluginSetPermission(plugin.id, permission, true);
        }
        if (grantPermissions.length > 0) {
          const refreshed = await ipc.pluginPermissions(plugin.id).catch(() => []);
          setPermissions(refreshed);
        }
      })
      .catch((failure) => setError(errorMessage(failure)))
      .finally(() => setBusy(false));
  };

  const requestUpdate = () => {
    if (!availableUpdate || !onUpdateExtension || !updateConfirmation) return;
    const options = {
      title: updateConfirmation.title,
      message: updateConfirmation.message,
      primaryTitle: updateConfirmation.primaryTitle,
      destructive: updateConfirmation.destructive,
      onConfirm: () => runUpdate(updateConfirmation.grantPermissions),
    };
    if (onRequestConfirm) {
      onRequestConfirm(options);
    } else {
      runUpdate(updateConfirmation.grantPermissions);
    }
  };

  return (
    <>
      <SettingsHeroCard
        icon={
          <CommandIcon
            id={firstCommandId}
            size={40}
            fallback={
              <SettingsIconTile color={heroColor} size="lg">
                <Blocks size={24} aria-hidden="true" />
              </SettingsIconTile>
            }
          />
        }
        title={manifest?.title || plugin.id}
        description={plugin.id}
        meta={<span>{metaParts}</span>}
        trailing={
          <SettingsSwitch
            checked={plugin.enabled}
            disabled={busy}
            ariaLabel={manifest?.title || plugin.id}
            onCheckedChange={(checked) => {
              setBusy(true);
              Promise.resolve(onToggleEnabled(plugin.id, checked)).finally(() => setBusy(false));
            }}
          />
        }
      />

      {availableUpdate && onUpdateExtension ? (
        <SettingsCard>
          <SettingsRowC
            label={t("settings.page.extension.updateTitle")}
            sub={t("settings.page.extension.updateDesc", {
              current: availableUpdate.installedVersion || plugin.version || "?",
              latest: availableUpdate.extension.version,
            })}
          >
            <SettingsButton
              disabled={busy || !updateConfirmation}
              onClick={requestUpdate}
            >
              {t("store.update")}
            </SettingsButton>
          </SettingsRowC>
          {updateUpgrade?.addedPermissions === null ? (
            <SettingsFootnote>{t("store.permissionUndeclared")}</SettingsFootnote>
          ) : updateUpgrade &&
            ((updateUpgrade.addedPermissions?.length ?? 0) > 0 ||
              updateUpgrade.addedHosts.length > 0) ? (
            <SettingsFootnote>
              {t("settings.page.extension.updatePermissionAdded", {
                permissions: [
                  ...(updateUpgrade.addedPermissions ?? []).map((name) => permissionLabel(t, name)),
                  ...updateUpgrade.addedHosts,
                ].join(", "),
              })}
            </SettingsFootnote>
          ) : updateUpgrade ? (
            <SettingsFootnote>{t("settings.page.extension.updateNoNewPermissions")}</SettingsFootnote>
          ) : null}
        </SettingsCard>
      ) : null}

      {error ? (
        <SettingsFootnote>
          <span className={SET_CONFLICT} role="alert">{error}</span>
        </SettingsFootnote>
      ) : null}

      <SettingsGroupTitle>{t("settings.commandsHeading")}</SettingsGroupTitle>
      <SettingsCard>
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
      </SettingsCard>

      <SettingsGroupTitle>{t("settings.page.extension.preferencesGroup")}</SettingsGroupTitle>
      <SettingsCard>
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
                notify(t("settings.autoSaved"), "success");
              } catch (failure) {
                setError(errorMessage(failure));
              } finally {
                setBusy(false);
              }
            }}
          />
        </div>
      </SettingsCard>

      <SettingsGroupTitle>{t("settings.page.extension.permissionsGroup")}</SettingsGroupTitle>
      <SettingsCard>
        {permissions.length === 0 ? (
          <SettingsRowC
            label={t("settings.page.extension.isolationTitle")}
            sub={t("settings.page.extension.permissionsEmpty")}
          >
            <span className={`${SET_MUTED} inline-flex items-center gap-1`}>
              <ShieldCheck size={14} aria-hidden="true" />
              {t("settings.page.extension.localBadge")}
            </span>
          </SettingsRowC>
        ) : (
          permissions.map((permission) => (
            <SettingsRowC
              key={permission.name}
              label={permissionLabel(t, permission.name)}
              sub={permission.name}
            >
              <SettingsSwitch
                checked={permission.granted}
                disabled={busy}
                ariaLabel={permissionLabel(t, permission.name)}
                onCheckedChange={(checked) => {
                  setBusy(true);
                  ipc
                    .pluginSetPermission(plugin.id, permission.name, checked)
                    .then((next) => {
                      setPermissions(next);
                      if (!checked) {
                        notify(t("settings.page.extension.permissionRevokedHint"), "info");
                      }
                    })
                    .catch((failure) => setError(errorMessage(failure)))
                    .finally(() => setBusy(false));
                }}
              />
            </SettingsRowC>
          ))
        )}
        {networkHosts.length > 0 ? (
          <SettingsFootnote>
            {t("settings.page.extension.networkHosts", { hosts: networkHosts.join(", ") })}
          </SettingsFootnote>
        ) : null}
      </SettingsCard>

      <SettingsGroupTitle />
      <SettingsCard>
        {onOpenStore ? (
          <SettingsRowC
            label={t("settings.extension.viewInStore")}
            clickable
            onClick={onOpenStore}
          >
            <span className={SET_ICON_AFFORDANCE}>
              <ChevronRight size={13} aria-hidden="true" />
            </span>
          </SettingsRowC>
        ) : null}
        <SettingsRowC label={t("plugins.uninstall")}>
          <SettingsButton
            variant="danger"
            disabled={busy}
            onClick={() => {
              setBusy(true);
              Promise.resolve(onUninstall(plugin.id)).finally(() => setBusy(false));
            }}
          >
            {t("plugins.uninstall")}
          </SettingsButton>
        </SettingsRowC>
      </SettingsCard>
    </>
  );
}
