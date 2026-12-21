import type { HistoryView } from "../../types";
import { HistorySwitch } from "./Controls";

interface Props {
  history: HistoryView[];
  historyEnabled: boolean;
  changeHistoryEnabled: (enabled: boolean) => void;
  clearHistory: () => void;
  removeHistoryEntry: (entry: HistoryView) => void;
}

export function HistoryPage({
  history,
  historyEnabled,
  changeHistoryEnabled,
  clearHistory,
  removeHistoryEntry,
}: Props) {
  return (
    <section className="settings-section">
      <h2>搜索历史</h2>
      <div className="settings-row">
        <span className="settings-label">记录搜索</span>
        <HistorySwitch enabled={historyEnabled} onChange={changeHistoryEnabled} />
        <button type="button" className="button ghost" onClick={() => void clearHistory()}>
          清空全部
        </button>
      </div>
      {history.length === 0 ? (
        <div className="settings-empty">没有记录</div>
      ) : (
        <ul className="settings-list">
          {history.map((entry) => (
            <li key={entry.query}>
              <span className="list-main">
                <span className="list-title">{entry.query}</span>
                <span className="list-sub">使用 {entry.useCount} 次</span>
              </span>
              <button
                type="button"
                className="button ghost"
                onClick={() => void removeHistoryEntry(entry)}
              >
                删除
              </button>
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}
