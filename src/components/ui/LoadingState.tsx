import { useEffect, useState } from "react";
import { useI18n } from "../../i18n/i18n";
import { cn } from "../../lib/utils.ts";

export interface LoadingStateProps {
  /** Status text displayed with the breathing dots. Defaults to `common.loading`. */
  label?: string;
  /** Optional secondary hint shown below the label (`panel`) or after a dot (`inline`). */
  hint?: string;
  /**
   * - `panel`: centered layout for empty initial loads.
   * - `inline`: compact horizontal layout for background refreshes alongside existing content.
   */
  variant?: "panel" | "inline";
  /** Delay before becoming visible so fast local loads do not flicker. Defaults to 150ms. */
  delayMs?: number;
  className?: string;
}

const DOT_DELAYS_MS = [0, 120, 240] as const;

export function LoadingState({
  label,
  hint,
  variant = "panel",
  delayMs = 150,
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

  const text = label ?? t("common.loading");

  if (variant === "inline") {
    return (
      <div
        role="status"
        aria-live="polite"
        aria-busy="true"
        className={cn(
          "inline-flex items-center gap-2 text-[11.5px] text-muted-foreground",
          className,
        )}
      >
        <span className="inline-flex items-center gap-1.5" aria-hidden="true">
          {DOT_DELAYS_MS.map((delay) => (
            <span
              key={delay}
              className="loading-dot"
              style={{ animationDelay: `${delay}ms` }}
            />
          ))}
        </span>
        <span className="font-medium text-foreground/85">{text}</span>
        {hint ? <span className="text-faint-foreground">· {hint}</span> : null}
      </div>
    );
  }

  return (
    <div
      role="status"
      aria-live="polite"
      aria-busy="true"
      className={cn(
        "flex flex-1 flex-col items-center justify-center gap-2.5 px-5 py-12 text-center",
        className,
      )}
    >
      <span className="inline-flex items-center gap-1.5" aria-hidden="true">
        {DOT_DELAYS_MS.map((delay) => (
          <span
            key={delay}
            className="loading-dot"
            style={{ animationDelay: `${delay}ms` }}
          />
        ))}
      </span>
      <div className="flex flex-col items-center gap-1">
        <span className="text-[13px] font-medium text-muted-foreground">{text}</span>
        {hint ? <span className="text-[12px] text-faint-foreground">{hint}</span> : null}
      </div>
    </div>
  );
}
