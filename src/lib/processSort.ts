import type { ProcessRow } from "../ipc";

export type ProcessSort = "cpu" | "memory";

/** A row of the kill page: one application with all its processes, or one system process. */
export interface ProcessGroup {
  /** Stable id across refreshes: the app bundle path, or `pid:<pid>`. */
  id: string;
  name: string;
  iconPath: string | null;
  count: number;
  cpuValue: number;
  cpuPercent: string;
  memoryKb: number;
  memory: string;
  pids: number[];
  /** Parallel to `pids`; absent on legacy fixtures and treated as unknown identity. */
  startTimes?: Array<number | null>;
}

function cpuOf(row: ProcessRow): number {
  if (Number.isFinite(row.cpuValue)) return row.cpuValue;
  const parsed = Number.parseFloat(row.cpuPercent);
  return Number.isFinite(parsed) ? parsed : 0;
}

function memoryOf(row: ProcessRow): number {
  return Number.isFinite(row.memoryKb) ? row.memoryKb : 0;
}

export function formatProcessCpu(value: number): string {
  const safe = Number.isFinite(value) && value > 0 ? value : 0;
  return `${safe.toFixed(1)}%`;
}

export function formatProcessMemory(kb: number): string {
  const safe = Number.isFinite(kb) && kb > 0 ? kb : 0;
  if (safe >= 1024 * 1024) return `${(safe / (1024 * 1024)).toFixed(1)} GB`;
  if (safe >= 1024) return `${Math.round(safe / 1024)} MB`;
  return `${safe} KB`;
}

/** Application name from a bundle or executable path. */
export function appDisplayName(iconPath: string): string {
  const trimmed = iconPath.trim();
  const base = trimmed.split(/[\\/]/).pop() ?? trimmed;
  return base.replace(/\.(app|exe)$/i, "") || base;
}

export function processMatchesQuery(row: ProcessRow, needle: string): boolean {
  if (!needle) return true;
  return (
    row.name.toLowerCase().includes(needle) ||
    String(row.pid).includes(needle) ||
    (row.iconPath ? appDisplayName(row.iconPath).toLowerCase().includes(needle) : false)
  );
}

function groupOf(rows: readonly ProcessRow[], id: string, name: string, iconPath: string | null): ProcessGroup {
  const cpuValue = rows.reduce((sum, row) => sum + cpuOf(row), 0);
  const memoryKb = rows.reduce((sum, row) => sum + memoryOf(row), 0);
  return {
    id,
    name,
    iconPath,
    count: rows.length,
    cpuValue,
    cpuPercent: formatProcessCpu(cpuValue),
    memoryKb,
    memory: formatProcessMemory(memoryKb),
    pids: rows.map((row) => row.pid),
    startTimes: rows.map((row) => row.startTime ?? null),
  };
}

/**
 * Folds the processes of one application bundle into one row with summed CPU
 * and memory, the way the kill page presents running apps. Processes without
 * an application bundle stay on their own row.
 */
export function groupProcesses(rows: readonly ProcessRow[]): ProcessGroup[] {
  const grouped = new Map<string, { rows: ProcessRow[]; name: string; iconPath: string | null }>();
  const order: string[] = [];
  for (const row of rows) {
    const iconPath = row.iconPath?.trim() || null;
    const id = iconPath ? `app:${iconPath}` : `pid:${row.pid}`;
    const existing = grouped.get(id);
    if (existing) {
      existing.rows.push(row);
      continue;
    }
    grouped.set(id, {
      rows: [row],
      name: iconPath ? appDisplayName(iconPath) : row.name,
      iconPath,
    });
    order.push(id);
  }
  return order.map((id) => {
    const entry = grouped.get(id)!;
    return groupOf(entry.rows, id, entry.name, entry.iconPath);
  });
}

/** Wraps a single process as a group, for actions on a plain process row. */
export function processGroupOf(row: ProcessRow): ProcessGroup {
  const iconPath = row.iconPath?.trim() || null;
  return groupOf([row], `pid:${row.pid}`, row.name, iconPath);
}

/** What identifies a set of processes: the pids and the start time of each. */
export interface ProcessIdentity {
  pids: readonly number[];
  startTimes?: ReadonlyArray<number | null>;
}

/**
 * True when both describe exactly the same processes. The start time keeps a
 * recycled pid from being taken for the process the user pointed at.
 */
export function sameProcessIdentity(a: ProcessIdentity, b: ProcessIdentity): boolean {
  if (a.pids.length === 0 || a.pids.length !== b.pids.length) return false;
  return a.pids.every(
    (pid, index) =>
      b.pids[index] === pid && (a.startTimes?.[index] ?? null) === (b.startTimes?.[index] ?? null),
  );
}

/**
 * The group that still holds the very processes that were chosen, or null
 * when the list no longer contains them.
 */
export function findLiveProcessGroup(
  groups: readonly ProcessGroup[],
  identity: ProcessIdentity,
): ProcessGroup | null {
  return groups.find((group) => sameProcessIdentity(identity, group)) ?? null;
}

/**
 * Orders process groups for the kill page: the chosen metric first, the other
 * metric as a tie breaker, then the name and id so rows stay stable when the
 * machine reports equal readings.
 */
export function sortProcessGroups(groups: readonly ProcessGroup[], sort: ProcessSort): ProcessGroup[] {
  const primary = sort === "cpu" ? (group: ProcessGroup) => group.cpuValue : (group: ProcessGroup) => group.memoryKb;
  const secondary = sort === "cpu" ? (group: ProcessGroup) => group.memoryKb : (group: ProcessGroup) => group.cpuValue;
  return [...groups].sort((a, b) => {
    const first = primary(b) - primary(a);
    if (first !== 0) return first;
    const second = secondary(b) - secondary(a);
    if (second !== 0) return second;
    return a.name.localeCompare(b.name) || a.id.localeCompare(b.id);
  });
}
