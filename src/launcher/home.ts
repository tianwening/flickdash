import type { ViewContract } from "../interaction/contract";
import type { ActionItem } from "../components/ActionPanel";
import type { t } from "../i18n/i18n";
import type { SearchResult } from "../types";
import type { VirtualRow } from "../hooks/useVirtualRows";
import type { FileRow } from "../lib/fileSearchLogic";

export function fileResults(rows: FileRow[], preview: boolean): SearchResult[] {
  const files = preview ? rows.slice(0, 8) : rows;
  return files.map((row) => ({
    id: `file:${row.path}`,
    kind: "file",
    title: row.name,
    subtitle: row.subtitle || row.path,
    positions: [],
  }));
}

/** Reorder only the displayed slots. Hidden or temporarily unavailable favorites stay put. */
export function reorderVisible(all: string[], next: string[]): string[] {
  const visible = new Set(next);
  let i = 0;
  const ordered = all.map((id) => (visible.has(id) ? next[i++] : id));
  return i === next.length && i === visible.size ? ordered : all;
}

type Group =
  "favorites" | "suggestions" | "results" | "files" | "fallback" | "calculator" | "history";
type HomeRow = VirtualRow & ({ group: Group } | { index: number; history: boolean });

export function homeRows(results: SearchResult[], empty: boolean) {
  const rows: HomeRow[] = [];
  const byId = new Map<string, number>();
  const favoriteIds: string[] = [];
  const calculator = results[0]?.kind === "calculator";
  const fallback = results.length > 0 && results.every((row) => row.id.startsWith("fallback:"));
  const files = results.some((row) => row.kind === "file");
  let previous: Group | undefined;
  results.forEach((row, index) => {
    const history = row.id.startsWith("calc-history:");
    const group: Group =
      empty && row.favorite
        ? "favorites"
        : empty && row.suggested
          ? "suggestions"
          : fallback
            ? "fallback"
            : history
              ? "history"
              : calculator && index === 0
                ? "calculator"
                : row.kind === "file"
                  ? "files"
                  : "results";
    if (group === "favorites") favoriteIds.push(row.id);
    if (group !== previous && (group !== "results" || previous || files)) {
      rows.push({
        group,
        key: `heading:${group}:${previous ?? "first"}`,
        estimate: group === "history" ? 36 : index ? 26 : 22,
      });
    }
    previous = group;
    byId.set(row.id, rows.length);
    rows.push({
      index,
      key: row.id,
      history,
      estimate: group === "calculator" ? 120 : history ? 36 : 38,
    });
  });
  return { rows, byId, favoriteIds };
}

interface HomeContext {
  t: typeof t;
  target: SearchResult | null;
  title?: string;
  actions: ActionItem[];
  run: () => Promise<void>;
}

function primary({ target, title, actions, run }: HomeContext): ActionItem | null {
  const first = actions[0];
  if (!target || !title || first?.section !== "primary") return null;
  return {
    ...first,
    title,
    onSelect: () => {
      void run();
    },
  };
}

export const homeView = {
  id: "root",
  title: ({ t }: Pick<HomeContext, "t">) => t("search.ariaLabel"),
  primary,
  actions: (context: HomeContext) => {
    const action = primary(context);
    return action ? [action, ...context.actions.slice(1)] : context.actions;
  },
} satisfies ViewContract<HomeContext>;
