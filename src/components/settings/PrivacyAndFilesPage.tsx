import { useState } from "react";
import { useI18n } from "../../i18n";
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
  const { t } = useI18n();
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
            <div className="settings-label">{t("settings.privacy.enableTitle")}</div>
            <div className="settings-desc">{t("settings.privacy.enableDesc")}</div>
          </div>
          <HistorySwitch
            enabled={value.enabled}
            onChange={(enabled) => update({ enabled })}
          />
        </div>

        <div className="settings-row">
          <div>
            <div className="settings-label">{t("settings.privacy.pauseTitle")}</div>
            <div className="settings-desc">{t("settings.privacy.pauseDesc")}</div>
          </div>
          <HistorySwitch
            enabled={value.paused}
            onChange={(paused) => update({ paused })}
          />
        </div>

        <div className="settings-row">
          <div>
            <div className="settings-label">{t("settings.privacy.maxAgeLabel")}</div>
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
            <div className="settings-label">{t("settings.privacy.maxItemsLabel")}</div>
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
              {t("settings.privacy.applyRetention")}
            </button>
          </div>
        ) : null}
        {onSave ? (
          <div className="settings-row">
            <button type="button" className="button primary" disabled={saving} onClick={onSave}>
              {saving ? t("common.saving") : t("settings.privacy.save")}
            </button>
          </div>
        ) : null}
        {onSimulateCapture ? (
          <div className="settings-row">
            <input
              type="text"
              placeholder={t("settings.privacy.simPlaceholder")}
              aria-label={t("settings.privacy.simAria")}
              value={simulatedApp}
              onChange={(event) => setSimulatedApp(event.target.value)}
            />
            <button
              type="button"
              className="button"
              onClick={() => onSimulateCapture(simulatedApp)}
            >
              {t("settings.privacy.simButton")}
            </button>
          </div>
        ) : null}
      </section>

      <section className="settings-section">
        <div className="settings-label">{t("settings.privacy.excludedHeading")}</div>
        <div className="settings-inline-form">
          <input
            type="text"
            placeholder={t("settings.privacy.excludedPlaceholder")}
            value={appInput}
            onChange={(event) => setAppInput(event.target.value)}
          />
          <button type="button" className="button primary" onClick={handleAddApp}>
            {t("common.add")}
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
                {t("common.remove")}
              </button>
            </li>
          ))}
        </ul>
      </section>

      <section className="settings-section">
        <div className="settings-label">{t("settings.privacy.rootsHeading")}</div>
        <div className="settings-desc">{t("settings.privacy.rootsDesc")}</div>
        <div className="settings-inline-form">
          <input
            type="text"
            placeholder={t("settings.privacy.rootsPlaceholder")}
            value={rootInput}
            onChange={(event) => setRootInput(event.target.value)}
          />
          <button type="button" className="button primary" onClick={handleAddRoot}>
            {t("settings.privacy.authorize")}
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
                {t("common.remove")}
              </button>
            </li>
          ))}
        </ul>
      </section>
    </div>
  );
}
