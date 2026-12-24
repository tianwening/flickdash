import { useState } from "react";
import { useI18n } from "../../i18n/i18n";
import { fileRootsPick } from "../../ipc";
import { Button } from "../ui/button";
import { Card } from "../ui/card";
import { Input } from "../ui/input";
import { HistorySwitch } from "./Controls";
import { SettingsPageHeader } from "./SettingsPageHeader";
import {
  addAuthorizedRoot,
  addExcludedApp,
  clampRetention,
  type PrivacyPolicyConfig,
} from "../../settings/privacyPolicy";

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

  const handlePickRoot = async () => {
    const picked = await fileRootsPick();
    if (!picked) {
      return;
    }
    if (onAuthorizeRoot) {
      onAuthorizeRoot(picked);
    } else {
      const next = addAuthorizedRoot(value.authorizedRoots, picked);
      if (next !== value.authorizedRoots) {
        update({ authorizedRoots: next });
      }
    }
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
    <div className="space-y-4">
      {error ? (
        <div className="rounded-control border border-destructive/30 bg-destructive/10 px-3 py-2 text-[12px] text-destructive">
          {error}
        </div>
      ) : null}
      {notice ? (
        <div className="rounded-control border border-border bg-elevated px-3 py-2 text-[12px] text-muted-foreground">
          {notice}
        </div>
      ) : null}
      <Card className="space-y-3 p-3.5">
        <div className="flex items-center justify-between gap-3">
          <div>
            <div className="text-[13px] font-medium text-foreground">
              {t("settings.privacy.enableTitle")}
            </div>
            <div className="text-[12px] text-muted-foreground">
              {t("settings.privacy.enableDesc")}
            </div>
          </div>
          <HistorySwitch
            enabled={value.enabled}
            onChange={(enabled) => update({ enabled })}
          />
        </div>

        <div className="flex items-center justify-between gap-3">
          <div>
            <div className="text-[13px] font-medium text-foreground">
              {t("settings.privacy.pauseTitle")}
            </div>
            <div className="text-[12px] text-muted-foreground">
              {t("settings.privacy.pauseDesc")}
            </div>
          </div>
          <HistorySwitch
            enabled={value.paused}
            onChange={(paused) => update({ paused })}
          />
        </div>

        <div className="flex items-center justify-between gap-3">
          <div>
            <div className="text-[13px] font-medium text-foreground">
              {t("settings.privacy.maxAgeLabel")}
            </div>
          </div>
          <Input
            className="w-28"
            type="number"
            min={0}
            value={value.maxAgeSeconds}
            onChange={(event) =>
              handleRetentionChange(Number(event.target.value), value.maxItems)
            }
          />
        </div>

        <div className="flex items-center justify-between gap-3">
          <div>
            <div className="text-[13px] font-medium text-foreground">
              {t("settings.privacy.maxItemsLabel")}
            </div>
          </div>
          <Input
            className="w-28"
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
          <div className="flex items-center gap-2">
            <Button type="button" variant="secondary" size="sm" onClick={onApplyRetention}>
              {t("settings.privacy.applyRetention")}
            </Button>
          </div>
        ) : null}
        {onSave ? (
          <div className="flex items-center gap-2">
            <Button type="button" variant="default" size="sm" disabled={saving} onClick={onSave}>
              {saving ? t("common.saving") : t("settings.privacy.save")}
            </Button>
          </div>
        ) : null}
        {onSimulateCapture ? (
          <div className="flex items-center gap-2">
            <Input
              type="text"
              placeholder={t("settings.privacy.simPlaceholder")}
              aria-label={t("settings.privacy.simAria")}
              value={simulatedApp}
              onChange={(event) => setSimulatedApp(event.target.value)}
            />
            <Button
              type="button"
              variant="secondary"
              size="sm"
              onClick={() => onSimulateCapture(simulatedApp)}
            >
              {t("settings.privacy.simButton")}
            </Button>
          </div>
        ) : null}
      </Card>

      <Card className="space-y-3 p-3.5">
        <SettingsPageHeader title={t("settings.privacy.excludedHeading")} />
        <div className="flex items-center gap-2">
          <Input
            type="text"
            placeholder={t("settings.privacy.excludedPlaceholder")}
            value={appInput}
            onChange={(event) => setAppInput(event.target.value)}
          />
          <Button type="button" variant="default" size="sm" onClick={handleAddApp}>
            {t("common.add")}
          </Button>
        </div>
        <ul className="divide-y divide-border overflow-hidden rounded-control border border-border">
          {value.excludedApps.map((app) => (
            <li key={app} className="flex items-center justify-between gap-2 px-3 py-1.5 text-[13px]">
              <span className="truncate text-foreground">{app}</span>
              <Button
                type="button"
                variant="ghost"
                size="xs"
                onClick={() => handleRemoveApp(app)}
              >
                {t("common.remove")}
              </Button>
            </li>
          ))}
        </ul>
      </Card>

      <Card className="space-y-3 p-3.5">
        <SettingsPageHeader
          title={t("settings.privacy.rootsHeading")}
          description={t("settings.privacy.rootsDesc")}
        />
        <div className="flex items-center gap-2">
          <Input
            type="text"
            placeholder={t("settings.privacy.rootsPlaceholder")}
            value={rootInput}
            onChange={(event) => setRootInput(event.target.value)}
          />
          <Button type="button" variant="default" size="sm" onClick={handleAddRoot}>
            {t("settings.privacy.authorize")}
          </Button>
          <Button type="button" variant="outline" size="sm" onClick={() => void handlePickRoot()}>
            {t("settings.privacy.pickFolder")}
          </Button>
        </div>
        <ul className="divide-y divide-border overflow-hidden rounded-control border border-border">
          {value.authorizedRoots.map((root) => (
            <li key={root} className="flex items-center justify-between gap-2 px-3 py-1.5 text-[13px]">
              <span className="truncate font-mono text-[12px] text-foreground">{root}</span>
              <Button
                type="button"
                variant="ghost"
                size="xs"
                onClick={() => handleRemoveRoot(root)}
              >
                {t("common.remove")}
              </Button>
            </li>
          ))}
        </ul>
      </Card>
    </div>
  );
}
