import { useEffect, useState } from "react";
import { useI18n } from "../i18n";
import { PluginManager } from "./PluginManager";
import * as ipc from "../ipc";
import type { Clip, ClipAction, Layout, Snippet, ToolStatus } from "../types";

import { errorMessage } from "../i18n";
import { windowLayoutTitle } from "../windowLayout";
const blank: Snippet = { id: null, name: "", keyword: "", body: "" };

export function LocalTools() {
  const { t } = useI18n();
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
    }).catch(() => { if (active) setError(t("tools.error.unavailable")); });
    return () => { active = false; };
  }, [t]);

  useEffect(() => {
    if (!status?.files) return;
    let active = true;
    ipc.fileSearch(query).then(rows => { if (active) setFiles(rows); })
      .catch(() => { if (active) setError(t("tools.error.fileSearchFailed")); });
    return () => { active = false; };
  }, [query, status, t]);

  async function run(action: () => Promise<void>) {
    setBusy(true);
    setError("");
    try { await action(); }
    catch (reason) { setError(errorMessage(reason)); }
    finally { setBusy(false); }
  }

  function clip(action: ClipAction) {
    void run(async () => setClips(await ipc.clipHistory(action)));
  }

  function expand(copy: boolean) {
    void run(async () => {
      const result = await ipc.snippetExpand(keyword, copy);
      setExpanded(result.text + (copy ? t("tools.snippets.copiedSuffix") : ""));
    });
  }

  return <section className="settings-section local-tools">
    <PluginManager />
    {error && <p className="settings-error" role="alert">{error}</p>}
    {status && <fieldset disabled={busy}>
      <h2>{t("tools.snippets.heading")}</h2>
      <form onSubmit={event => {
        event.preventDefault();
        void run(async () => {
          await ipc.snippetSave(draft);
          setDraft(blank);
          setSnippets(await ipc.snippetList());
        });
      }}>
        <div className="settings-row">
          <input placeholder={t("tools.snippets.namePlaceholder")} aria-label={t("tools.snippets.nameAria")} value={draft.name} required
            onChange={event => setDraft({...draft, name: event.target.value})}/>
          <input placeholder={t("tools.snippets.keywordPlaceholder")} aria-label={t("tools.snippets.keywordAria")} value={draft.keyword} required
            onChange={event => setDraft({...draft, keyword: event.target.value})}/>
        </div>
        <textarea aria-label={t("tools.snippets.bodyAria")} placeholder={t("tools.snippets.bodyPlaceholder")}
          value={draft.body} required onChange={event => setDraft({...draft, body: event.target.value})}/>
        <button className="button primary" type="submit">{draft.id ? t("tools.snippets.saveChanges") : t("tools.snippets.create")}</button>
        {draft.id && <button className="button" type="button" onClick={() => setDraft(blank)}>{t("common.cancel")}</button>}
      </form>
      {snippets.map(row => <div key={row.id} className="settings-row">
        <button className="button" onClick={() => { setKeyword(row.keyword); setExpanded(""); }}>{row.keyword}</button>
        <span>{row.name}</span>
        <button className="button" onClick={() => setDraft(row)}>{t("common.edit")}</button>
        <button className="button" onClick={() => void run(async () => {
          if (!row.id) return;
          await ipc.snippetRemove(row.id);
          if (draft.id === row.id) setDraft(blank);
          setSnippets(await ipc.snippetList());
          setExpanded("");
        })}>{t("common.delete")}</button>
      </div>)}
      <div className="settings-row">
        <input placeholder={t("tools.snippets.expandPlaceholder")} aria-label={t("tools.snippets.expandAria")} value={keyword}
          onChange={event => { setKeyword(event.target.value); setExpanded(""); }}/>
        <button className="button" onClick={() => expand(false)}>{t("tools.snippets.expand")}</button>
        {status.memory && <button className="button" onClick={() => expand(true)}>{t("tools.snippets.copyToMemory")}</button>}
      </div>
      <output>{expanded}</output>
      {status.memory && <details onToggle={event => { if (event.currentTarget.open) clip({op:"list"}); }}>
        <summary>{t("tools.clipboard.summary")}</summary>
        <button className="button" onClick={() => clip({op:"capture"})}>{t("tools.clipboard.capture")}</button>
        <button className="button" onClick={() => clip({op:"clear"})}>{t("tools.clipboard.clearUnpinned")}</button>
        {clips.map(({id, text, pinned}) => <div className="settings-row" key={id}>
          <span>{text.slice(0, 80)}</span>
          <button className="button" onClick={() => clip({op:"restore", id})}>{t("tools.clipboard.restore")}</button>
          <button className="button" onClick={() => clip({op:"pin", id, pinned: !pinned})}>{pinned ? t("tools.clipboard.unpin") : t("tools.clipboard.pin")}</button>
          <button className="button" onClick={() => clip({op:"remove", id})}>{t("common.remove")}</button>
        </div>)}
      </details>}
      {status.files > 0 && <details>
        <summary>{t("tools.files.summary", { count: status.files })}</summary>
        <div className="settings-row"><input aria-label={t("tools.files.aria")} value={query} onChange={event => setQuery(event.target.value)}/></div>
        {files.map(file => <p key={file.path}>{file.path}</p>)}
      </details>}
      {status.layouts.length > 0 && <details>
        <summary>{t("tools.layout.summary")}</summary>
        {status.layouts.map((command) => <button className="button" key={command}
          onClick={() => void run(async () => setLayout(await ipc.layoutPreview(command)))}>{windowLayoutTitle(command)}</button>)}
        {layout && <p>{t("tools.layout.coords", { x: layout.x, y: layout.y, width: layout.width, height: layout.height })}</p>}
      </details>}
    </fieldset>}
  </section>;
}
