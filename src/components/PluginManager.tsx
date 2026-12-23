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

  return <fieldset disabled={busy}>
    <h2>{t("plugins.heading")}</h2>
    <p className="settings-hint">{t("plugins.hint")}</p>
    <div className="settings-row">
      <input placeholder={t("plugins.sourcePlaceholder")} aria-label={t("plugins.sourceAria")} value={source}
        onChange={event => setSource(event.target.value)}/>
      <button className="button" disabled={!source.trim()} onClick={() => void run(async () => {
        await ipc.installPlugin(source.trim());
        setSource("");
      })}>{t("plugins.installDisabled")}</button>
    </div>
    {plugins.map(({id, version, enabled}) => <div key={id}>
      <div className="settings-row">
        <span>{id} {version}</span>
        <button className="button" onClick={() => void run(() => ipc.setPluginEnabled(id, !enabled))}>
          {enabled ? t("plugins.disable") : t("plugins.enable")}
        </button>
        <button className="button" onClick={() => void run(async () => {
          setEditing(id);
          setJson("{}");
          const loaded = await ipc.pluginPreferences(id);
          setSavedValues(loaded);
          setJson(JSON.stringify(loaded, null, 2));
        })}>{t("plugins.preferences")}</button>
        <button className="button" onClick={() => void run(async () => {
          await ipc.uninstallPlugin(id);
          setEditing("");
        })}>{t("plugins.uninstall")}</button>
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
        <p className="settings-hint">{t("plugins.prefsHint")}</p>
        <textarea aria-label={t("plugins.prefsAria", { id })} value={json} onChange={event => setJson(event.target.value)}/>
        <button className="button" onClick={() => void run(async () => {
          const values = JSON.parse(json);
          if (!values || typeof values !== "object" || Array.isArray(values)) throw new SyntaxError();
          await ipc.pluginPreferences(id, values);
          setEditing("");
        })}>{t("plugins.savePrefs")}</button>
        <button className="button" onClick={() => setEditing("")}>{t("plugins.close")}</button>
      </>}
    </div>)}
    {error && <p className="settings-error" role="alert">{error}</p>}
  </fieldset>;
}
