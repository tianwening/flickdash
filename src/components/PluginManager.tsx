import { useEffect, useState } from "react";
import { useI18n } from "../i18n";
import * as ipc from "../ipc";
import {
  onPluginPreferencesRequest,
  pluginPreferencesTarget,
} from "../pluginPreferencesTarget";
import type { LocalPlugin } from "../types";
import { PluginPreferences } from "./PluginPreferences";

import { errorMessage } from "../i18n";
import { Button } from "./ui/button";
import { Card } from "./ui/card";
import { Input } from "./ui/input";
import { SettingsPageHeader } from "./settings/SettingsPageHeader";
export function PluginManager() {
  const { t } = useI18n();
  const [plugins, setPlugins] = useState<LocalPlugin[]>([]);
  const [source, setSource] = useState("");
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

  return <Card className="p-3.5"><fieldset className="space-y-3" disabled={busy}>
    <SettingsPageHeader title={t("plugins.heading")} description={t("plugins.hint")} />
    <div className="flex items-center gap-2">
      <Input placeholder={t("plugins.sourcePlaceholder")} aria-label={t("plugins.sourceAria")} value={source}
        onChange={event => setSource(event.target.value)}/>
      <Button variant="secondary" size="sm" disabled={!source.trim()} onClick={() => void run(async () => {
        await ipc.installPlugin(source.trim());
        setSource("");
      })}>{t("plugins.installDisabled")}</Button>
    </div>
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
          manifest={{ name: id, preferences: [] }}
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
