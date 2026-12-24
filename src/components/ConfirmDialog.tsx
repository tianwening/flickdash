import { useEffect } from "react";
import { AlertTriangle } from "lucide-react";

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
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/40 p-4 backdrop-blur-xs"
      role="dialog"
      aria-modal="true"
      aria-label={request.title}
    >
      <div className="w-[min(380px,100%)] rounded-[14px] border border-border-strong bg-background/95 p-5 shadow-2xl backdrop-blur-md">
        <div className="flex items-start gap-3">
          {destructive ? (
            <span
              className="mt-0.5 inline-flex h-8 w-8 shrink-0 items-center justify-center rounded-lg bg-destructive/15 text-destructive"
              aria-hidden="true"
            >
              <AlertTriangle size={16} />
            </span>
          ) : null}
          <div className="min-w-0 flex-1">
            <div className="text-[14px] font-semibold tracking-tight text-foreground">
              {request.title}
            </div>
            {request.message ? (
              <div className="mt-1.5 text-[12.5px] leading-relaxed text-muted-foreground">
                {request.message}
              </div>
            ) : null}
          </div>
        </div>
        <div className="mt-5 flex items-center justify-end gap-2">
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
