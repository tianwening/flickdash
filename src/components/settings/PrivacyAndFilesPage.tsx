import { useState } from "react";
import { HistorySwitch } from "./Controls";
import {
  addAuthorizedRoot,
  addExcludedApp,
  clampRetention,
  type PrivacyPolicyConfig,
} from "../../privacyPolicy";

export interface PrivacyAndFilesPageProps {
  value: PrivacyPolicyConfig;
  onChange: (next: PrivacyPolicyConfig) => void;
  /** Writes the policy to the backend. */
  onSave?: () => void;
  /** Authorizes a directory. The backend canonicalizes the path. */
  onAuthorizeRoot?: (root: string) => void;
  /** Withdraws the authorization of a directory. */
  onRevokeRoot?: (root: string) => void;
  onApplyRetention?: () => void;
  /** Runs one capture through the policy without touching the clipboard. */
  onSimulateCapture?: (processName: string) => void;
  saving?: boolean;
  error?: string;
  /** The answer of the last simulation. */
  notice?: string;
}

export function PrivacyAndFilesPage({
  value,
  onChange,
  onSave,
  onAuthorizeRoot,
  onRevokeRoot,
  onApplyRetention,
  onSimulateCapture,
  saving = false,
  error = "",
  notice = "",
}: PrivacyAndFilesPageProps) {
  const [appInput, setAppInput] = useState("");
  const [rootInput, setRootInput] = useState("");
  const [simulatedApp, setSimulatedApp] = useState("");

  const update = (patch: Partial<PrivacyPolicyConfig>) => {
    onChange({ ...value, ...patch });
  };

  const handleAddApp = () => {
    const next = addExcludedApp(value.excludedApps, appInput);
    if (next !== value.excludedApps) {
      update({ excludedApps: next });
    }
    setAppInput("");
  };

  const handleRemoveApp = (app: string) => {
    update({ excludedApps: value.excludedApps.filter((item) => item !== app) });
  };

  const handleAddRoot = () => {
    const next = addAuthorizedRoot(value.authorizedRoots, rootInput);
    if (next === value.authorizedRoots) {
      setRootInput("");
      return;
    }
    // The backend canonicalizes the path, so the list it returns is the
    // one that is shown.
    if (onAuthorizeRoot) {
      onAuthorizeRoot(rootInput.trim());
    } else {
      update({ authorizedRoots: next });
    }
    setRootInput("");
  };

  const handleRemoveRoot = (root: string) => {
    if (onRevokeRoot) {
      onRevokeRoot(root);
      return;
    }
    update({ authorizedRoots: value.authorizedRoots.filter((item) => item !== root) });
  };

  const handleRetentionChange = (nextAge: number, nextItems: number) => {
    update(clampRetention(nextAge, nextItems));
  };

  return (
    <div className="settings-page">
      {error ? <div className="settings-error">{error}</div> : null}
      {notice ? <div className="settings-hint">{notice}</div> : null}
      <section className="settings-section">
        <div className="settings-row">
          <div>
            <div className="settings-label">启用剪贴板历史</div>
            <div className="settings-desc">默认关闭；开启后仅在内存或授权模式下记录。</div>
          </div>
          <HistorySwitch
            enabled={value.enabled}
            onChange={(enabled) => update({ enabled })}
          />
        </div>

        <div className="settings-row">
          <div>
            <div className="settings-label">暂停捕获</div>
            <div className="settings-desc">临时停止记录新内容，保留已有历史。</div>
          </div>
          <HistorySwitch
            enabled={value.paused}
            onChange={(paused) => update({ paused })}
          />
        </div>

        <div className="settings-row">
          <div>
            <div className="settings-label">保留期（秒，0 表示不限）</div>
          </div>
          <input
            type="number"
            min={0}
            value={value.maxAgeSeconds}
            onChange={(event) =>
              handleRetentionChange(Number(event.target.value), value.maxItems)
            }
          />
        </div>

        <div className="settings-row">
          <div>
            <div className="settings-label">最大保留条数</div>
          </div>
          <input
            type="number"
            min={1}
            max={2000}
            value={value.maxItems}
            onChange={(event) =>
              handleRetentionChange(value.maxAgeSeconds, Number(event.target.value))
            }
          />
        </div>

        {onApplyRetention ? (
          <div className="settings-row">
            <button type="button" className="button" onClick={onApplyRetention}>
              立即按保留期清理
            </button>
          </div>
        ) : null}
        {onSave ? (
          <div className="settings-row">
            <button type="button" className="button primary" disabled={saving} onClick={onSave}>
              {saving ? "保存中…" : "保存隐私设置"}
            </button>
          </div>
        ) : null}
        {onSimulateCapture ? (
          <div className="settings-row">
            <input
              type="text"
              placeholder="应用名，例如 Safari"
              aria-label="模拟来源应用"
              value={simulatedApp}
              onChange={(event) => setSimulatedApp(event.target.value)}
            />
            <button
              type="button"
              className="button"
              onClick={() => onSimulateCapture(simulatedApp)}
            >
              模拟一次捕获
            </button>
          </div>
        ) : null}
      </section>

      <section className="settings-section">
        <div className="settings-label">敏感应用排除名单</div>
        <div className="settings-inline-form">
          <input
            type="text"
            placeholder="输入应用名或包名关键字"
            value={appInput}
            onChange={(event) => setAppInput(event.target.value)}
          />
          <button type="button" className="button primary" onClick={handleAddApp}>
            添加
          </button>
        </div>
        <ul className="settings-list">
          {value.excludedApps.map((app) => (
            <li key={app} className="settings-list-item">
              <span>{app}</span>
              <button
                type="button"
                className="button ghost"
                onClick={() => handleRemoveApp(app)}
              >
                移除
              </button>
            </li>
          ))}
        </ul>
      </section>

      <section className="settings-section">
        <div className="settings-label">文件索引授权目录白名单</div>
        <div className="settings-desc">仅允许已授权目录；自动拒绝包含 .. 的路径。</div>
        <div className="settings-inline-form">
          <input
            type="text"
            placeholder="输入绝对目录路径"
            value={rootInput}
            onChange={(event) => setRootInput(event.target.value)}
          />
          <button type="button" className="button primary" onClick={handleAddRoot}>
            授权
          </button>
        </div>
        <ul className="settings-list">
          {value.authorizedRoots.map((root) => (
            <li key={root} className="settings-list-item">
              <span>{root}</span>
              <button
                type="button"
                className="button ghost"
                onClick={() => handleRemoveRoot(root)}
              >
                移除
              </button>
            </li>
          ))}
        </ul>
      </section>
    </div>
  );
}
