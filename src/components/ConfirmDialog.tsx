import { useEffect } from "react";

import { useI18n } from "../i18n/i18n";
import type { ConfirmRequest } from "../types";
import { Button } from "./ui/button";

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
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/35 backdrop-blur-xs"
      role="dialog"
      aria-modal="true"
      aria-label={request.title}
    >
      <div className="w-[min(360px,calc(100%-32px))] rounded-panel border border-border-strong bg-background p-4 shadow-xl">
        <div className="text-[14px] font-semibold text-foreground">{request.title}</div>
        {request.message ? (
          <div className="mt-1.5 text-[12px] leading-relaxed text-muted-foreground">
            {request.message}
          </div>
        ) : null}
        <div className="mt-4 flex items-center justify-end gap-2">
          <Button
            type="button"
            variant="secondary"
            size="sm"
            onClick={() => onReply(false)}
          >
            {request.dismissTitle || t("common.cancel")}
          </Button>
          <Button
            type="button"
            variant={destructive ? "destructive" : "default"}
            size="sm"
            onClick={() => onReply(true)}
          >
            {request.primaryTitle || t("common.confirm")}
          </Button>
        </div>
      </div>
    </div>
  );
}
