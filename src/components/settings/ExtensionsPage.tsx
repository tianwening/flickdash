import { useEffect, useState } from "react";
import { useI18n } from "../../i18n/i18n";
import { onPluginPreferencesRequest, pluginPreferencesTarget } from "../../plugin/pluginPreferencesTarget";
import { ExtensionStoreView } from "../ExtensionStoreView";
import { PluginManager } from "../PluginManager";
import { Button } from "../ui/button";
import { ImportPage } from "./ImportPage";

export type ExtensionsTab = "installed" | "store" | "import";

interface ExtensionsPageProps {
  initialTab?: ExtensionsTab;
  onChanged: () => void;
  notify: (message: string, style?: "info" | "error" | "warning") => void;
}

export function ExtensionsPage({
  initialTab = "installed",
  onChanged,
  notify,
}: ExtensionsPageProps) {
  const { t } = useI18n();
  const [tab, setTab] = useState<ExtensionsTab>(() =>
    pluginPreferencesTarget() ? "installed" : initialTab,
  );

  useEffect(() => {
    setTab(initialTab);
  }, [initialTab]);

  useEffect(() => {
    return onPluginPreferencesRequest(() => {
      setTab("installed");
    });
  }, []);

  return (
    <div className="space-y-4">
      <div className="inline-flex items-center gap-0.5 rounded-control border border-border bg-sunken p-0.5">
        <Button
          type="button"
          size="xs"
          variant={tab === "installed" ? "default" : "ghost"}
          onClick={() => setTab("installed")}
        >
          {t("settings.extensions.tabInstalled")}
        </Button>
        <Button
          type="button"
          size="xs"
          variant={tab === "store" ? "default" : "ghost"}
          onClick={() => setTab("store")}
        >
          {t("settings.extensions.tabStore")}
        </Button>
        <Button
          type="button"
          size="xs"
          variant={tab === "import" ? "default" : "ghost"}
          onClick={() => setTab("import")}
        >
          {t("settings.extensions.tabImport")}
        </Button>
      </div>

      {tab === "installed" ? <PluginManager /> : null}
      {tab === "store" ? (
        <ExtensionStoreView onChanged={onChanged} notify={notify} />
      ) : null}
      {tab === "import" ? (
        <ImportPage onImported={onChanged} notify={notify} />
      ) : null}
    </div>
  );
}
