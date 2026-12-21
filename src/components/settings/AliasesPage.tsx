import type { AliasView, TargetView } from "../../types";
import { EditorButtons, EntryActions } from "./Controls";

interface Props {
  aliases: AliasView[];
  alias: string;
  aliasTarget: string;
  aliasPreview: TargetView | null;
  editingAlias: AliasView | null;
  savingAlias: boolean;
  setAlias: (value: string) => void;
  setAliasTarget: (value: string) => void;
  saveAlias: () => void;
  editAlias: (entry: AliasView | null) => void;
  dropAlias: (entry: AliasView) => void;
}

export function AliasesPage({
  aliases,
  alias,
  aliasTarget,
  aliasPreview,
  editingAlias,
  savingAlias,
  setAlias,
  setAliasTarget,
  saveAlias,
  editAlias,
  dropAlias,
}: Props) {
  return (
    <section className="settings-section">
      <h2>{editingAlias ? "编辑别名" : "添加别名"}</h2>
      <div className="settings-row">
        <input
          value={alias}
          onChange={(event) => setAlias(event.target.value)}
          aria-label="别名"
          placeholder="别名，例如 微信"
        />
        <input
          value={aliasTarget}
          onChange={(event) => setAliasTarget(event.target.value)}
          aria-label="目标应用"
          placeholder="目标应用名，例如 WeChat"
        />
        <EditorButtons
          editing={editingAlias !== null}
          saving={savingAlias}
          onSave={saveAlias}
          onCancel={() => editAlias(null)}
        />
      </div>
      {aliasTarget.trim() ? (
        <div className="settings-hint">
          {aliasPreview ? `将指向：${aliasPreview.title}` : "没有找到匹配的命令"}
        </div>
      ) : null}
      {aliases.length === 0 ? (
        <div className="settings-empty">还没有别名</div>
      ) : (
        <ul className="settings-list">
          {aliases.map((entry) => (
            <li key={`${entry.commandId}:${entry.alias}`}>
              <span className="list-main">
                <span className="list-title">{entry.alias}</span>
                <span className={entry.missing ? "list-sub missing" : "list-sub"}>
                  {entry.missing ? "目标已不存在" : entry.title}
                </span>
              </span>
              <EntryActions onEdit={() => editAlias(entry)} onRemove={() => dropAlias(entry)} />
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}
