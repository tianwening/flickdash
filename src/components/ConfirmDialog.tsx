import { useEffect } from "react";

import { useI18n } from "../i18n";
import type { ConfirmRequest } from "../types";

interface ConfirmDialogProps {
  request: ConfirmRequest | null;
  onReply: (confirmed: boolean) => void;
}

export function ConfirmDialog({ request, onReply }: ConfirmDialogProps) {
  const { t } = useI18n();
  useEffect(() => {
    if (!request) return;
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.preventDefault();
        event.stopPropagation();
        onReply(false);
      } else if (event.key === "Enter") {
        event.preventDefault();
        event.stopPropagation();
        onReply(true);
      }
    };
    window.addEventListener("keydown", onKeyDown, true);
    return () => window.removeEventListener("keydown", onKeyDown, true);
  }, [request, onReply]);

  if (!request) return null;
  const destructive = request.primaryStyle.toLowerCase() === "destructive";

  return (
    <div className="confirm-overlay" role="dialog" aria-modal="true" aria-label={request.title}>
      <div className="confirm-dialog">
        <div className="confirm-title">{request.title}</div>
        {request.message ? <div className="confirm-message">{request.message}</div> : null}
        <div className="confirm-actions">
          <button
            type="button"
            className="confirm-btn confirm-btn-dismiss"
            onClick={() => onReply(false)}
          >
            {request.dismissTitle || t("common.cancel")}
          </button>
          <button
            type="button"
            className={`confirm-btn ${destructive ? "confirm-btn-destructive" : "confirm-btn-primary"}`}
            onClick={() => onReply(true)}
          >
            {request.primaryTitle || t("common.confirm")}
          </button>
        </div>
      </div>
    </div>
  );
}
