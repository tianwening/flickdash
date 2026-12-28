import { useCallback, useEffect, useId, useLayoutEffect, useRef } from "react";
import { AlertTriangle } from "lucide-react";

import { useI18n } from "../i18n/i18n";
import {
  confirmDialogKeyAction,
  otherConfirmFocus,
  type ConfirmFocus,
} from "../lib/confirmDialogKeys";
import type { ConfirmRequest } from "../types";
import { Button } from "./ui/button";

interface ConfirmDialogProps {
  request: ConfirmRequest | null;
  onReply: (confirmed: boolean) => void;
}

export function ConfirmDialog({ request, onReply }: ConfirmDialogProps) {
  const { t } = useI18n();
  const titleId = useId();
  const messageId = useId();
  const dialogRef = useRef<HTMLDivElement | null>(null);
  const dismissRef = useRef<HTMLButtonElement | null>(null);
  const primaryRef = useRef<HTMLButtonElement | null>(null);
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

  const focusedControl = useCallback((): ConfirmFocus | null => {
    const active = document.activeElement;
    if (active === dismissRef.current) return "dismiss";
    if (active === primaryRef.current) return "primary";
    return null;
  }, []);

  const focusControl = useCallback((focus: ConfirmFocus) => {
    if (focus === "dismiss") dismissRef.current?.focus();
    else primaryRef.current?.focus();
  }, []);

  // The safe choice takes the focus: a stray Enter cancels instead of
  // confirming a destructive action. The user has to move to the primary
  // button explicitly.
  useLayoutEffect(() => {
    if (!request) return;
    const previous =
      document.activeElement instanceof HTMLElement ? document.activeElement : null;
    dismissRef.current?.focus();
    return () => {
      if (previous?.isConnected) {
        window.requestAnimationFrame(() => {
          const anotherDialog = document.querySelector('[role="dialog"][aria-modal="true"]');
          if (!anotherDialog && previous.isConnected) previous.focus();
        });
      }
    };
  }, [request]);

  useEffect(() => {
    if (!request) return;
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.isComposing || event.keyCode === 229) return;
      if (
        event.repeat &&
        event.key !== "Tab" &&
        event.key !== "ArrowLeft" &&
        event.key !== "ArrowRight"
      ) {
        return;
      }
      const activeInside =
        document.activeElement instanceof HTMLElement &&
        dialogRef.current?.contains(document.activeElement);
      const action = confirmDialogKeyAction({
        key: event.key,
        active: activeInside ? focusedControl() : null,
        shiftKey: event.shiftKey,
        modifierKey: event.metaKey || event.ctrlKey || event.altKey,
      });
      if (!action) return;
      event.preventDefault();
      event.stopPropagation();
      if (action === "cancel") answer(false);
      else if (action === "confirm") answer(true);
      else if (action === "focus-dismiss") focusControl("dismiss");
      else if (action === "next" || action === "previous") {
        focusControl(otherConfirmFocus(focusedControl() ?? "dismiss"));
      }
    };
    window.addEventListener("keydown", onKeyDown, true);
    return () => window.removeEventListener("keydown", onKeyDown, true);
  }, [answer, focusControl, focusedControl, request]);

  if (!request) return null;
  const destructive = request.primaryStyle.toLowerCase() === "destructive";

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/40 p-4 backdrop-blur-xs"
      role="dialog"
      aria-modal="true"
      aria-labelledby={titleId}
      aria-describedby={request.message ? messageId : undefined}
    >
      <div
        ref={dialogRef}
        className="w-[min(400px,100%)] rounded-[16px] border border-border-strong bg-[var(--c-elevated)] p-5 shadow-2xl"
      >
        <div className="flex items-start gap-3">
          {destructive ? (
            <span
              className="mt-0.5 inline-flex h-9 w-9 shrink-0 items-center justify-center rounded-[10px] bg-warning/15 text-warning"
              aria-hidden="true"
            >
              <AlertTriangle size={18} strokeWidth={2} />
            </span>
          ) : null}
          <div className="min-w-0 flex-1">
            <div
              id={titleId}
              className="text-[15px] font-semibold leading-5 tracking-[-0.01em] text-foreground"
            >
              {request.title}
            </div>
            {request.message ? (
              <div
                id={messageId}
                className="mt-2 whitespace-pre-line text-[13px] leading-[1.55] text-muted-foreground"
              >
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
            ref={primaryRef}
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
