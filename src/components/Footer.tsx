import type { ReactNode } from "react";
import { useI18n } from "../i18n/i18n";

interface FooterProps {
  mode: string;
  settingsHint: string;
  status: string;
  primaryLabelOverride?: string;
  hidePrimary?: boolean;
  /** Optional bottom-left status or active-item metadata rendered inside the floating footer. */
  leftContent?: ReactNode;
  /** The modifier of the platform, so the subview hints read like its keys. */
  modifier?: string;
  menuOpen?: boolean;
  onOpenMenu?: () => void;
  onRunPrimary?: () => void;
  onOpenActions?: () => void;
}

const footerClass =
  "pointer-events-none absolute inset-x-0 bottom-0 z-20 flex h-[56px] items-end gap-2 px-3 pb-3 text-[13px] text-muted-foreground";
const kbdClass =
  "inline-flex h-[20px] min-w-[20px] items-center justify-center rounded-[5px] bg-foreground/[0.05] px-1 font-sans text-[11px] font-semibold leading-none text-muted-foreground dark:bg-white/[0.08]";
const glassSurfaceClass =
  "border border-white/60 bg-[color-mix(in_srgb,var(--c-elevated)_68%,transparent)] shadow-[0_4px_14px_rgba(var(--c-shadow),0.08),inset_0_1px_0_rgba(255,255,255,0.82)] backdrop-blur-2xl backdrop-saturate-150 dark:border-white/12 dark:bg-[color-mix(in_srgb,var(--c-elevated)_56%,transparent)] dark:shadow-[0_6px_18px_rgba(0,0,0,0.36),inset_0_1px_0_rgba(255,255,255,0.16)]";
const menuButtonClass =
  "pointer-events-auto inline-flex h-[34px] w-[34px] shrink-0 cursor-pointer items-center justify-center self-end rounded-full bg-[color-mix(in_srgb,var(--c-elevated)_76%,transparent)] text-foreground/80 shadow-[0_2px_10px_rgba(var(--c-shadow),0.08)] backdrop-blur-2xl backdrop-saturate-150 transition-colors hover:bg-accent/80 hover:text-foreground disabled:opacity-45 dark:bg-[color-mix(in_srgb,var(--c-elevated)_62%,transparent)]";
const leftPillClass =
  `pointer-events-none inline-flex h-[34px] min-w-0 max-w-full items-center gap-2 self-end overflow-hidden rounded-full px-3 text-[12px] text-muted-foreground ${glassSurfaceClass}`;
const statusPillClass =
  `pointer-events-none inline-flex h-[34px] min-w-0 max-w-[45%] items-center self-end overflow-hidden rounded-full px-3 text-[12px] text-muted-foreground ${glassSurfaceClass}`;
const pillClass =
  `pointer-events-auto ml-auto inline-flex h-[34px] shrink-0 items-center gap-0 self-end rounded-full px-1.5 text-[13px] text-muted-foreground ${glassSurfaceClass}`;

function MenuGlyph() {
  return (
    <svg width="19" height="19" viewBox="0 0 16 16" fill="none" aria-hidden="true">
      <path
        d="M2.75 5.75H13.25M2.75 10.25H9.5"
        stroke="currentColor"
        strokeWidth="1.75"
        strokeLinecap="round"
      />
    </svg>
  );
}

function ReturnGlyph() {
  return (
    <svg width="12" height="12" viewBox="0 0 12 12" fill="none" aria-hidden="true">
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
      className="inline-flex cursor-pointer items-center gap-1.5 rounded-full px-1.5 py-0.5 text-[13px] text-muted-foreground transition-colors hover:bg-accent/80 hover:text-foreground disabled:opacity-45"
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
  hidePrimary,
  leftContent,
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
        ? t("files.action.open")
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
              : mode === "store"
                ? t("store.install")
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
      ) : leftContent ? (
        <div className={leftPillClass}>{leftContent}</div>
      ) : null}
      {status ? (
        <div className={statusPillClass}>
          <span className="min-w-0 truncate" role="status">{status}</span>
        </div>
      ) : null}
      <span className={pillClass}>
        {hidePrimary ? null : (
          <button
            type="button"
            className={`inline-flex cursor-pointer items-center gap-1.5 rounded-full px-1.5 py-0.5 text-[13px] transition-colors hover:bg-accent/70 hover:text-foreground disabled:opacity-45 ${isRoot ? "font-medium text-foreground" : "text-muted-foreground"}`}
            onClick={onRunPrimary}
            disabled={!onRunPrimary}
          >
            <span className="max-w-[180px] truncate">{primaryLabel}</span>{" "}
            <kbd className={kbdClass}><ReturnGlyph /></kbd>
          </button>
        )}
        <ActionsButton
          modifier={modifier}
          label={t("actionPanel.aria")}
          onOpenActions={onOpenActions}
        />
      </span>
    </div>
  );
}
