import { useEffect, useState } from "react";
import { useI18n } from "../i18n/i18n";
import * as ipc from "../ipc";
import type { PluginInspection } from "../ipc";
import {
  onPluginPreferencesRequest,
  pluginPreferencesTarget,
} from "../plugin/pluginPreferencesTarget";
import type { LocalPlugin } from "../types";
import { PluginPreferences } from "./PluginPreferences";

import { errorMessage } from "../i18n/i18n";
import { Button } from "./ui/button";
import { Card } from "./ui/card";
import { Input } from "./ui/input";
import { SettingsPageHeader } from "./settings/SettingsPageHeader";

const { pickPluginSource, inspectLocalPlugin, installPluginAndEnable } = ipc;

export function PluginManager() {
  const { t } = useI18n();
  const [plugins, setPlugins] = useState<LocalPlugin[]>([]);
  const [source, setSource] = useState("");
  const [inspection, setInspection] = useState<PluginInspection | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [editing, setEditing] = useState("");
  const [json, setJson] = useState("{}");
  const [savedValues, setSavedValues] = useState<Record<string, unknown>>({});

  useEffect(() => {
    let active = true;
    ipc.listPlugins().then(rows => { if (active) setPlugins(rows); })
      .catch(() => { if (active) setError(t("plugins.error.listFailed")); });
    return () => { active = false; };
  }, [t]);

  // A plugin may ask the host to open its preferences. The request can
  // arrive before this view exists, so the pending one is read on mount.
  useEffect(() => {
    const open = (extensionId: string) => {
      setEditing(extensionId);
      setJson("{}");
      ipc.pluginPreferences(extensionId)
        .then(loaded => {
          setSavedValues(loaded);
          setJson(JSON.stringify(loaded, null, 2));
        })
        .catch(() => setError(t("plugins.error.prefsFailed")));
    };
    const stop = onPluginPreferencesRequest(open);
    const pending = pluginPreferencesTarget();
    if (pending) open(pending);
    return stop;
  }, [t]);

  async function run(action: () => Promise<void>) {
    setError("");
    setBusy(true);
    try {
      await action();
      setPlugins(await ipc.listPlugins());
    } catch (reason) {
      setError(reason instanceof SyntaxError ? t("plugins.error.invalidJson") : errorMessage(reason));
    } finally {
      setBusy(false);
    }
  }

  async function inspectPath(target: string) {
    const trimmed = target.trim();
    if (!trimmed) return;
    setError("");
    setBusy(true);
    try {
      const result = await inspectLocalPlugin(trimmed);
      setInspection(result);
    } catch (reason) {
      setInspection(null);
      setError(errorMessage(reason));
    } finally {
      setBusy(false);
    }
  }

  async function handlePickFolder() {
    setError("");
    setBusy(true);
    try {
      const picked = await pickPluginSource();
      if (!picked) return;
      setSource(picked);
      const result = await inspectLocalPlugin(picked);
      setInspection(result);
    } catch (reason) {
      setInspection(null);
      setError(errorMessage(reason));
    } finally {
      setBusy(false);
    }
  }

  return <Card className="p-3.5"><fieldset className="space-y-3" disabled={busy}>
    <SettingsPageHeader title={t("plugins.heading")} description={t("plugins.hint")} />
    <div className="flex items-center gap-2">
      <Input placeholder={t("plugins.sourcePlaceholder")} aria-label={t("plugins.sourceAria")} value={source}
        onChange={event => {
          setSource(event.target.value);
          setInspection(null);
        }}/>
      <Button variant="secondary" size="sm" onClick={() => void handlePickFolder()}>
        {t("plugins.pickFolder")}
      </Button>
      <Button variant="secondary" size="sm" disabled={!source.trim()} onClick={() => void inspectPath(source)}>
        {t("plugins.inspect")}
      </Button>
    </div>
    {inspection && (
      <div className="space-y-2 rounded-control border border-border bg-sunken/70 p-3">
        <div className="flex items-center justify-between gap-2">
          <span className="min-w-0 truncate text-[13px] font-medium text-foreground">
            {inspection.title} ({inspection.id} {inspection.version})
          </span>
          <span
            className={
              inspection.built
                ? "shrink-0 rounded-control border border-primary/40 bg-primary/10 px-2 py-0.5 text-[11px] text-primary"
                : "shrink-0 rounded-control border border-destructive/40 bg-destructive/10 px-2 py-0.5 text-[11px] text-destructive"
            }
          >
            {inspection.built ? t("plugins.inspect.built") : t("plugins.inspect.notBuilt")}
          </span>
        </div>
        <div className="flex flex-wrap items-center gap-x-3 gap-y-1 text-[11px] text-muted-foreground">
          <span>{t("plugins.inspect.commandsCount", { count: inspection.commandCount })}</span>
          <span>{t("plugins.inspect.prefsCount", { count: inspection.preferenceCount })}</span>
          {inspection.hasRequiredPreference && (
            <span>{t("plugins.inspect.hasRequiredPrefs")}</span>
          )}
          {inspection.alreadyInstalled && inspection.installedVersion && (
            <span>{t("plugins.inspect.alreadyInstalled", { version: inspection.installedVersion })}</span>
          )}
        </div>
        {!inspection.built && inspection.missingEntries.length > 0 && (
          <p className="text-[11px] text-destructive">
            {t("plugins.inspect.missingEntries", { entries: inspection.missingEntries.join(", ") })}
          </p>
        )}
        <div className="flex items-center gap-2">
          <Button
            variant="default"
            size="sm"
            disabled={!inspection.built}
            onClick={() => void run(async () => {
              await installPluginAndEnable(inspection.rootPath, true);
              setSource("");
              setInspection(null);
            })}
          >
            {t("plugins.installAndEnable")}
          </Button>
          <Button
            variant="secondary"
            size="sm"
            onClick={() => void run(async () => {
              await installPluginAndEnable(inspection.rootPath, false);
              setSource("");
              setInspection(null);
            })}
          >
            {t("plugins.installDisabled")}
          </Button>
          <Button variant="ghost" size="sm" onClick={() => setInspection(null)}>
            {t("common.cancel")}
          </Button>
        </div>
      </div>
    )}
    {plugins.map(({id, version, enabled}) => <div key={id}>
      <div className="flex items-center gap-2">
        <span className="min-w-0 flex-1 truncate text-[13px] text-foreground">{id} {version}</span>
        <Button variant="secondary" size="sm" onClick={() => void run(() => ipc.setPluginEnabled(id, !enabled))}>
          {enabled ? t("plugins.disable") : t("plugins.enable")}
        </Button>
        <Button variant="secondary" size="sm" onClick={() => void run(async () => {
          setEditing(id);
          setJson("{}");
          const loaded = await ipc.pluginPreferences(id);
          setSavedValues(loaded);
          setJson(JSON.stringify(loaded, null, 2));
        })}>{t("plugins.preferences")}</Button>
        <Button variant="ghost" size="xs" onClick={() => void run(async () => {
          await ipc.uninstallPlugin(id);
          setEditing("");
        })}>{t("plugins.uninstall")}</Button>
      </div>
      {editing === id && <>
        <PluginPreferences
          extensionId={id}
          initialValues={savedValues}
          busy={busy}
          error={error}
          onSave={async (extensionId, values) => {
            await run(async () => {
              await ipc.pluginPreferences(extensionId, values);
              setEditing("");
            });
          }}
          onClose={() => setEditing("")}
        />
        <p className="text-[12px] text-muted-foreground">{t("plugins.prefsHint")}</p>
        <textarea className="w-full rounded-control border border-border bg-sunken px-2.5 py-1.5 font-mono text-[12px] text-foreground focus-visible:border-primary/60 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-primary/25" aria-label={t("plugins.prefsAria", { id })} value={json} onChange={event => setJson(event.target.value)}/>
        <div className="flex items-center gap-2">
          <Button variant="default" size="sm" onClick={() => void run(async () => {
          const values = JSON.parse(json);
          if (!values || typeof values !== "object" || Array.isArray(values)) throw new SyntaxError();
          await ipc.pluginPreferences(id, values);
          setEditing("");
        })}>{t("plugins.savePrefs")}</Button>
          <Button variant="secondary" size="sm" onClick={() => setEditing("")}>{t("plugins.close")}</Button>
        </div>
      </>}
    </div>)}
    {error && <p className="rounded-control border border-destructive/30 bg-destructive/10 px-3 py-2 text-[12px] text-destructive" role="alert">{error}</p>}
  </fieldset></Card>;
}
