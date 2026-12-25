import { StrictMode } from "react";
import { createRoot } from "react-dom/client";

import App from "./App";
import NoteWindowApp from "./NoteWindowApp";
import PreviewWindowApp from "./PreviewWindowApp";
import SettingsWindowApp from "./SettingsWindowApp";
import { ErrorBoundary } from "./components/ErrorBoundary";
import { initLocale, watchLocale } from "./i18n/locale";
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

/**
 * The stored language is read before the first paint, so the panel never
 * shows the system language when the user picked another one. The timeout
 * keeps the panel from waiting for a slow backend.
 */
const ready = Promise.race([
  initLocale(),
  new Promise((resolve) => setTimeout(resolve, 800)),
]);

void ready.finally(() => {
  watchLocale();
  createRoot(container).render(
    <StrictMode>
      <ErrorBoundary scope="root">
        {isSettingsWindow ? (
          <SettingsWindowApp />
        ) : isNoteWindow ? (
          <NoteWindowApp />
        ) : isPreviewWindow ? (
          <PreviewWindowApp />
        ) : (
          <App />
        )}
      </ErrorBoundary>
    </StrictMode>,
  );
});
