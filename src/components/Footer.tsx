import { useI18n } from "../i18n";

interface FooterProps {
  mode: string;
  settingsHint: string;
  status: string;
  /** The modifier of the platform, so the subview hints read like its keys. */
  modifier?: string;
  onOpenActions?: () => void;
}

const footerClass =
  "flex items-center gap-4 border-t border-border bg-elevated px-4 py-2 text-[11px] text-muted-foreground";
const kbdClass =
  "mr-0.5 inline-block min-w-[16px] rounded-[5px] border border-border-strong bg-background px-1 py-px text-center font-sans text-[10px] text-muted-foreground";
const statusClass =
  "ml-auto max-w-[45%] truncate text-destructive";

/** The hints at the bottom of the panel. */
export function Footer({ mode, status, modifier = "⌘", onOpenActions }: FooterProps) {
  const { t } = useI18n();
  // A subview keeps its own rows: Enter does something else there, and the
  // clipboard page has two shortcuts the root list does not.
  if (mode === "clipboard") {
    return (
      <div className={footerClass}>
        <span>
          <kbd className={kbdClass}>↑</kbd>
          <kbd className={kbdClass}>↓</kbd> {t("footer.select")}
        </span>
        <span>
          <kbd className={kbdClass}>esc</kbd> {t("footer.back")}
        </span>
        {status ? <span className={statusClass}>{status}</span> : null}
        <span className="ml-auto inline-flex items-center gap-2.5 text-[12px] text-muted-foreground">
          <span>
            {t("footer.restore")} <kbd className={kbdClass}>↵</kbd>
          </span>
          <span className="h-3 w-px bg-border" aria-hidden="true" />
          <span>
            {t("actionPanel.aria")} <kbd className={kbdClass}>{modifier}</kbd>
            <kbd className={kbdClass}>K</kbd>
          </span>
        </span>
      </div>
    );
  }
  if (mode === "files") {
    return (
      <div className={footerClass}>
        <span>
          <kbd className={kbdClass}>↑</kbd>
          <kbd className={kbdClass}>↓</kbd> {t("footer.select")}
        </span>
        <span>
          <kbd className={kbdClass}>↵</kbd> {t("footer.viewPath")}
        </span>
        <span>
          <kbd className={kbdClass}>esc</kbd> {t("footer.back")}
        </span>
        {status ? <span className={statusClass}>{status}</span> : null}
      </div>
    );
  }
  if (mode === "snippets") {
    return (
      <div className={footerClass}>
        <span>
          <kbd className={kbdClass}>↑</kbd>
          <kbd className={kbdClass}>↓</kbd> {t("footer.select")}
        </span>
        <span>
          <kbd className={kbdClass}>↵</kbd> {t("footer.previewExpand")}
        </span>
        <span>
          <kbd className={kbdClass}>esc</kbd> {t("footer.back")}
        </span>
        {status ? <span className={statusClass}>{status}</span> : null}
      </div>
    );
  }
  if (mode === "window-layout") {
    return (
      <div className={footerClass}>
        <span>
          <kbd className={kbdClass}>↑</kbd>
          <kbd className={kbdClass}>↓</kbd> {t("footer.select")}
        </span>
        <span>
          <kbd className={kbdClass}>↵</kbd> {t("footer.simulatePreview")}
        </span>
        <span>
          <kbd className={kbdClass}>esc</kbd> {t("footer.back")}
        </span>
        {status ? <span className={statusClass}>{status}</span> : null}
      </div>
    );
  }
  return (
    <div className={footerClass}>
      {status ? <span className={statusClass}>{status}</span> : null}
      <span className="ml-auto inline-flex items-center gap-2.5 text-[12px] text-muted-foreground">
        <span className="font-medium text-foreground">
          {mode === "plugin" ? t("footer.run") : t("footer.open")} <kbd className={kbdClass}>↵</kbd>
        </span>
        <span className="h-3 w-px bg-border" aria-hidden="true" />
        <button
          type="button"
          className="inline-flex items-center gap-1 rounded px-1.5 py-0.5 text-[12px] text-muted-foreground transition-colors hover:bg-elevated hover:text-foreground disabled:opacity-45"
          onClick={onOpenActions}
          disabled={!onOpenActions}
        >
          {t("actionPanel.aria")} <kbd className={kbdClass}>{modifier}</kbd>
          <kbd className={kbdClass}>K</kbd>
        </button>
      </span>
    </div>
  );
}
