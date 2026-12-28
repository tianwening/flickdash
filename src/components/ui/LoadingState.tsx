import { useEffect, useState } from "react";
import { useI18n } from "../../i18n/i18n";
import { cn } from "../../lib/utils.ts";

export interface LoadingStateProps {
  /** Accessible status for dots-only loading. Defaults to `common.loading`. */
  label?: string;
  /** Visible status for a wait that benefits from a specific explanation. */
  detail?: string;
  /**
   * - `panel`: centered layout for empty initial loads.
   * - `inline`: compact horizontal layout for background refreshes alongside existing content.
   */
  variant?: "panel" | "inline";
  /** Delay before becoming visible so fast local loads do not flicker. Defaults to 150ms. */
  delayMs?: number;
  /** Reserve the floating footer height when centering in a split-view body. */
  reserveFooter?: boolean;
  className?: string;
}

const DOT_PHASES = ["[--loading-delay:0ms]", "[--loading-delay:220ms]", "[--loading-delay:440ms]"] as const;

function LoadingDots({ compact = false }: { compact?: boolean }) {
  return (
    <span
      className={cn(
        "inline-flex items-end",
        compact ? "h-3 gap-1.5 [--loading-lift:-4px]" : "h-5 gap-2 [--loading-lift:-7px]",
      )}
      aria-hidden="true"
    >
      {DOT_PHASES.map((phase) => (
        <span
          key={phase}
          className={cn(
            "rounded-full bg-muted-foreground opacity-65 motion-safe:animate-loading-wave",
            compact ? "size-[7px]" : "size-2.5",
            phase,
          )}
        />
      ))}
    </span>
  );
}

export function LoadingState({
  label,
  detail,
  variant = "panel",
  delayMs = 150,
  reserveFooter = false,
  className,
}: LoadingStateProps) {
  const { t } = useI18n();
  const [elapsed, setElapsed] = useState(delayMs <= 0);

  useEffect(() => {
    if (delayMs <= 0) return;
    const timer = window.setTimeout(() => {
      setElapsed(true);
    }, delayMs);
    return () => {
      window.clearTimeout(timer);
    };
  }, [delayMs]);

  const visible = delayMs <= 0 || elapsed;
  if (!visible) return null;

  const compact = variant === "inline";

  return (
    <div
      role="status"
      aria-live="polite"
      aria-busy="true"
      className={cn(
        compact
          ? "inline-flex items-center gap-2 text-[11.5px] text-muted-foreground"
          : "flex flex-1 flex-col items-center justify-center gap-2.5 px-5 text-center text-[13px] text-muted-foreground",
        !compact && (reserveFooter ? "pt-12 pb-[104px]" : "py-12"),
        className,
      )}
    >
      <LoadingDots compact={compact} />
      <span className={detail ? undefined : "sr-only"}>
        {detail ?? label ?? t("common.loading")}
      </span>
    </div>
  );
}
