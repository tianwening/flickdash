import { useEffect, useState } from "react";

import { packagesProviders, type PackageProvider } from "../../ipc";
import { errorMessage, useI18n } from "../../i18n/i18n";
import { providerLabel } from "../../lib/packagesLabels";
import {
  SegmentedControl,
  SettingsCard,
  SettingsFootnote,
  SettingsGroupTitle,
  SettingsHeroCard,
  SettingsArtTile,
  SettingsRowC,
} from "./Controls";

/** The providers of the platform, in the order they are offered. */
function platformProviders(platform: string): string[] {
  return platform === "windows" ? ["winget", "scoop", "choco"] : ["brew"];
}

interface PackagesSettingsPageProps {
  platform: string;
  /** The provider the page is locked to, or `auto`. */
  selection: string;
  onChange: (value: string) => void;
}

export function PackagesSettingsPage({
  platform,
  selection,
  onChange,
}: PackagesSettingsPageProps) {
  const { t } = useI18n();
  const [providers, setProviders] = useState<PackageProvider[]>([]);
  const [error, setError] = useState<string | null>(null);
  const offered = platformProviders(platform);

  useEffect(() => {
    let alive = true;
    void packagesProviders()
      .then((rows) => {
        if (!alive) return;
        setProviders(rows);
        setError(null);
      })
      .catch((reason: unknown) => {
        if (!alive) return;
        setError(errorMessage(reason));
      });
    return () => {
      alive = false;
    };
  }, []);

  const options = [
    { value: "auto", label: t("packages.filter.all") },
    ...offered.map((provider) => ({
      value: provider,
      label: providerLabel(provider),
    })),
  ];

  return (
    <div className="flex flex-col gap-4">
      <SettingsHeroCard
        icon={
          <SettingsArtTile name="packages" size={28} />
        }
        title={t("settings.page.packages.title")}
        description={t("settings.page.packages.description")}
      />

      <div>
        <SettingsGroupTitle>{t("settings.page.packages.providerTitle")}</SettingsGroupTitle>
        <SettingsCard>
          <SettingsRowC
            label={t("settings.page.packages.providerLabel")}
            sub={t("settings.page.packages.providerHint")}
          >
            <SegmentedControl
              value={selection}
              ariaLabel={t("settings.page.packages.providerLabel")}
              options={options}
              onChange={(value) => onChange(value)}
            />
          </SettingsRowC>
        </SettingsCard>
        <SettingsFootnote>{t("settings.page.packages.providerFootnote")}</SettingsFootnote>
      </div>

      <div>
        <SettingsGroupTitle>{t("settings.page.packages.detectedTitle")}</SettingsGroupTitle>
        <SettingsCard>
          {offered.map((provider) => {
            const status = providers.find((entry) => entry.id === provider);
            const installed = status?.installed ?? false;
            return (
              <SettingsRowC
                key={provider}
                label={providerLabel(provider)}
                sub={
                  installed
                    ? status?.version
                      ? t("settings.page.packages.version", { version: status.version })
                      : t("settings.page.packages.installed")
                    : t("settings.page.packages.notInstalled")
                }
              />
            );
          })}
        </SettingsCard>
        {error ? <SettingsFootnote>{error}</SettingsFootnote> : null}
      </div>
    </div>
  );
}
