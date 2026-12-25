import { AlertTriangle, Check, Info, XCircle } from "lucide-react";
import type { Toast } from "../hooks/useLauncher";

interface ToastStackProps {
  toasts: Toast[];
  placement?: "above-footer" | "corner";
}

const iconClasses: Record<string, string> = {
  success: "text-success dark:text-emerald-400",
  warning: "text-warning dark:text-amber-300",
  error: "text-destructive dark:text-rose-400",
  info: "text-primary dark:text-sky-400",
};

function ToastIcon({ style }: { style: Toast["style"] }) {
  if (style === "success") {
    return <Check size={13.5} strokeWidth={2.8} aria-hidden="true" />;
  }
  if (style === "warning") {
    return <AlertTriangle size={13.5} strokeWidth={2.3} aria-hidden="true" />;
  }
  if (style === "error") {
    return <XCircle size={13.5} strokeWidth={2.4} aria-hidden="true" />;
  }
  return <Info size={13.5} strokeWidth={2.4} aria-hidden="true" />;
}

/** Floating frosted-glass notifications adapting naturally to light and dark themes. */
export function ToastStack({ toasts, placement = "above-footer" }: ToastStackProps) {
  if (toasts.length === 0) return null;
  const positionClass =
    placement === "corner" ? "right-4 bottom-4" : "right-4 bottom-[50px]";
  return (
    <div
      className={`pointer-events-none absolute ${positionClass} z-50 flex flex-col items-end gap-1.5`}
    >
      {toasts.map((toast) => {
        const hasMessage = Boolean(toast.message && toast.message !== toast.title);
        return (
          <div
            key={toast.id}
            role="status"
            aria-live="polite"
            className={`inline-flex w-fit max-w-[320px] gap-2 border border-border-strong/75 bg-elevated/88 text-foreground shadow-[0_6px_20px_rgba(var(--c-shadow),0.09),0_1px_2px_rgba(var(--c-shadow),0.05),inset_0_1px_0_rgba(255,255,255,0.92)] backdrop-blur-xl backdrop-saturate-150 animate-[toast-in_180ms_cubic-bezier(0.22,1,0.36,1)] motion-reduce:animate-none dark:border-white/[0.14] dark:bg-accent/[0.92] dark:text-foreground dark:shadow-[0_10px_26px_rgba(0,0,0,0.45),inset_0_0.5px_0_rgba(255,255,255,0.14)] ${
              hasMessage
                ? "items-start rounded-[13px] py-2 pl-2.5 pr-3.5"
                : "min-h-8 items-center rounded-full py-1.5 pl-2.5 pr-3.5"
            }`}
          >
            <span
              className={`inline-flex shrink-0 items-center justify-center ${
                hasMessage ? "mt-0.5" : ""
              } ${iconClasses[toast.style] ?? iconClasses.info}`}
            >
              <ToastIcon style={toast.style} />
            </span>
            <span className="min-w-0">
              <span className="block truncate text-[12px] font-medium leading-tight tracking-[-0.005em]">
                {toast.title}
              </span>
              {hasMessage ? (
                <span className="mt-0.5 block truncate text-[11px] font-normal leading-tight text-muted-foreground">
                  {toast.message}
                </span>
              ) : null}
            </span>
          </div>
        );
      })}
    </div>
  );
}
