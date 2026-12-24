import { useI18n } from "../i18n/i18n";

interface FooterProps {
  mode: string;
  settingsHint: string;
  status: string;
  /** The modifier of the platform, so the subview hints read like its keys. */
  modifier?: string;
  onOpenActions?: () => void;
}

const footerClass =
  "flex h-[42px] items-center gap-3.5 border-t border-border bg-elevated px-4 text-[11.5px] text-muted-foreground";
const kbdClass = "fd-kbd";
const statusClass = "ml-auto max-w-[45%] truncate text-destructive";

function ActionsButton({
  modifier,
  label,
  onOpenActions,
}: {
  modifier: string;
  label: string;
  onOpenActions?: () => void;
}) {
  return (
    <button
      type="button"
      className="inline-flex items-center gap-1.5 rounded-[7px] px-2 py-1 text-[12px] text-muted-foreground transition-colors hover:bg-accent hover:text-foreground disabled:opacity-45"
      onClick={onOpenActions}
      disabled={!onOpenActions}
    >
      {label} <kbd className={kbdClass}>{modifier}</kbd>
      <kbd className={kbdClass}>K</kbd>
    </button>
  );
}

/** The hints at the bottom of the panel. */
export function Footer({ mode, status, modifier = "⌘", onOpenActions }: FooterProps) {
  const { t } = useI18n();
  const isSubview =
    mode === "clipboard" ||
    mode === "files" ||
    mode === "snippets" ||
    mode === "window-layout" ||
    mode === "bookmarks" ||
    mode === "store";

  const primaryLabel =
    mode === "clipboard"
      ? t("footer.restore")
      : mode === "files"
        ? t("footer.viewPath")
        : mode === "snippets"
          ? t("footer.previewExpand")
          : mode === "window-layout"
            ? t("footer.simulatePreview")
            : mode === "plugin"
              ? t("footer.run")
              : t("footer.open");

  return (
    <div className={footerClass}>
      {isSubview ? (
        <>
          <span>
            <kbd className={kbdClass}>↑</kbd>
            <kbd className={kbdClass}>↓</kbd> {t("footer.select")}
          </span>
          <span>
            <kbd className={kbdClass}>esc</kbd> {t("footer.back")}
          </span>
        </>
      ) : null}
      {status ? <span className={statusClass}>{status}</span> : null}
      <span className="ml-auto inline-flex items-center gap-2.5 text-[12px] text-muted-foreground">
        <span className={isSubview ? "" : "font-medium text-foreground"}>
          {primaryLabel} <kbd className={kbdClass}>↵</kbd>
        </span>
        <span className="h-3 w-px bg-border" aria-hidden="true" />
        <ActionsButton
          modifier={modifier}
          label={t("actionPanel.aria")}
          onOpenActions={onOpenActions}
        />
      </span>
    </div>
  );
}
