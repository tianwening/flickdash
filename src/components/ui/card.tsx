import * as React from "react";
import { cn } from "../../lib/utils.ts";

export const Card = React.forwardRef<
  HTMLDivElement,
  React.HTMLAttributes<HTMLDivElement>
>(({ className, ...props }, ref) => (
  <div
    ref={ref}
    className={cn(
      "rounded-[11px] border border-border bg-elevated text-foreground",
      className,
    )}
    {...props}
  />
));
Card.displayName = "Card";
