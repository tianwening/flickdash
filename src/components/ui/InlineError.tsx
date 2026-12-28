import type { ReactNode } from "react";
import { AlertCircle } from "lucide-react";
import { cn } from "../../lib/utils";

export function InlineError({
  message,
  action,
  className,
}: {
  message: string;
  action?: ReactNode;
  className?: string;
}) {
  return (
    <div className={cn("flex items-start gap-3 rounded-control bg-destructive/10 px-3 py-2", className)}>
      <div role="alert" className="flex min-w-0 flex-1 items-start gap-2 text-[12px] leading-relaxed text-foreground">
        <AlertCircle size={15} className="mt-0.5 shrink-0 text-destructive" aria-hidden="true" />
        <span className="min-w-0 wrap-anywhere">{message}</span>
      </div>
      {action}
    </div>
  );
}
