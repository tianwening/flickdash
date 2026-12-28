import { useCallback, useEffect, useState } from "react";
import { X } from "lucide-react";
import { errorMessage, useI18n } from "../../i18n/i18n";
import {
  browserAllow,
  browserForget,
  browserHostInstall,
  browserHostUninstall,
  browserSetBlockedSites,
  browserSetNickname,
  browserStatus,
  type BrowserStatus,
} from "../../ipc";
import { InlineError } from "../ui/InlineError";
import { CommandListCard, type CommandRowData } from "./CommandListCard";
import {
  SettingsArtTile,
  SettingsButton,
  SettingsCard,
  SettingsFootnote,
  SettingsGroupTitle,
  SettingsHeroCard,
  SettingsRowC,
} from "./Controls";

const INPUT_CLS =
  "h-7 rounded-md border border-border bg-input px-2 text-[12px] text-foreground outline-none focus:border-accent";

interface BrowserSettingsPageProps {
  platform: string;
  selectedId: string | null;
  aliasMap: Map<string, string>;
  hotkeyMap: Map<string, string>;
  conflictMap: Map<string, string>;
  onSelect: (id: string) => void;
  onSaveAlias: (commandId: string, alias: string) => void;
  onClearAlias: (commandId: string) => void;
  onSaveHotkey: (commandId: string, shortcut: string) => void;
  onClearHotkey: (commandId: string) => void;
}

export function BrowserSettingsPage({
  platform,
  selectedId,
  aliasMap,
  hotkeyMap,
  conflictMap,
  onSelect,
  onSaveAlias,
  onClearAlias,
  onSaveHotkey,
  onClearHotkey,
}: BrowserSettingsPageProps) {
  const { t } = useI18n();
  const [status, setStatus] = useState<BrowserStatus | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [siteInput, setSiteInput] = useState("");
  const [nicknameDrafts, setNicknameDrafts] = useState<Record<string, string>>({});

  const refresh = useCallback(async () => {
    try {
      const next = await browserStatus();
      setStatus(next);
      setError(null);
      const drafts: Record<string, string> = {};
      for (const item of next.browsers) {
        drafts[item.browser] = item.nickname ?? "";
      }
      setNicknameDrafts(drafts);
    } catch (err) {
      setError(errorMessage(err));
    }
  }, []);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  const handleInstallHost = async (browser: string) => {
    setBusy(true);
    setError(null);
    try {
      await browserHostInstall(browser);
      await refresh();
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusy(false);
    }
  };

  const handleUninstallHost = async (browser: string) => {
    setBusy(true);
    setError(null);
    try {
      await browserHostUninstall(browser);
      await refresh();
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusy(false);
    }
  };

  const handleForgetToggle = async (browser: string, forgotten: boolean) => {
    setBusy(true);
    setError(null);
    try {
      if (forgotten) {
        await browserAllow(browser);
      } else {
        await browserForget(browser);
      }
      await refresh();
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusy(false);
    }
  };

  const handleSaveNickname = async (browser: string) => {
    const value = nicknameDrafts[browser] ?? "";
    try {
      await browserSetNickname(browser, value);
      await refresh();
    } catch (err) {
      setError(errorMessage(err));
    }
  };

  const handleAddSite = async () => {
    const trimmed = siteInput.trim();
    if (!trimmed) return;
    const current = status?.blockedSites ?? [];
    try {
      await browserSetBlockedSites([...current, trimmed]);
      setSiteInput("");
      await refresh();
    } catch (err) {
      setError(errorMessage(err));
    }
  };

  const handleRemoveSite = async (site: string) => {
    const current = status?.blockedSites ?? [];
    try {
      await browserSetBlockedSites(current.filter((item) => item !== site));
      await refresh();
    } catch (err) {
      setError(errorMessage(err));
    }
  };

  const commandRows: CommandRowData[] = [
    {
      id: "builtin:install-browser-extension",
      title: t("builtin.install-browser-extension.title"),
      icon: <SettingsArtTile name="install-browser-extension" size={24} />,
      alias: aliasMap.get("builtin:install-browser-extension") ?? null,
      shortcut: hotkeyMap.get("builtin:install-browser-extension") ?? null,
      conflict: conflictMap.get("builtin:install-browser-extension") ?? null,
    },
    {
      id: "builtin:browser",
      title: t("builtin.browser.title"),
      icon: <SettingsArtTile name="browser" size={24} />,
      alias: aliasMap.get("builtin:browser") ?? null,
      shortcut: hotkeyMap.get("builtin:browser") ?? null,
      conflict: conflictMap.get("builtin:browser") ?? null,
    },
  ];

  const connected = status?.connected ?? false;
  const paired = status?.paired ?? [];
  const installedBrowsers = (status?.browsers ?? []).filter((item) => item.installed);
  const blockedSites = status?.blockedSites ?? [];

  return (
    <>
      <SettingsHeroCard
        icon={<SettingsArtTile name="browser" size={34} />}
        title={t("settings.nav.browser")}
        description={t("settings.page.browser.subtitle")}
      />

      <SettingsGroupTitle>{t("settings.page.browser.extensionHeading")}</SettingsGroupTitle>
      <SettingsCard>
        <SettingsRowC
          label={
            <span className="inline-flex items-center gap-2">
              <span>{t("settings.page.browser.extensionStatusTitle")}</span>
              <span
                className={
                  connected
                    ? "h-2 w-2 rounded-full bg-emerald-500"
                    : "h-2 w-2 rounded-full bg-rose-500"
                }
                aria-hidden="true"
              />
            </span>
          }
          sub={
            connected
              ? t("settings.page.browser.extensionConnected", { count: paired.length })
              : t("settings.page.browser.extensionDisconnected")
          }
        >
          <div className="flex items-center gap-2">
            <SettingsButton
              disabled={busy}
              onClick={() => void handleInstallHost("all")}
            >
              {t("settings.page.browser.installAllHosts")}
            </SettingsButton>
            <SettingsButton disabled={busy} onClick={() => void refresh()}>
              {t("settings.page.browser.refresh")}
            </SettingsButton>
          </div>
        </SettingsRowC>
        {error ? (
          <SettingsRowC label={<InlineError message={error} />} />
        ) : null}
      </SettingsCard>

      <SettingsGroupTitle>{t("settings.page.browser.pairedHeading")}</SettingsGroupTitle>
      <SettingsFootnote>{t("settings.page.browser.pairedDesc")}</SettingsFootnote>
      <SettingsCard>
        {paired.length === 0 ? (
          <SettingsRowC
            label={t("settings.page.browser.noPairedTitle")}
            sub={t("settings.page.browser.noPairedDesc")}
          />
        ) : (
          paired.map((item) => (
            <SettingsRowC
              key={item.id}
              label={item.browser}
              sub={[item.version, item.profile].filter(Boolean).join(" · ")}
            >
              <SettingsButton
                disabled={busy}
                onClick={() => void handleForgetToggle(item.browser, false)}
              >
                {t("settings.page.browser.forget")}
              </SettingsButton>
            </SettingsRowC>
          ))
        )}
      </SettingsCard>

      <SettingsGroupTitle>{t("settings.page.browser.hostsHeading")}</SettingsGroupTitle>
      <SettingsCard>
        {installedBrowsers.length === 0 ? (
          <SettingsRowC label={t("settings.page.browser.hostsEmpty")} />
        ) : (
          installedBrowsers.map((item) => {
            const detail = [
              item.hostInstalled
                ? t("settings.page.browser.hostInstalled")
                : t("settings.page.browser.hostMissing"),
              item.extensionProfiles.length > 0
                ? t("settings.page.browser.extensionProfiles", {
                    profiles: item.extensionProfiles.join("、"),
                  })
                : "",
              item.forgotten ? t("settings.page.browser.forgottenBadge") : "",
            ]
              .filter(Boolean)
              .join(" · ");
            return (
              <SettingsRowC key={item.browser} label={item.displayName} sub={detail}>
                <div className="flex items-center gap-2">
                  <input
                    type="text"
                    className={`${INPUT_CLS} w-28`}
                    value={nicknameDrafts[item.browser] ?? ""}
                    placeholder={t("settings.page.browser.nicknamePlaceholder")}
                    aria-label={t("settings.page.browser.nicknamePlaceholder")}
                    onChange={(event) =>
                      setNicknameDrafts((prev) => ({
                        ...prev,
                        [item.browser]: event.target.value,
                      }))
                    }
                    onBlur={() => void handleSaveNickname(item.browser)}
                    onKeyDown={(event) => {
                      if (event.key === "Enter") {
                        void handleSaveNickname(item.browser);
                      }
                    }}
                  />
                  {item.hostInstalled ? (
                    <SettingsButton
                      disabled={busy}
                      onClick={() => void handleUninstallHost(item.browser)}
                    >
                      {t("settings.page.browser.uninstallHost")}
                    </SettingsButton>
                  ) : (
                    <SettingsButton
                      disabled={busy}
                      onClick={() => void handleInstallHost(item.browser)}
                    >
                      {t("settings.page.browser.installHost")}
                    </SettingsButton>
                  )}
                  <SettingsButton
                    disabled={busy}
                    onClick={() => void handleForgetToggle(item.browser, item.forgotten)}
                  >
                    {item.forgotten
                      ? t("settings.page.browser.allow")
                      : t("settings.page.browser.forget")}
                  </SettingsButton>
                </div>
              </SettingsRowC>
            );
          })
        )}
      </SettingsCard>

      <SettingsGroupTitle>{t("settings.page.browser.blockedHeading")}</SettingsGroupTitle>
      <SettingsCard>
        <SettingsRowC
          label={t("settings.page.browser.blockedLabel")}
          sub={t("settings.page.browser.blockedDesc")}
        >
          <div className="flex items-center gap-2">
            <input
              type="text"
              className={`${INPUT_CLS} w-44`}
              value={siteInput}
              placeholder={t("settings.page.browser.blockedPlaceholder")}
              aria-label={t("settings.page.browser.blockedLabel")}
              onChange={(event) => setSiteInput(event.target.value)}
              onKeyDown={(event) => {
                if (event.key === "Enter") {
                  void handleAddSite();
                }
              }}
            />
            <SettingsButton onClick={() => void handleAddSite()}>
              {t("settings.page.browser.blockedAdd")}
            </SettingsButton>
          </div>
        </SettingsRowC>
        {blockedSites.length > 0 ? (
          <div className="flex flex-wrap gap-1.5 px-3.5 pb-3 pt-1">
            {blockedSites.map((site) => (
              <span
                key={site}
                className="inline-flex items-center gap-1 rounded-md bg-foreground/[0.07] px-2 py-0.5 text-[12px] text-foreground dark:bg-white/[0.10]"
              >
                <span>{site}</span>
                <button
                  type="button"
                  aria-label={t("settings.page.browser.blockedRemove", { site })}
                  className="text-muted-foreground hover:text-foreground"
                  onClick={() => void handleRemoveSite(site)}
                >
                  <X size={12} />
                </button>
              </span>
            ))}
          </div>
        ) : null}
      </SettingsCard>

      <SettingsGroupTitle>{t("settings.commandsHeading")}</SettingsGroupTitle>
      <SettingsCard>
        <CommandListCard
          items={commandRows}
          platform={platform}
          selectedId={selectedId}
          emptyText={t("settings.page.browser.commandsEmpty")}
          onSelect={onSelect}
          onSaveAlias={onSaveAlias}
          onClearAlias={onClearAlias}
          onSaveHotkey={onSaveHotkey}
          onClearHotkey={onClearHotkey}
        />
      </SettingsCard>
    </>
  );
}
