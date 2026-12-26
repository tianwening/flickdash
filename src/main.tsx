import { StrictMode, type ComponentType } from "react";
import { createRoot } from "react-dom/client";

import { ErrorBoundary } from "./components/ErrorBoundary";
import { initLocale, watchLocale } from "./i18n/locale";
import { initOverlayScrollbar } from "./lib/overlayScrollbar";
import "./styles.css";

const container = document.getElementById("root");
if (!container) throw new Error("missing #root container");

const windowParam =
  typeof window !== "undefined"
    ? new URLSearchParams(window.location.search).get("window")
    : null;
const isSettingsWindow = windowParam === "settings";
const isNoteWindow = windowParam === "note";
const isPreviewWindow = windowParam === "preview";

if (isSettingsWindow) {
  document.documentElement.dataset.window = "settings";
} else if (isNoteWindow) {
  document.documentElement.dataset.window = "note";
} else if (isPreviewWindow) {
  document.documentElement.dataset.window = "preview";
}

const disposeOverlayScrollbar = initOverlayScrollbar();
if (import.meta.hot) {
  import.meta.hot.dispose(() => disposeOverlayScrollbar());
}

function loadWindowRoot(): Promise<{ default: ComponentType }> {
  if (isSettingsWindow) return import("./SettingsWindowApp");
  if (isNoteWindow) return import("./NoteWindowApp");
  if (isPreviewWindow) return import("./PreviewWindowApp");
  return import("./App");
}

/**
 * The stored language and the active window chunk load in parallel before
 * the first paint, so each window only downloads its own code with no extra
 * waterfall. `initLocale` bounds the backend lookup internally and always
 * awaits the dictionary chunk before rendering so the first frame has zero
 * language flicker.
 */
const localeReady = initLocale();
const windowModuleReady = loadWindowRoot();

void Promise.all([localeReady, windowModuleReady]).then(([, windowModule]) => {
  const WindowRoot = windowModule.default;
  watchLocale();
  createRoot(container).render(
    <StrictMode>
      <ErrorBoundary scope="root">
        <WindowRoot />
      </ErrorBoundary>
    </StrictMode>,
  );
});
