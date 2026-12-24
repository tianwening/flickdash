import { useCallback, useEffect, useState } from "react";
import { ErrorBoundary } from "./components/ErrorBoundary";
import SettingsView, { type Section } from "./components/SettingsView";
import { ToastStack } from "./components/ToastStack";
import type { Toast } from "./hooks/useLauncher";
import {
  diagnostics,
  onEvent,
  panelMaterial,
  panelMaterialSet,
  settingsGet,
} from "./ipc";
import { requestPluginPreferences } from "./plugin/pluginPreferencesTarget";
import {
  MATERIAL_SETTING,
  PANEL_BACKGROUND,
  THEME_SETTING,
  type Material,
  type Theme,
} from "./settings/settings";
import type { MaterialStatus } from "./types";

function resolveTheme(theme: Theme): "light" | "dark" {
  if (theme === "light" || theme === "dark") return theme;
  if (typeof window !== "undefined" && window.matchMedia?.("(prefers-color-scheme: dark)").matches) {
    return "dark";
  }
  return "light";
}

function readInitialParams(): { section: Section; extensionId: string | null } {
  if (typeof window === "undefined") {
    return { section: "general", extensionId: null };
  }
  const params = new URLSearchParams(window.location.search);
  const rawSection = (params.get("section") || "general") as Section;
  const extensionId = params.get("extension");
  if (extensionId) {
    return { section: "extension", extensionId };
  }
  return { section: rawSection, extensionId: null };
}

export default function SettingsWindowApp() {
  const initial = readInitialParams();
  const [platform, setPlatform] = useState("macos");
  const [section, setSection] = useState<Section>(initial.section);
  const [theme, setTheme] = useState<Theme>("auto");
  const [material, setMaterial] = useState<Material>("glass");
  const [materialStatus, setMaterialStatus] = useState<MaterialStatus | null>(null);
  const [toasts, setToasts] = useState<Toast[]>([]);

  const notify = useCallback((message: string, style: "info" | "error" | "warning" = "info") => {
    const id = Date.now() + Math.floor(Math.random() * 1000);
    setToasts((prev) => [...prev.slice(-3), { id, title: message, message, style }]);
    window.setTimeout(() => {
      setToasts((prev) => prev.filter((item) => item.id !== id));
    }, 3200);
  }, []);

  useEffect(() => {
    if (initial.extensionId) {
      requestPluginPreferences(initial.extensionId);
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  useEffect(() => {
    let active = true;
    void Promise.all([
      diagnostics().catch(() => null),
      settingsGet(THEME_SETTING).catch(() => null),
      settingsGet(MATERIAL_SETTING).catch(() => null),
      panelMaterial().catch(() => null),
    ]).then(([info, savedTheme, savedMaterial, status]) => {
      if (!active) return;
      if (info?.platform) setPlatform(info.platform);
      if (savedTheme === "light" || savedTheme === "dark" || savedTheme === "auto") {
        setTheme(savedTheme);
      }
      if (savedMaterial === "glass" || savedMaterial === "solid") {
        setMaterial(savedMaterial);
      }
      if (status) {
        setMaterialStatus(status);
        setMaterial(status.effective);
      }
    });
    return () => {
      active = false;
    };
  }, []);

  useEffect(() => {
    const apply = () => {
      document.documentElement.dataset.theme = resolveTheme(theme);
    };
    apply();
    if (theme !== "auto" || typeof window === "undefined" || !window.matchMedia) return;
    const mq = window.matchMedia("(prefers-color-scheme: dark)");
    mq.addEventListener("change", apply);
    return () => mq.removeEventListener("change", apply);
  }, [theme]);

  useEffect(() => {
    document.documentElement.dataset.material = materialStatus?.effective ?? material;
  }, [material, materialStatus]);

  useEffect(() => {
    let active = true;
    const unlisteners: Array<() => void> = [];

    const subscribe = <T,>(name: string, handler: (payload: T) => void) => {
      try {
        void Promise.resolve(onEvent<T>(name, handler))
          .then((unlisten) => {
            if (!active) {
              unlisten();
              return;
            }
            unlisteners.push(unlisten);
          })
          .catch((error: unknown) => {
            console.warn(`[settings] Failed to subscribe to ${name}`, error);
          });
      } catch (error) {
        console.warn(`[settings] Failed to subscribe to ${name}`, error);
      }
    };

    subscribe<{ section?: string | null; extensionId?: string | null }>(
      "settings://navigate",
      (payload) => {
        if (payload.extensionId) {
          requestPluginPreferences(payload.extensionId);
          setSection("extension");
        } else if (payload.section) {
          setSection(payload.section as Section);
        }
      },
    );
    subscribe<{ key: string; value: string }>("settings://changed", (payload) => {
      if (
        payload.key === THEME_SETTING &&
        (payload.value === "auto" || payload.value === "light" || payload.value === "dark")
      ) {
        setTheme(payload.value);
      }
    });
    subscribe<MaterialStatus>("settings://material-changed", (status) => {
      setMaterialStatus(status);
      setMaterial(status.effective);
    });

    return () => {
      active = false;
      for (const unlisten of unlisteners) {
        try {
          unlisten();
        } catch (error) {
          console.warn("[settings] Failed to unlisten event", error);
        }
      }
    };
  }, []);

  const handleMaterialChange = useCallback(
    (next: Material) => {
      setMaterial(next);
      const resolved = resolveTheme(theme);
      void panelMaterialSet(next, PANEL_BACKGROUND[resolved])
        .then((status) => {
          setMaterialStatus(status);
        })
        .catch(() => undefined);
    },
    [theme],
  );

  return (
    <div className="settings-window-shell">
      <ErrorBoundary scope="settings">
        <SettingsView
          standalone
          platform={platform}
          section={section}
          theme={theme}
          material={material}
          materialStatus={materialStatus}
          onThemeChange={setTheme}
          onMaterialChange={handleMaterialChange}
          onHistoryChange={() => undefined}
          onClose={() => {
            window.close();
          }}
          notify={notify}
        />
      </ErrorBoundary>
      <ToastStack toasts={toasts} />
    </div>
  );
}
