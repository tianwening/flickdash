import type { DragEvent } from "react";
import { ArrowUpRight, Blocks, Calculator, FileText, GripVertical, Scissors } from "lucide-react";
import { normalizeHost } from "../lib/favicon";
import { useFavicon } from "../hooks/useFavicon";
import { t, translateText } from "../i18n/i18n";
import { BuiltinIcon, builtinIconName } from "./icons/BuiltinIcons";
import { Highlighted } from "./Highlighted";
import type { SearchResult } from "../types";

interface ResultRowProps {
  result: SearchResult;
  index: number;
  selected: boolean;
  icon?: string;
  aliases?: string[];
  primaryActionLabel?: string;
  onPointerMove: (index: number, clientX: number, clientY: number) => void;
  onRun: (result: SearchResult) => void;
  draggableFavorite?: boolean;
  isDragging?: boolean;
  dropEdge?: "top" | "bottom" | null;
  onDragStartFavorite?: (event: DragEvent<HTMLLIElement>, id: string) => void;
  onDragOverFavorite?: (event: DragEvent<HTMLLIElement>, id: string) => void;
  onDropFavorite?: (event: DragEvent<HTMLLIElement>, id: string) => void;
  onDragEndFavorite?: () => void;
}

/** The label of the kind of a result. */
export function kindLabel(kind: string): string {
  switch (kind) {
    case "app":
      return t("result.kind.app");
    case "plugin":
      return t("result.kind.plugin");
    case "link":
      return t("result.kind.link");
    case "builtin":
      return t("result.kind.builtin");
    case "calculator":
      return t("result.kind.calculator");
    case "snippet":
      return t("result.kind.snippet");
    case "file":
      return t("result.kind.file");
    default:
      return kind;
  }
}

function defaultRowActionLabel(kind: string): string {
  switch (kind) {
    case "calculator":
      return t("footer.copyResult");
    case "snippet":
      return t("footer.previewExpand");
    case "plugin":
      return t("footer.run");
    default:
      return t("footer.open");
  }
}

/**
 * One row of the result list.
 *
 * The icon is only asked for when the row is about to be seen, so a long
 * list does not load the icons of every result.
 */
export function ResultRow({
  result,
  index,
  selected,
  icon,
  aliases,
  primaryActionLabel,
  onPointerMove,
  onRun,
  draggableFavorite = false,
  isDragging = false,
  dropEdge = null,
  onDragStartFavorite,
  onDragOverFavorite,
  onDropFavorite,
  onDragEndFavorite,
}: ResultRowProps) {
  // The backend marks the positions of the title it sent. A built-in
  // command title is a message key, so the marked text is the key and not
  // the translation; the marks are dropped in that case.
  const title = translateText(result.title);
  const positions = title === result.title ? result.positions : [];
  const dropIndicator =
    dropEdge === "top"
      ? " shadow-[inset_0_2px_0_0_var(--c-accent)]"
      : dropEdge === "bottom"
        ? " shadow-[inset_0_-2px_0_0_var(--c-accent)]"
        : "";
  return (
    <li
      className={
        selected
          ? `group flex min-h-[38px] cursor-pointer items-center gap-2.5 rounded-[9px] bg-accent px-2.5 py-[5px] shadow-[inset_0_0_0_1px_color-mix(in_srgb,var(--c-accent)_30%,transparent)] transition-[background-color,box-shadow] duration-[100ms] ease-out motion-reduce:transition-none${isDragging ? " opacity-45" : ""}${dropIndicator}`
          : `group flex min-h-[38px] cursor-pointer items-center gap-2.5 rounded-[9px] px-2.5 py-[5px] transition-[background-color,box-shadow] duration-[100ms] ease-out motion-reduce:transition-none${isDragging ? " opacity-45" : ""}${dropIndicator}`
      }
      role="option"
      aria-selected={selected}
      data-index={index}
      draggable={draggableFavorite}
      onMouseMove={(event) => onPointerMove(index, event.clientX, event.clientY)}
      onClick={() => onRun(result)}
      onDragStart={
        draggableFavorite && onDragStartFavorite
          ? (event) => onDragStartFavorite(event, result.id)
          : undefined
      }
      onDragOver={
        draggableFavorite && onDragOverFavorite
          ? (event) => onDragOverFavorite(event, result.id)
          : undefined
      }
      onDrop={
        draggableFavorite && onDropFavorite
          ? (event) => onDropFavorite(event, result.id)
          : undefined
      }
      onDragEnd={draggableFavorite ? onDragEndFavorite : undefined}
    >
      <ResultIcon result={result} icon={icon} />
      <div className="flex min-w-0 flex-1 items-baseline gap-2.5">
        <span className="truncate text-[13.5px] font-medium tracking-[-0.005em] text-foreground [&_mark]:rounded-sm [&_mark]:bg-primary/15 [&_mark]:px-0.5 [&_mark]:text-primary">
          <Highlighted text={title} positions={positions} />
        </span>
        {aliases && aliases.length > 0 ? (
          <span className="flex shrink-0 items-center gap-1" aria-hidden="true">
            {aliases.slice(0, 3).map((alias) => (
              <span
                key={alias}
                className="inline-flex h-[17px] items-center rounded-[4px] border border-border bg-sunken px-1.5 font-mono text-[10px] font-medium text-muted-foreground"
              >
                {alias}
              </span>
            ))}
          </span>
        ) : null}
        {result.subtitle && result.kind !== "link" ? (
          <span
            className={
              selected
                ? "min-w-0 truncate text-[12px] text-muted-foreground"
                : "min-w-0 truncate text-[12px] text-faint-foreground/85"
            }
          >
            {translateText(result.subtitle)}
          </span>
        ) : null}
      </div>
      {draggableFavorite ? (
        <span
          className="inline-flex shrink-0 cursor-grab items-center text-faint-foreground/70 opacity-0 transition-opacity group-hover:opacity-100 active:cursor-grabbing"
          title={t("result.favorite.dragAria")}
          aria-label={t("result.favorite.dragAria")}
        >
          <GripVertical size={13} aria-hidden="true" />
        </span>
      ) : null}
      {selected ? (
        <span className="shrink-0 text-[11.5px] font-medium text-primary">
          {primaryActionLabel ?? defaultRowActionLabel(result.kind)}
        </span>
      ) : (
        <span className="shrink-0 rounded-[5px] px-1.5 py-0.5 text-[11px] font-medium text-faint-foreground">
          {kindLabel(result.kind)}
        </span>
      )}
    </li>
  );
}

const iconBox =
  "inline-flex h-[24px] w-[24px] shrink-0 items-center justify-center rounded-[6px] text-[11px] font-semibold";

function ResultIcon({ result, icon }: { result: SearchResult; icon?: string }) {
  const favicon = useFavicon(result.kind === "link" ? normalizeHost(result.subtitle) : null);
  if (icon) {
    return <img className="h-[24px] w-[24px] shrink-0 rounded-[6px] object-contain" src={icon} alt="" />;
  }
  if (result.kind === "builtin") {
    return <BuiltinGlyph titleKey={result.title} />;
  }
  if (result.kind === "link" && favicon) {
    return (
      <img
        className="h-[24px] w-[24px] shrink-0 rounded-[6px] object-contain"
        src={favicon}
        alt=""
      />
    );
  }
  if (result.kind === "calculator") {
    return (
      <span className={`${iconBox} bg-emerald-500/15 text-emerald-600`} aria-hidden="true">
        <Calculator size={14} />
      </span>
    );
  }
  if (result.kind === "link") {
    return (
      <span className={`${iconBox} bg-blue-500/15 text-blue-600`} aria-hidden="true">
        <ArrowUpRight size={14} />
      </span>
    );
  }
  if (result.kind === "plugin") {
    return (
      <span className={`${iconBox} bg-violet-500/15 text-violet-600`} aria-hidden="true">
        <Blocks size={14} />
      </span>
    );
  }
  if (result.kind === "snippet") {
    return (
      <span className={`${iconBox} bg-rose-500/15 text-rose-600`} aria-hidden="true">
        <Scissors size={14} />
      </span>
    );
  }
  if (result.kind === "file") {
    return (
      <span className={`${iconBox} bg-sky-500/15 text-sky-600 dark:text-sky-400`} aria-hidden="true">
        <FileText size={14} />
      </span>
    );
  }
  const label = Array.from(result.title)[0] ?? "?";
  return (
    <span className={`${iconBox} bg-sunken text-muted-foreground`} aria-hidden="true">
      {label.toUpperCase()}
    </span>
  );
}

function BuiltinGlyph({ titleKey }: { titleKey: string }) {
  return <BuiltinIcon name={builtinIconName(titleKey)} size={24} />;
}
