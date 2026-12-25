import { useI18n } from "../i18n/i18n";

interface FooterProps {
  mode: string;
  settingsHint: string;
  status: string;
  primaryLabelOverride?: string;
  /** The modifier of the platform, so the subview hints read like its keys. */
  modifier?: string;
  menuOpen?: boolean;
  onOpenMenu?: () => void;
  onRunPrimary?: () => void;
  onOpenActions?: () => void;
}

const footerClass =
  "pointer-events-none absolute inset-x-0 bottom-0 z-20 flex h-[60px] items-end gap-2 bg-gradient-to-t from-background via-background/60 to-transparent px-3 pb-3 text-[11.5px] text-muted-foreground";
const kbdClass = "fd-kbd";
const statusClass = "ml-auto max-w-[45%] truncate text-destructive";
const glassSurfaceClass =
  "border border-border-strong/75 bg-[color-mix(in_srgb,var(--c-elevated)_84%,transparent)] shadow-[0_4px_14px_rgba(var(--c-shadow),0.12),inset_0_1px_0_rgba(255,255,255,0.65)] backdrop-blur-xl backdrop-saturate-150 dark:border-white/14 dark:shadow-[0_6px_18px_rgba(0,0,0,0.42),inset_0_1px_0_rgba(255,255,255,0.16)]";
const menuButtonClass =
  `pointer-events-auto inline-flex h-[34px] w-[34px] shrink-0 cursor-pointer items-center justify-center rounded-full text-muted-foreground transition-colors hover:bg-accent/80 hover:text-foreground disabled:opacity-45 ${glassSurfaceClass}`;
const pillClass =
  `pointer-events-auto ml-auto inline-flex h-[34px] items-center gap-1 rounded-full pl-2 pr-1.5 text-[12px] text-muted-foreground ${glassSurfaceClass}`;

function MenuGlyph() {
  return (
    <svg width="16" height="16" viewBox="0 0 16 16" fill="none" aria-hidden="true">
      <path
        d="M2.75 5.75H13.25M2.75 10.25H9.5"
        stroke="currentColor"
        strokeWidth="1.65"
        strokeLinecap="round"
      />
    </svg>
  );
}

function ReturnGlyph() {
  return (
    <svg width="11" height="11" viewBox="0 0 12 12" fill="none" aria-hidden="true">
      <path
        d="M9.75 2.75V5.5C9.75 6.60457 8.85457 7.5 7.75 7.5H2.5M2.5 7.5L4.75 5.25M2.5 7.5L4.75 9.75"
        stroke="currentColor"
        strokeWidth="1.4"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </svg>
  );
}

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
      className="inline-flex items-center gap-1.5 rounded-full px-2 py-0.5 text-[12px] text-muted-foreground transition-colors hover:bg-accent/80 hover:text-foreground disabled:opacity-45"
      onClick={onOpenActions}
      disabled={!onOpenActions}
    >
      {label} <kbd className={kbdClass}>{modifier}</kbd>
      <kbd className={kbdClass}>K</kbd>
    </button>
  );
}

/** The hints at the bottom of the panel. */
export function Footer({
  mode,
  status,
  primaryLabelOverride,
  modifier = "⌘",
  menuOpen = false,
  onOpenMenu,
  onRunPrimary,
  onOpenActions,
}: FooterProps) {
  const { t } = useI18n();
  const isRoot = mode === "root";

  const primaryLabel =
    primaryLabelOverride ??
    (mode === "clipboard"
      ? t("footer.restore")
      : mode === "files"
        ? t("footer.viewPath")
        : mode === "snippets"
          ? t("footer.previewExpand")
          : mode === "window-layout"
            ? t("footer.simulatePreview")
            : mode === "emoji"
              ? t("footer.copy")
              : mode === "processes"
                ? t("footer.terminate")
              : mode === "monitor"
                ? t("footer.terminate")
              : mode === "uninstall"
                ? t("footer.uninstall")
              : mode === "packages"
                ? t("footer.upgrade")
              : mode === "plugin"
                ? t("footer.run")
                : t("footer.open"));

  return (
    <div className={footerClass}>
      {isRoot ? (
        <button
          type="button"
          className={`${menuButtonClass}${menuOpen ? " bg-accent/80 text-foreground" : ""}`}
          aria-label={t("footer.menu.aria")}
          aria-expanded={menuOpen}
          title={t("footer.menu.aria")}
          onClick={onOpenMenu}
          disabled={!onOpenMenu}
        >
          <MenuGlyph />
        </button>
      ) : null}
      {status ? <span className={statusClass}>{status}</span> : null}
      <span className={pillClass}>
        <button
          type="button"
          className={`inline-flex cursor-pointer items-center gap-1.5 rounded-full px-2 py-1 text-[12px] transition-colors hover:bg-accent/70 hover:text-foreground disabled:opacity-45 ${isRoot ? "font-medium text-foreground" : "text-muted-foreground"}`}
          onClick={onRunPrimary}
          disabled={!onRunPrimary}
        >
          <span className="max-w-[180px] truncate">{primaryLabel}</span>{" "}
          <kbd className={kbdClass}><ReturnGlyph /></kbd>
        </button>
        <span className="h-3.5 w-px bg-border-strong/60" aria-hidden="true" />
        <ActionsButton
          modifier={modifier}
          label={t("actionPanel.aria")}
          onOpenActions={onOpenActions}
        />
      </span>
    </div>
  );
}
