import { AlertTriangle, Check, Info, XCircle } from "lucide-react";
import type { Toast } from "../hooks/useLauncher";

interface ToastStackProps {
  toasts: Toast[];
  placement?: "above-footer" | "corner";
}

const iconClasses: Record<string, string> = {
  success: "text-success dark:text-emerald-400",
  warning: "text-warning dark:text-amber-300",
  error: "text-destructive",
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
    placement === "corner" ? "bottom-4" : "bottom-[56px]";
  return (
    <div
      className={`pointer-events-none absolute inset-x-4 ${positionClass} z-50 flex flex-col items-end gap-1.5`}
    >
      {toasts.map((toast) => {
        const hasMessage = Boolean(toast.message && toast.message !== toast.title);
        const isError = toast.style === "error";
        const isCard = isError || hasMessage;
        return (
          <div
            key={toast.id}
            role={isError ? "alert" : "status"}
            className={`inline-flex w-fit max-w-[min(100%,320px)] gap-2 border border-border-strong/75 bg-elevated/95 text-foreground shadow-[0_6px_20px_rgba(var(--c-shadow),0.09),0_1px_2px_rgba(var(--c-shadow),0.05),inset_0_1px_0_rgba(255,255,255,0.92)] backdrop-blur-xl backdrop-saturate-150 animate-[toast-in_180ms_cubic-bezier(0.22,1,0.36,1)] motion-reduce:animate-none dark:border-white/[0.14] dark:bg-elevated/95 dark:shadow-[0_10px_26px_rgba(0,0,0,0.45),inset_0_0.5px_0_rgba(255,255,255,0.14)] ${
              isCard
                ? "items-start rounded-[13px] py-2.5 pl-3 pr-3.5"
                : "min-h-8 items-center rounded-full py-1.5 pl-2.5 pr-3.5"
            }`}
          >
            <span
              className={`inline-flex shrink-0 items-center justify-center ${
                isCard ? "mt-0.5" : ""
              } ${iconClasses[toast.style] ?? iconClasses.info}`}
            >
              <ToastIcon style={toast.style} />
            </span>
            <span className="min-w-0">
              <span className={`block text-[12px] font-medium leading-snug ${isError ? "wrap-anywhere" : "truncate"}`}>
                {toast.title}
              </span>
              {hasMessage ? (
                <span className={`mt-0.5 block text-[11px] leading-snug text-muted-foreground ${isError ? "wrap-anywhere" : "truncate"}`}>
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
