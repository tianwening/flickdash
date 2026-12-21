import { useEffect, useState } from "react";
import { PluginManager } from "./PluginManager";
import * as ipc from "../ipc";
import type { Clip, ClipAction, Layout, Snippet, ToolStatus } from "../types";

const blank: Snippet = { id: null, name: "", keyword: "", body: "" };

export function LocalTools() {
  const [status, setStatus] = useState<ToolStatus>();
  const [clips, setClips] = useState<Clip[]>([]);
  const [snippets, setSnippets] = useState<Snippet[]>([]);
  const [draft, setDraft] = useState(blank);
  const [keyword, setKeyword] = useState("");
  const [expanded, setExpanded] = useState("");
  const [query, setQuery] = useState("");
  const [files, setFiles] = useState<{path: string}[]>([]);
  const [layout, setLayout] = useState<Layout>();
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    let active = true;
    Promise.all([ipc.toolsStatus(), ipc.snippetList()]).then(([info, rows]) => {
      if (!active) return;
      setSnippets(rows);
      setStatus(info);
    }).catch(() => { if (active) setError("本地工具不可用"); });
    return () => { active = false; };
  }, []);

  useEffect(() => {
    if (!status?.files) return;
    let active = true;
    ipc.fileSearch(query).then(rows => { if (active) setFiles(rows); })
      .catch(() => { if (active) setError("文件搜索失败"); });
    return () => { active = false; };
  }, [query, status]);

  async function run(action: () => Promise<void>) {
    setBusy(true);
    setError("");
    try { await action(); }
    catch (reason) { setError(String(reason)); }
    finally { setBusy(false); }
  }

  function clip(action: ClipAction) {
    void run(async () => setClips(await ipc.clipHistory(action)));
  }

  function expand(copy: boolean) {
    void run(async () => {
      const result = await ipc.snippetExpand(keyword, copy);
      setExpanded(result.text + (copy ? "（已写入内存）" : ""));
    });
  }

  return <section className="settings-section local-tools">
    <PluginManager />
    {error && <p className="settings-error" role="alert">{error}</p>}
    {status && <fieldset disabled={busy}>
      <h2>文本片段</h2>
      <form onSubmit={event => {
        event.preventDefault();
        void run(async () => {
          await ipc.snippetSave(draft);
          setDraft(blank);
          setSnippets(await ipc.snippetList());
        });
      }}>
        <div className="settings-row">
          <input placeholder="名称" aria-label="片段名称" value={draft.name} required
            onChange={event => setDraft({...draft, name: event.target.value})}/>
          <input placeholder="关键词" aria-label="片段关键词" value={draft.keyword} required
            onChange={event => setDraft({...draft, keyword: event.target.value})}/>
        </div>
        <textarea aria-label="片段正文" placeholder="支持 {date}、{time}、{cursor} 和内存模式的 {clipboard}"
          value={draft.body} required onChange={event => setDraft({...draft, body: event.target.value})}/>
        <button className="button primary" type="submit">{draft.id ? "保存修改" : "新增片段"}</button>
        {draft.id && <button className="button" type="button" onClick={() => setDraft(blank)}>取消</button>}
      </form>
      {snippets.map(row => <div key={row.id} className="settings-row">
        <button className="button" onClick={() => { setKeyword(row.keyword); setExpanded(""); }}>{row.keyword}</button>
        <span>{row.name}</span>
        <button className="button" onClick={() => setDraft(row)}>编辑</button>
        <button className="button" onClick={() => void run(async () => {
          if (!row.id) return;
          await ipc.snippetRemove(row.id);
          if (draft.id === row.id) setDraft(blank);
          setSnippets(await ipc.snippetList());
          setExpanded("");
        })}>删除</button>
      </div>)}
      <div className="settings-row">
        <input placeholder="输入完整关键词" aria-label="展开关键词" value={keyword}
          onChange={event => { setKeyword(event.target.value); setExpanded(""); }}/>
        <button className="button" onClick={() => expand(false)}>展开</button>
        {status.memory && <button className="button" onClick={() => expand(true)}>复制到内存</button>}
      </div>
      <output>{expanded}</output>
      {status.memory && <details onToggle={event => { if (event.currentTarget.open) clip({op:"list"}); }}>
        <summary>内存剪贴板 · 仅手动记录</summary>
        <button className="button" onClick={() => clip({op:"capture"})}>记录当前内容</button>
        <button className="button" onClick={() => clip({op:"clear"})}>清空未置顶</button>
        {clips.map(({id, text, pinned}) => <div className="settings-row" key={id}>
          <span>{text.slice(0, 80)}</span>
          <button className="button" onClick={() => clip({op:"restore", id})}>恢复</button>
          <button className="button" onClick={() => clip({op:"pin", id, pinned: !pinned})}>{pinned ? "取消置顶" : "置顶"}</button>
          <button className="button" onClick={() => clip({op:"remove", id})}>移除</button>
        </div>)}
      </details>}
      {status.files > 0 && <details>
        <summary>搜索注入的文件清单（{status.files}）</summary>
        <div className="settings-row"><input aria-label="文件搜索" value={query} onChange={event => setQuery(event.target.value)}/></div>
        {files.map(file => <p key={file.path}>{file.path}</p>)}
      </details>}
      {status.layouts.length > 0 && <details>
        <summary>布局预览 · 模拟屏幕 1440 × 900</summary>
        {status.layouts.map(([command, title]) => <button className="button" key={command}
          onClick={() => void run(async () => setLayout(await ipc.layoutPreview(command)))}>{title}</button>)}
        {layout && <p>位置 ({layout.x}, {layout.y}) · {layout.width} × {layout.height}</p>}
      </details>}
    </fieldset>}
  </section>;
}
