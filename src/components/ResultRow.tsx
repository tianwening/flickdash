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
      className={selected ? "row selected" : "row"}
      data-index={index}
      onMouseEnter={() => onSelect(index)}
      onClick={() => onRun(result)}
    >
      <ResultIcon result={result} icon={icon} />
      <div className="row-main">
        <span className="row-title">
          <Highlighted text={title} positions={positions} />
        </span>
        {result.subtitle ? (
          <span className="row-subtitle">{translateText(result.subtitle)}</span>
        ) : null}
      </div>
      <span className={`row-kind kind-${result.kind}`}>{kindLabel(result.kind)}</span>
    </li>
  );
}

function ResultIcon({ result, icon }: { result: SearchResult; icon?: string }) {
  if (icon) {
    return <img className="row-icon app-icon" src={icon} alt="" />;
  }
  const label = result.kind === "calculator" ? "=" : Array.from(result.title)[0] ?? "?";
  return (
    <span className={`row-icon kind-${result.kind}`} aria-hidden="true">
      {result.kind === "link" ? "↗" : result.kind === "plugin" ? "⌘" : label.toUpperCase()}
    </span>
  );
}
