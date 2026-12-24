import { useEffect, useState } from "react";
import { useI18n } from "../i18n/i18n";
import { PluginManager } from "./PluginManager";
import * as ipc from "../ipc";
import type { Clip, ClipAction, Layout, Snippet, ToolStatus } from "../types";

import { errorMessage } from "../i18n/i18n";
import { windowLayoutTitle } from "../lib/windowLayout";
import { Button } from "./ui/button";
import { Card } from "./ui/card";
import { Input } from "./ui/input";
import { SettingsPageHeader } from "./settings/SettingsPageHeader";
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

  return <div className="space-y-4">
    <PluginManager />
    {error && <p className="rounded-control border border-destructive/30 bg-destructive/10 px-3 py-2 text-[12px] text-destructive" role="alert">{error}</p>}
    {status && <Card className="p-3.5"><fieldset className="space-y-3" disabled={busy}>
      <SettingsPageHeader title={t("tools.snippets.heading")} />
      <form className="space-y-2" onSubmit={event => {
        event.preventDefault();
        void run(async () => {
          await ipc.snippetSave(draft);
          setDraft(blank);
          setSnippets(await ipc.snippetList());
        });
      }}>
        <div className="flex items-center gap-2">
          <Input placeholder={t("tools.snippets.namePlaceholder")} aria-label={t("tools.snippets.nameAria")} value={draft.name} required
            onChange={event => setDraft({...draft, name: event.target.value})}/>
          <Input placeholder={t("tools.snippets.keywordPlaceholder")} aria-label={t("tools.snippets.keywordAria")} value={draft.keyword} required
            onChange={event => setDraft({...draft, keyword: event.target.value})}/>
        </div>
        <textarea className="w-full rounded-control border border-border bg-sunken px-2.5 py-1.5 text-[13px] text-foreground placeholder:text-faint-foreground focus-visible:border-primary/60 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-primary/25" aria-label={t("tools.snippets.bodyAria")} placeholder={t("tools.snippets.bodyPlaceholder")}
          value={draft.body} required onChange={event => setDraft({...draft, body: event.target.value})}/>
        <div className="flex items-center gap-2">
          <Button variant="default" size="sm" type="submit">{draft.id ? t("tools.snippets.saveChanges") : t("tools.snippets.create")}</Button>
          {draft.id && <Button variant="secondary" size="sm" type="button" onClick={() => setDraft(blank)}>{t("common.cancel")}</Button>}
        </div>
      </form>
      {snippets.map(row => <div key={row.id} className="flex items-center gap-2">
        <Button variant="secondary" size="sm" onClick={() => { setKeyword(row.keyword); setExpanded(""); }}>{row.keyword}</Button>
        <span className="min-w-0 flex-1 truncate text-[13px] text-foreground">{row.name}</span>
        <Button variant="ghost" size="xs" onClick={() => setDraft(row)}>{t("common.edit")}</Button>
        <Button variant="ghost" size="xs" onClick={() => void run(async () => {
          if (!row.id) return;
          await ipc.snippetRemove(row.id);
          if (draft.id === row.id) setDraft(blank);
          setSnippets(await ipc.snippetList());
          setExpanded("");
        })}>{t("common.delete")}</Button>
      </div>)}
      <div className="flex items-center gap-2">
        <Input placeholder={t("tools.snippets.expandPlaceholder")} aria-label={t("tools.snippets.expandAria")} value={keyword}
          onChange={event => { setKeyword(event.target.value); setExpanded(""); }}/>
        <Button variant="secondary" size="sm" onClick={() => expand(false)}>{t("tools.snippets.expand")}</Button>
        {status.memory && <Button variant="secondary" size="sm" onClick={() => expand(true)}>{t("tools.snippets.copyToMemory")}</Button>}
      </div>
      <output className="block text-[12px] text-muted-foreground">{expanded}</output>
      {status.memory && <details className="space-y-2" onToggle={event => { if (event.currentTarget.open) clip({op:"list"}); }}>
        <summary className="cursor-pointer text-[13px] font-medium text-foreground">{t("tools.clipboard.summary")}</summary>
        <div className="flex items-center gap-2 pt-2">
          <Button variant="secondary" size="sm" onClick={() => clip({op:"capture"})}>{t("tools.clipboard.capture")}</Button>
          <Button variant="secondary" size="sm" onClick={() => clip({op:"clear"})}>{t("tools.clipboard.clearUnpinned")}</Button>
        </div>
        {clips.map(({id, text, pinned}) => <div className="flex items-center gap-2" key={id}>
          <span className="min-w-0 flex-1 truncate text-[12px] text-muted-foreground">{text.slice(0, 80)}</span>
          <Button variant="ghost" size="xs" onClick={() => clip({op:"restore", id})}>{t("tools.clipboard.restore")}</Button>
          <Button variant="ghost" size="xs" onClick={() => clip({op:"pin", id, pinned: !pinned})}>{pinned ? t("tools.clipboard.unpin") : t("tools.clipboard.pin")}</Button>
          <Button variant="ghost" size="xs" onClick={() => clip({op:"remove", id})}>{t("common.remove")}</Button>
        </div>)}
      </details>}
      {status.files > 0 && <details className="space-y-2">
        <summary className="cursor-pointer text-[13px] font-medium text-foreground">{t("tools.files.summary", { count: status.files })}</summary>
        <div className="pt-2"><Input aria-label={t("tools.files.aria")} value={query} onChange={event => setQuery(event.target.value)}/></div>
        {files.map(file => <p className="truncate font-mono text-[12px] text-muted-foreground" key={file.path}>{file.path}</p>)}
      </details>}
      {status.layouts.length > 0 && <details className="space-y-2">
        <summary className="cursor-pointer text-[13px] font-medium text-foreground">{t("tools.layout.summary")}</summary>
        <div className="flex flex-wrap gap-1.5 pt-2">
          {status.layouts.map((command) => <Button variant="secondary" size="sm" key={command}
            onClick={() => void run(async () => setLayout(await ipc.layoutPreview(command)))}>{windowLayoutTitle(command)}</Button>)}
        </div>
        {layout && <p className="font-mono text-[12px] text-muted-foreground">{t("tools.layout.coords", { x: layout.x, y: layout.y, width: layout.width, height: layout.height })}</p>}
      </details>}
    </fieldset></Card>}
  </div>;
}
