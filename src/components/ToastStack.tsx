import type { Toast } from "../hooks/useLauncher";

interface ToastStackProps {
  toasts: Toast[];
}

/** The messages that are shown above the footer. */
export function ToastStack({ toasts }: ToastStackProps) {
  return (
    <div className="toasts">
      {toasts.map((toast) => (
        <div key={toast.id} className={`toast toast-${toast.style}`}>
          <div className="toast-title">{toast.title}</div>
          {toast.message ? <div className="toast-message">{toast.message}</div> : null}
        </div>
      ))}
    </div>
  );
}
