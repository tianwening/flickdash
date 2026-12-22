import { useEffect, useState } from "react";
import * as ipc from "../ipc";
import {
  onPluginPreferencesRequest,
  pluginPreferencesTarget,
} from "../pluginPreferencesTarget";
import type { LocalPlugin } from "../types";
import { PluginPreferences } from "./PluginPreferences";

export function PluginManager() {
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
      .catch(() => { if (active) setError("读取插件列表失败"); });
    return () => { active = false; };
  }, []);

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
        .catch(() => setError("读取插件偏好失败"));
    };
    const stop = onPluginPreferencesRequest(open);
    const pending = pluginPreferencesTarget();
    if (pending) open(pending);
    return stop;
  }, []);

  async function run(action: () => Promise<void>) {
    setError("");
    setBusy(true);
    try {
      await action();
      setPlugins(await ipc.listPlugins());
    } catch (reason) {
      setError(reason instanceof SyntaxError ? "请输入有效 JSON 对象" : String(reason));
    } finally {
      setBusy(false);
    }
  }

  return <fieldset disabled={busy}>
    <h2>本地插件</h2>
    <p className="settings-hint">仅安装已审查的插件。启用后命令可通过 Node 访问本机文件和网络。卸载会归档插件和存储，清除偏好。</p>
    <div className="settings-row">
      <input placeholder="本地目录或压缩包的绝对路径" aria-label="插件来源" value={source}
        onChange={event => setSource(event.target.value)}/>
      <button className="button" disabled={!source.trim()} onClick={() => void run(async () => {
        await ipc.installPlugin(source.trim());
        setSource("");
      })}>安装并保持禁用</button>
    </div>
    {plugins.map(({id, version, enabled}) => <div key={id}>
      <div className="settings-row">
        <span>{id} {version}</span>
        <button className="button" onClick={() => void run(() => ipc.setPluginEnabled(id, !enabled))}>
          {enabled ? "禁用" : "启用"}
        </button>
        <button className="button" onClick={() => void run(async () => {
          setEditing(id);
          setJson("{}");
          const loaded = await ipc.pluginPreferences(id);
          setSavedValues(loaded);
          setJson(JSON.stringify(loaded, null, 2));
        })}>偏好</button>
        <button className="button" onClick={() => void run(async () => {
          await ipc.uninstallPlugin(id);
          setEditing("");
        })}>卸载</button>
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
        <p className="settings-hint">仅填写清单声明的非敏感 JSON 偏好，切勿输入凭证。保存后下次启动命令生效。</p>
        <textarea aria-label={`${id} 偏好`} value={json} onChange={event => setJson(event.target.value)}/>
        <button className="button" onClick={() => void run(async () => {
          const values = JSON.parse(json);
          if (!values || typeof values !== "object" || Array.isArray(values)) throw new SyntaxError();
          await ipc.pluginPreferences(id, values);
          setEditing("");
        })}>保存偏好</button>
        <button className="button" onClick={() => setEditing("")}>关闭</button>
      </>}
    </div>)}
    {error && <p className="settings-error" role="alert">{error}</p>}
  </fieldset>;
}
