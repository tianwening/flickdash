import type { ReactNode } from "react";

export interface SettingsColumn {
  /** Stable identifier, also used as the React key of the column. */
  id: string;
  /** The header label. */
  label: string;
  /** How much of the row the column takes. */
  grow?: number;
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
    <div className="settings-table" role="table" aria-label={ariaLabel}>
      <div className="settings-table-head" role="row">
        {columns.map((column) => (
          <span
            key={column.id}
            className="settings-table-head-cell"
            role="columnheader"
            style={column.grow ? { flexGrow: column.grow } : undefined}
          >
            {column.label}
          </span>
        ))}
      </div>
      <div className="settings-table-body" role="rowgroup">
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
    <div className="settings-table-row" role="row">
      {columns.map((column, index) => (
        <span
          key={column.id}
          className="settings-table-cell"
          role="cell"
          style={column.grow ? { flexGrow: column.grow } : undefined}
        >
          {children[index]}
        </span>
      ))}
    </div>
  );
}
