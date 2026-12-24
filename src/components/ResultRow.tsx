import { useState } from "react";
import {
  ArrowUpRight,
  Blocks,
  Bookmark,
  Calculator,
  ClipboardList,
  Download,
  FileSearch,
  LayoutGrid,
  Scissors,
  Settings,
  Sparkles,
  Store,
} from "lucide-react";
import { faviconUrlFor, markFaviconFailed } from "../favicon";
import { t, translateText } from "../i18n";
import { Highlighted } from "./Highlighted";
import type { SearchResult } from "../types";

interface ResultRowProps {
  result: SearchResult;
  index: number;
  selected: boolean;
  icon?: string;
  onSelect: (index: number) => void;
  onRun: (result: SearchResult) => void;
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
    default:
      return kind;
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
  onSelect,
  onRun,
}: ResultRowProps) {
  // The backend marks the positions of the title it sent. A built-in
  // command title is a message key, so the marked text is the key and not
  // the translation; the marks are dropped in that case.
  const title = translateText(result.title);
  const positions = title === result.title ? result.positions : [];
  return (
    <li
      className={
        selected
          ? "flex cursor-pointer items-center gap-3 rounded-[10px] bg-accent px-3 py-2 transition-colors"
          : "flex cursor-pointer items-center gap-3 rounded-[10px] px-3 py-2 transition-colors hover:bg-elevated/60"
      }
      data-index={index}
      onMouseEnter={() => onSelect(index)}
      onClick={() => onRun(result)}
    >
      <ResultIcon result={result} icon={icon} />
      <div className="flex min-w-0 flex-1 items-baseline gap-2">
        <span className="truncate text-[14px] font-medium text-foreground [&_mark]:rounded-sm [&_mark]:bg-primary/15 [&_mark]:px-0.5 [&_mark]:text-primary">
          <Highlighted text={title} positions={positions} />
        </span>
        {result.subtitle ? (
          <span className="min-w-0 truncate text-[12px] text-faint-foreground">
            {translateText(result.subtitle)}
          </span>
        ) : null}
      </div>
      <span className="shrink-0 text-[11px] text-faint-foreground">{kindLabel(result.kind)}</span>
    </li>
  );
}

const iconBox =
  "inline-flex h-7 w-7 shrink-0 items-center justify-center rounded-[7px] text-[13px] font-semibold";

function ResultIcon({ result, icon }: { result: SearchResult; icon?: string }) {
  const [failed, setFailed] = useState(false);
  if (icon) {
    return <img className="h-7 w-7 shrink-0 rounded-[7px] object-contain" src={icon} alt="" />;
  }
  if (result.kind === "builtin") {
    return <BuiltinGlyph titleKey={result.title} />;
  }
  if (result.kind === "link" && !failed) {
    const fav = faviconUrlFor(result.subtitle);
    if (fav) {
      return (
        <img
          className="h-7 w-7 shrink-0 rounded-[7px] object-contain"
          src={fav.url}
          alt=""
          loading="lazy"
          onError={() => {
            markFaviconFailed(fav.host);
            setFailed(true);
          }}
        />
      );
    }
  }
  if (result.kind === "calculator") {
    return (
      <span className={`${iconBox} bg-emerald-500/15 text-emerald-600`} aria-hidden="true">
        <Calculator size={16} />
      </span>
    );
  }
  if (result.kind === "link") {
    return (
      <span className={`${iconBox} bg-blue-500/15 text-blue-600`} aria-hidden="true">
        <ArrowUpRight size={16} />
      </span>
    );
  }
  if (result.kind === "plugin") {
    return (
      <span className={`${iconBox} bg-violet-500/15 text-violet-600`} aria-hidden="true">
        <Blocks size={16} />
      </span>
    );
  }
  if (result.kind === "snippet") {
    return (
      <span className={`${iconBox} bg-rose-500/15 text-rose-600`} aria-hidden="true">
        <Scissors size={16} />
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
  const lower = titleKey.toLowerCase();
  if (lower.includes("clipboard")) {
    return (
      <span className={`${iconBox} bg-gradient-to-br from-amber-500 to-orange-600 text-white`} aria-hidden="true">
        <ClipboardList size={15} />
      </span>
    );
  }
  if (lower.includes("snippet")) {
    return (
      <span className={`${iconBox} bg-gradient-to-br from-rose-500 to-rose-600 text-white`} aria-hidden="true">
        <Scissors size={15} />
      </span>
    );
  }
  if (lower.includes("file")) {
    return (
      <span className={`${iconBox} bg-gradient-to-br from-blue-500 to-blue-600 text-white`} aria-hidden="true">
        <FileSearch size={15} />
      </span>
    );
  }
  if (lower.includes("layout") || lower.includes("window")) {
    return (
      <span className={`${iconBox} bg-gradient-to-br from-indigo-500 to-indigo-600 text-white`} aria-hidden="true">
        <LayoutGrid size={15} />
      </span>
    );
  }
  if (lower.includes("bookmark")) {
    return (
      <span className={`${iconBox} bg-gradient-to-br from-sky-500 to-sky-600 text-white`} aria-hidden="true">
        <Bookmark size={15} />
      </span>
    );
  }
  if (lower.includes("import")) {
    return (
      <span className={`${iconBox} bg-gradient-to-br from-emerald-500 to-emerald-600 text-white`} aria-hidden="true">
        <Download size={15} />
      </span>
    );
  }
  if (lower.includes("store")) {
    return (
      <span className={`${iconBox} bg-gradient-to-br from-violet-500 to-violet-600 text-white`} aria-hidden="true">
        <Store size={15} />
      </span>
    );
  }
  if (lower.includes("setting")) {
    return (
      <span className={`${iconBox} bg-gradient-to-br from-slate-500 to-slate-600 text-white`} aria-hidden="true">
        <Settings size={15} />
      </span>
    );
  }
  return (
    <span className={`${iconBox} bg-gradient-to-br from-indigo-500 to-indigo-600 text-white`} aria-hidden="true">
      <Sparkles size={15} />
    </span>
  );
}
