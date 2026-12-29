import { useCallback, useEffect, useState } from "react";
import { ErrorBoundary } from "./components/ErrorBoundary";
import SettingsView, { type Section } from "./components/SettingsView";
import { ToastStack } from "./components/ToastStack";
import type { Toast } from "./hooks/useLauncher";
import { toastDuration, type ToastStyle } from "./launcher/toasts";
import {
  diagnostics,
  onEvent,
  panelMaterial,
  panelMaterialSet,
  settingsClose,
  settingsGet,
} from "./ipc";
import { keyAction } from "./launcher/keyboard";
import { requestPluginPreferences } from "./plugin/pluginPreferencesTarget";
import {
  MATERIAL_SETTING,
  THEME_SETTING,
  type Material,
  type Theme,
} from "./settings/settings";
import {
  DARK_THEME_SETTING,
  LIGHT_THEME_SETTING,
  applyThemePreset,
  parseDarkThemePreset,
  parseLightThemePreset,
  themeBackgroundColor,
  type DarkThemePreset,
  type LightThemePreset,
} from "./settings/themes";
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
  const [initial] = useState(readInitialParams);
  const [platform, setPlatform] = useState("macos");
  const [section, setSection] = useState<Section>(initial.section);
  const [theme, setTheme] = useState<Theme>("auto");
  const [lightThemePreset, setLightThemePreset] = useState<LightThemePreset>("default");
  const [darkThemePreset, setDarkThemePreset] = useState<DarkThemePreset>("default");
  const [material, setMaterial] = useState<Material>("glass");
  const [materialStatus, setMaterialStatus] = useState<MaterialStatus | null>(null);
  const [toasts, setToasts] = useState<Toast[]>([]);

  const notify = useCallback((message: string, style: ToastStyle = "info") => {
    const id = Date.now() + Math.floor(Math.random() * 1000);
    setToasts((prev) => [...prev.slice(-3), { id, title: message, message: "", style }]);
    window.setTimeout(() => {
      setToasts((prev) => prev.filter((item) => item.id !== id));
    }, toastDuration(style));
  }, []);

  useEffect(() => {
    if (initial.extensionId) {
      requestPluginPreferences(initial.extensionId);
    }
  }, [initial.extensionId]);

  useEffect(() => {
    let active = true;
    void Promise.all([
      diagnostics().catch(() => null),
      settingsGet(THEME_SETTING).catch(() => null),
      settingsGet(LIGHT_THEME_SETTING).catch(() => null),
      settingsGet(DARK_THEME_SETTING).catch(() => null),
      settingsGet(MATERIAL_SETTING).catch(() => null),
      panelMaterial().catch(() => null),
    ]).then(([info, savedTheme, savedLightPreset, savedDarkPreset, savedMaterial, status]) => {
      if (!active) return;
      if (info?.platform) setPlatform(info.platform);
      if (savedTheme === "light" || savedTheme === "dark" || savedTheme === "auto") {
        setTheme(savedTheme);
      }
      setLightThemePreset(parseLightThemePreset(savedLightPreset));
      setDarkThemePreset(parseDarkThemePreset(savedDarkPreset));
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
      const resolved = resolveTheme(theme);
      document.documentElement.dataset.theme = resolved;
      applyThemePreset(resolved, lightThemePreset, darkThemePreset);
    };
    apply();
    if (theme !== "auto" || typeof window === "undefined" || !window.matchMedia) return;
    const mq = window.matchMedia("(prefers-color-scheme: dark)");
    mq.addEventListener("change", apply);
    return () => mq.removeEventListener("change", apply);
  }, [theme, lightThemePreset, darkThemePreset]);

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
      } else if (payload.key === LIGHT_THEME_SETTING) {
        setLightThemePreset(parseLightThemePreset(payload.value));
      } else if (payload.key === DARK_THEME_SETTING) {
        setDarkThemePreset(parseDarkThemePreset(payload.value));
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
      void panelMaterialSet(
        next,
        themeBackgroundColor(resolved, lightThemePreset, darkThemePreset),
      )
        .then((status) => {
          setMaterialStatus(status);
        })
        .catch(() => undefined);
    },
    [theme, lightThemePreset, darkThemePreset],
  );

  const handleClose = useCallback(() => {
    void settingsClose().catch(() => {
      window.close();
    });
  }, []);

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.defaultPrevented || event.repeat) return;
      const action = keyAction({
        key: event.key,
        keyCode: event.keyCode,
        nativeEvent: { isComposing: event.isComposing },
      });
      if (action !== "escape") return;
      event.preventDefault();
      handleClose();
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [handleClose]);

  return (
    <div className="relative flex h-full w-full flex-col overflow-hidden bg-transparent text-foreground">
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
          onClose={handleClose}
          notify={notify}
        />
      </ErrorBoundary>
      <ToastStack toasts={toasts} placement="corner" />
    </div>
  );
}
