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
    <header className="settings-page-header">
      <div className="settings-page-header-text">
        <h2>{title}</h2>
        {description ? <p className="settings-page-header-desc">{description}</p> : null}
      </div>
      {actions ? <div className="settings-page-header-actions">{actions}</div> : null}
    </header>
  );
}
