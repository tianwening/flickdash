import { useI18n } from "../i18n";

interface FooterProps {
  mode: string;
  settingsHint: string;
  status: string;
  /** The modifier of the platform, so the subview hints read like its keys. */
  modifier?: string;
}

/** The hints at the bottom of the panel. */
export function Footer({ mode, settingsHint, status, modifier = "⌘" }: FooterProps) {
  const { t } = useI18n();
  // A subview keeps its own rows: Enter does something else there, and the
  // clipboard page has two shortcuts the root list does not.
  if (mode === "clipboard") {
    return (
      <div className="footer">
        <span>
          <kbd>↑</kbd>
          <kbd>↓</kbd> {t("footer.select")}
        </span>
        <span>
          <kbd>↵</kbd> {t("footer.restore")}
        </span>
        <span>
          <kbd>{modifier}P</kbd> {t("footer.pin")}
        </span>
        <span>
          <kbd>{modifier}⌫</kbd> {t("footer.remove")}
        </span>
        <span>
          <kbd>esc</kbd> {t("footer.back")}
        </span>
        {status ? <span className="status">{status}</span> : null}
      </div>
    );
  }
  if (mode === "files") {
    return (
      <div className="footer">
        <span>
          <kbd>↑</kbd>
          <kbd>↓</kbd> {t("footer.select")}
        </span>
        <span>
          <kbd>↵</kbd> {t("footer.viewPath")}
        </span>
        <span>
          <kbd>esc</kbd> {t("footer.back")}
        </span>
        {status ? <span className="status">{status}</span> : null}
      </div>
    );
  }
  if (mode === "snippets") {
    return (
      <div className="footer">
        <span>
          <kbd>↑</kbd>
          <kbd>↓</kbd> {t("footer.select")}
        </span>
        <span>
          <kbd>↵</kbd> {t("footer.previewExpand")}
        </span>
        <span>
          <kbd>esc</kbd> {t("footer.back")}
        </span>
        {status ? <span className="status">{status}</span> : null}
      </div>
    );
  }
  if (mode === "window-layout") {
    return (
      <div className="footer">
        <span>
          <kbd>↑</kbd>
          <kbd>↓</kbd> {t("footer.select")}
        </span>
        <span>
          <kbd>↵</kbd> {t("footer.simulatePreview")}
        </span>
        <span>
          <kbd>esc</kbd> {t("footer.back")}
        </span>
        {status ? <span className="status">{status}</span> : null}
      </div>
    );
  }
  return (
    <div className="footer">
      <span>
        <kbd>↑</kbd>
        <kbd>↓</kbd> {t("footer.select")}
      </span>
      <span>
        <kbd>↵</kbd> {mode === "plugin" ? t("footer.run") : t("footer.open")}
      </span>
      <span>
        <kbd>esc</kbd> {mode === "plugin" ? t("footer.back") : t("footer.hide")}
      </span>
      <span>
        <kbd>{settingsHint}</kbd> {t("footer.settings")}
      </span>
      {status ? <span className="status">{status}</span> : null}
    </div>
  );
}
