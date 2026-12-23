import type { ReactNode } from "react";

export interface SettingsColumn {
  /** Stable identifier, also used as the React key of the column. */
  id: string;
  /** The header label. */
  label: string;
  /** How much of the row the column takes. */
  grow?: number;
  /** Optional fixed width (e.g. px number or CSS width string) for non-growing columns. */
  width?: number | string;
  /** Prevent content truncation (useful for action buttons or inline inputs). */
  noTruncate?: boolean;
}

interface SettingsTableProps {
  columns: SettingsColumn[];
  children: ReactNode;
  /** Accessible name of the table. */
  ariaLabel?: string;
}

/**
 * A table with a fixed header row, the layout Raycast uses for the list
 * pages of its settings: the columns are named once at the top and every
 * row keeps the same alignment.
 */
export function SettingsTable({ columns, children, ariaLabel }: SettingsTableProps) {
  return (
    <div
      className="overflow-hidden rounded-control border border-border bg-background/70"
      role="table"
      aria-label={ariaLabel}
    >
      <div
        className="flex items-center gap-3 border-b border-border bg-sunken/70 px-3 py-1.5 text-[11px] font-medium text-muted-foreground"
        role="row"
      >
        {columns.map((column) => (
          <span
            key={column.id}
            className={column.grow ? "min-w-0" : "shrink-0 whitespace-nowrap"}
            role="columnheader"
            style={
              column.grow
                ? { flexGrow: column.grow, flexBasis: 0 }
                : column.width !== undefined
                  ? { width: column.width, flexShrink: 0 }
                  : undefined
            }
          >
            {column.label}
          </span>
        ))}
      </div>
      <div className="divide-y divide-border" role="rowgroup">
        {children}
      </div>
    </div>
  );
}

interface SettingsTableRowProps {
  columns: SettingsColumn[];
  children: ReactNode[];
}

/**
 * One row of a `SettingsTable`. The cells are matched to the columns by
 * their position, so the order of the children has to follow the order of
 * the columns.
 */
export function SettingsTableRow({ columns, children }: SettingsTableRowProps) {
  return (
    <div
      className="flex items-center gap-3 px-3 py-2 text-[13px] transition-colors hover:bg-elevated/60"
      role="row"
    >
      {columns.map((column, index) => (
        <span
          key={column.id}
          className={
            column.grow
              ? column.noTruncate
                ? "min-w-0"
                : "min-w-0 truncate"
              : column.noTruncate
                ? "shrink-0 whitespace-nowrap"
                : "shrink-0"
          }
          role="cell"
          style={
            column.grow
              ? { flexGrow: column.grow, flexBasis: 0 }
              : column.width !== undefined
                ? { width: column.width, flexShrink: 0 }
                : undefined
          }
        >
          {children[index]}
        </span>
      ))}
    </div>
  );
}
