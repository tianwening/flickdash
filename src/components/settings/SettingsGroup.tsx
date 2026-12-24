import type { ReactNode } from "react";

interface SettingsGroupProps {
  title: string;
  actions?: ReactNode;
  children: ReactNode;
}

export function SettingsGroup({ title, actions, children }: SettingsGroupProps) {
  return (
    <section className="space-y-2">
      <div className="flex items-center justify-between gap-2 px-0.5">
        <h2 className="text-[11px] font-semibold tracking-[0.06em] uppercase text-faint-foreground">
          {title}
        </h2>
        {actions ? <div className="flex items-center gap-1.5">{actions}</div> : null}
      </div>
      <div className="divide-y divide-border overflow-hidden rounded-[11px] border border-border bg-elevated">
        {children}
      </div>
    </section>
  );
}

interface SettingsRowProps {
  title: string;
  description?: string;
  children: ReactNode;
}

export function SettingsRow({ title, description, children }: SettingsRowProps) {
  return (
    <div className="flex min-h-[54px] items-center justify-between gap-4 px-3.5 py-2.5">
      <div className="min-w-0 flex-1">
        <div className="text-[13px] font-medium text-foreground">{title}</div>
        {description ? (
          <div className="mt-0.5 text-[11.5px] leading-snug text-faint-foreground">
            {description}
          </div>
        ) : null}
      </div>
      <div className="flex shrink-0 items-center gap-2">{children}</div>
    </div>
  );
}
