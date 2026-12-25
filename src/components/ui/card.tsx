import * as React from "react";
import { cn } from "../../lib/utils.ts";

export function Card({
  className,
  ref,
  ...props
}: React.ComponentProps<"div">) {
  return (
    <div
      ref={ref}
      className={cn(
        "rounded-[11px] border border-border bg-elevated text-foreground",
        className,
      )}
      {...props}
    />
  );
}
