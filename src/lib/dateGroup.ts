export type DateGroupKey = "today" | "yesterday" | "earlier";

/**
 * Classifies a Unix timestamp (seconds or milliseconds) into a semantic
 * calendar bucket relative to `nowMs`.
 */
export function dateGroupKey(
  timestamp: number | null | undefined,
  nowMs: number = Date.now(),
): DateGroupKey | null {
  if (typeof timestamp !== "number" || !Number.isFinite(timestamp) || timestamp <= 0) {
    return null;
  }
  const ms = timestamp < 1e12 ? timestamp * 1000 : timestamp;
  const now = new Date(nowMs);
  const startOfToday = new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime();
  if (ms >= startOfToday) return "today";
  const startOfYesterday = startOfToday - 24 * 60 * 60 * 1000;
  if (ms >= startOfYesterday) return "yesterday";
  return "earlier";
}
