import * as React from "react";
import { cn } from "../../lib/utils.ts";

export const Card = React.forwardRef<
  HTMLDivElement,
  React.HTMLAttributes<HTMLDivElement>
>(({ className, ...props }, ref) => (
  <div
    ref={ref}
    className={cn(
      "rounded-panel border border-border bg-elevated/60 text-foreground shadow-sm",
      className,
    )}
    {...props}
  />
));
Card.displayName = "Card";
