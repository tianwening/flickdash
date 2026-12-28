import { useCallback, useEffect, useRef } from "react";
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
  const dismissRef = useRef<HTMLButtonElement | null>(null);
  // One request is answered at most once, however fast the keys or the
  // clicks arrive: a double Enter or a second click must not run `onConfirm`
  // twice.
  const answeredRef = useRef<ConfirmRequest | null>(null);
  const answer = useCallback(
    (confirmed: boolean) => {
      if (!request || answeredRef.current === request) return;
      answeredRef.current = request;
      onReply(confirmed);
    },
    [onReply, request],
  );

  // The safe choice takes the focus: a stray Enter cancels instead of
  // confirming a destructive action. The user has to move to the primary
  // button explicitly.
  useEffect(() => {
    if (!request) return;
    const timer = window.setTimeout(() => dismissRef.current?.focus(), 0);
    return () => window.clearTimeout(timer);
  }, [request]);

  useEffect(() => {
    if (!request) return;
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.preventDefault();
        event.stopPropagation();
        if (event.repeat) return;
        answer(false);
        return;
      }
      if (event.key === "Enter" && !event.repeat) {
        // Buttons handle Enter themselves when they hold the focus. Anywhere
        // else Enter must not reach the panel underneath or confirm by
        // accident.
        event.stopPropagation();
        const active = typeof document === "undefined" ? null : document.activeElement;
        const onDialogButton =
          active instanceof HTMLElement &&
          active.tagName === "BUTTON" &&
          active.closest('[role="dialog"]') !== null;
        if (!onDialogButton) event.preventDefault();
      }
    };
    window.addEventListener("keydown", onKeyDown, true);
    return () => window.removeEventListener("keydown", onKeyDown, true);
  }, [answer, request]);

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
            ref={dismissRef}
            type="button"
            variant="secondary"
            size="sm"
            onClick={() => answer(false)}
          >
            {request.dismissTitle || t("common.cancel")}
          </Button>
          <Button
            type="button"
            variant={destructive ? "destructive" : "default"}
            size="sm"
            onClick={() => answer(true)}
          >
            {request.primaryTitle || t("common.confirm")}
          </Button>
        </div>
      </div>
    </div>
  );
}
