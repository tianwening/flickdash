import type { LinkView } from "../../types";
import { EditorButtons, EntryActions } from "./Controls";

interface Props {
  links: LinkView[];
  linkTitle: string;
  linkTarget: string;
  editingLink: LinkView | null;
  savingLink: boolean;
  setLinkTitle: (value: string) => void;
  setLinkTarget: (value: string) => void;
  saveLink: () => void;
  editLink: (entry: LinkView | null) => void;
  dropLink: (entry: LinkView) => void;
}

export function LinksPage({
  links,
  linkTitle,
  linkTarget,
  editingLink,
  savingLink,
  setLinkTitle,
  setLinkTarget,
  saveLink,
  editLink,
  dropLink,
}: Props) {
  return (
    <section className="settings-section">
      <h2>{editingLink ? "编辑快捷链接" : "添加快捷链接"}</h2>
      <div className="settings-row">
        <input
          value={linkTitle}
          onChange={(event) => setLinkTitle(event.target.value)}
          aria-label="链接标题"
          placeholder="标题，例如 文档"
        />
        <input
          value={linkTarget}
          onChange={(event) => setLinkTarget(event.target.value)}
          aria-label="链接地址"
          placeholder="地址，例如 https://example.com"
        />
        <EditorButtons
          editing={editingLink !== null}
          saving={savingLink}
          onSave={saveLink}
          onCancel={() => editLink(null)}
        />
      </div>
      <p className="settings-note">只接受 http:// 与 https:// 链接，保存和执行前都会校验。</p>
      {links.length === 0 ? (
        <div className="settings-empty">还没有快捷链接</div>
      ) : (
        <ul className="settings-list">
          {links.map((entry) => (
            <li key={entry.id}>
              <span className="list-main">
                <span className="list-title">{entry.title}</span>
                <span className={entry.valid ? "list-sub" : "list-sub missing"}>
                  {entry.valid ? entry.target : `${entry.target} · ${entry.error ?? "地址无效"}`}
                </span>
              </span>
              <EntryActions onEdit={() => editLink(entry)} onRemove={() => dropLink(entry)} />
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}
