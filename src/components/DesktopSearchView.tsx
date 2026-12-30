import { useMemo, type RefObject } from "react";
import { useVirtualRows } from "../hooks/useVirtualRows";
import { useI18n } from "../i18n/i18n";
import { DESKTOP_SEARCH_VIEWS, type DesktopEntry, type DesktopSearchMode } from "../launcher/desktopSearch";
import { formatDisplayPath } from "../lib/fileSearchLogic";
import { BuiltinIcon, builtinIconName } from "./icons/BuiltinIcons";
import { EmptyState } from "./ui/EmptyState";
import { LoadingState } from "./ui/LoadingState";

interface DesktopSearchViewProps {
  mode: DesktopSearchMode;
  query: string;
  rows: readonly DesktopEntry[];
  selected: number;
  navigation: number;
  viewport: RefObject<HTMLElement | null>;
  loading: boolean;
  composing: boolean;
  error: string | null;
  onSelect: (id: string) => void;
  onRun: (id: string) => void;
}

export function DesktopSearchView({
  mode, query, rows, selected, navigation, viewport, loading, composing, error, onSelect, onRun,
}: DesktopSearchViewProps) {
  const { locale, t } = useI18n();
  const config = DESKTOP_SEARCH_VIEWS[mode];
  const artwork = builtinIconName(config.title);
  const virtualRows = useMemo(() => rows.map((row) => ({ key: row.id, estimate: 38 })), [rows]);
  const { visible, height, start } = useVirtualRows({
    rows: virtualRows,
    viewport,
    retain: selected >= 0 ? [selected] : [],
    active: selected,
    navigation,
    resetKey: query,
    locale,
    initialHeight: 400,
    gap: 1,
    start: 4,
    footer: 56,
  });

  const noContentQuery = mode === "file-contents" && query.trim() === "";
  if (mode === "file-contents" && composing) return null;
  if (loading && !noContentQuery) return <LoadingState />;
  const hint = mode === "file-contents" ? t("desktop.contents.hint")
    : mode === "screenshots" ? t("desktop.screenshots.hint")
    : mode === "workspaces" && !query ? t("desktop.workspaces.emptyHint")
    : undefined;
  if (error || rows.length === 0) {
    return (
      <EmptyState
        title={error ?? t(noContentQuery ? "desktop.contents.start" : config.empty)}
        hint={hint}
      />
    );
  }

  return (
    <div
      id="desktop-search-results"
      role="listbox"
      aria-label={t(config.title)}
      className="relative shrink-0 [contain:layout_style] [overflow-anchor:none]"
      style={{ height }}
    >
      {visible.map((item) => {
        const row = rows[item.index];
        const active = item.index === selected;
        const screen = row.kind === "window" && row.screenIndex !== null
          ? row.screenPrimary
            ? t("desktop.windows.filterScreenPrimary")
            : t("desktop.windows.filterScreen", { index: row.screenIndex })
          : null;
        const detail = row.kind === "window"
          ? screen
            ? `${row.appName} · ${screen}`
            : row.appName
          : row.kind === "workspace" ? t("desktop.workspaces.windowCount", { count: row.windowCount })
          : row.matchText || formatDisplayPath(row.path);
        return (
          <div
            id={`desktop-search-row-${item.index}`}
            key={row.id}
            role="option"
            aria-selected={active}
            aria-posinset={item.index + 1}
            aria-setsize={rows.length}
            className={`row absolute top-0 left-0 w-full${active ? " selected" : ""}`}
            style={{ transform: `translate3d(0, ${item.start - start}px, 0)` }}
            onMouseMove={() => { if (!active) onSelect(row.id); }}
            onClick={() => onRun(row.id)}
          >
            <BuiltinIcon name={artwork} size={20} className="shrink-0" />
            <div className="row-main">
              <span className="row-title shrink-0 max-w-[55%]">{row.title}</span>
              <span className="row-subtitle flex-1">{detail}</span>
            </div>
            {row.kind === "window" && row.minimized ? (
              <span className="shrink-0 text-[11px] text-muted-foreground">{t("desktop.windows.minimized")}</span>
            ) : null}
          </div>
        );
      })}
    </div>
  );
}
