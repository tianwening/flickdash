import { itemSubtitle, itemTitle, primaryAction, textProp } from "../pluginTree";
import type { RenderNode } from "../types";

interface Props {
  root: RenderNode | null;
  items: RenderNode[];
  selected: number;
  emptyText: string;
}

export function PluginView({ root, items, selected, emptyText }: Props) {
  if (!root) {
    return <div className="empty">{emptyText}</div>;
  }

  if (root.type === "Detail") {
    return (
      <div className="detail">
        <div className="detail-title">{textProp(root, "title")}</div>
        <pre className="detail-body">{textProp(root, "markdown")}</pre>
      </div>
    );
  }

  if (items.length === 0) {
    return <div className="empty">{emptyText}</div>;
  }

  return (
    <ul className="results">
      {items.map((item, index) => {
        const action = primaryAction(item);
        return (
          <li
            key={item.id}
            className={index === selected ? "row selected" : "row"}
            data-index={index}
          >
            <div className="row-main">
              <span className="row-title">{itemTitle(item)}</span>
              {itemSubtitle(item) ? (
                <span className="row-subtitle">{itemSubtitle(item)}</span>
              ) : null}
            </div>
            {action ? (
              <span className="row-action">{textProp(action, "title")}</span>
            ) : null}
          </li>
        );
      })}
    </ul>
  );
}
