import type { ReactNode } from "react";

interface SettingsPageHeaderProps {
  title: string;
  description?: string;
  /** Buttons that sit on the right side, like the "add" button of Raycast. */
  actions?: ReactNode;
}

/**
 * The header of a settings page: the title on the left and the actions of
 * the page on the right.
 */
export function SettingsPageHeader({ title, description, actions }: SettingsPageHeaderProps) {
  return (
    <header className="mb-3 flex items-start justify-between gap-3">
      <div className="min-w-0">
        <h2 className="text-[15px] font-semibold tracking-tight text-foreground">{title}</h2>
        {description ? (
          <p className="mt-0.5 text-[12px] text-muted-foreground">{description}</p>
        ) : null}
      </div>
      {actions ? <div className="flex shrink-0 items-center gap-1.5">{actions}</div> : null}
    </header>
  );
}
