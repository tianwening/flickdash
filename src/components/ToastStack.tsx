import type { Toast } from "../hooks/useLauncher";

interface ToastStackProps {
  toasts: Toast[];
}

const styleClasses: Record<Toast["style"], string> = {
  error: "border-destructive",
  success: "border-success",
  warning: "border-warning",
  info: "border-border",
};

/** The messages that are shown above the footer. */
export function ToastStack({ toasts }: ToastStackProps) {
  return (
    <div className="pointer-events-none absolute right-4 bottom-11 flex flex-col gap-2">
      {toasts.map((toast) => (
        <div
          key={toast.id}
          className={`min-w-[230px] max-w-[340px] rounded-control border bg-elevated px-3 py-2.5 shadow-lg ${styleClasses[toast.style] ?? "border-border"}`}
        >
          <div className="font-semibold text-foreground">{toast.title}</div>
          {toast.message ? (
            <div className="mt-0.5 break-words text-[12px] text-muted-foreground">
              {toast.message}
            </div>
          ) : null}
        </div>
      ))}
    </div>
  );
}
