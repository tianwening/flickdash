import { useCallback, useEffect, useRef, useState } from "react";

import {
  aliasApply,
  aliasList,
  aliasRemove,
  aliasResolve,
  diagnostics,
  historyClear,
  historyList,
  historyRemove,
  hotkeyGet,
  linkAdd,
  linkList,
  linkRemove,
  linkUpdate,
  settingsGet,
  settingsSet,
  hotkeySet,
} from "../ipc";
import {
  HISTORY_SETTING,
  HOTKEY_SETTING,
  SENSITIVITY_SETTING,
  THEME_SETTING,
  formatShortcut,
  hotkeyDraftState,
  validateAlias,
  validateHotkey,
  validateLink,
  type Material,
  type Theme,
} from "../settings";
import type {
  AliasView,
  Diagnostics,
  HistoryView,
  LinkView,
  MaterialStatus,
  Sensitivity,
  TargetView,
} from "../types";
import { GeneralPage } from "./settings/GeneralPage";
import { HotkeyPage } from "./settings/HotkeyPage";
import { AliasesPage } from "./settings/AliasesPage";
import { LinksPage } from "./settings/LinksPage";
import { HistoryPage } from "./settings/HistoryPage";
import { AboutPage } from "./settings/AboutPage";

interface SettingsViewProps {
  platform: string;
  theme: Theme;
  material: Material;
  materialStatus: MaterialStatus | null;
  onThemeChange: (theme: Theme) => void;
  onMaterialChange: (material: Material) => void;
  onHistoryChange: (enabled: boolean) => void;
  onClose: () => void;
  notify: (message: string, style?: "info" | "error" | "warning") => void;
}

type Section = "general" | "hotkey" | "aliases" | "links" | "history" | "about";

const SECTIONS: { id: Section; label: string; hint: string }[] = [
  { id: "general", label: "通用", hint: "外观与搜索" },
  { id: "hotkey", label: "快捷键", hint: "全局呼出" },
  { id: "aliases", label: "应用别名", hint: "用中文或简称呼出" },
  { id: "links", label: "快捷链接", hint: "一键打开网页" },
  { id: "history", label: "搜索历史", hint: "最近搜索记录" },
  { id: "about", label: "关于", hint: "版本与诊断" },
];

const DEFAULT_HOTKEY = "ctrl+alt+space";

export default function SettingsView({
  platform,
  theme,
  material,
  materialStatus,
  onThemeChange,
  onMaterialChange,
  onHistoryChange,
  onClose,
  notify,
}: SettingsViewProps) {
  const [section, setSection] = useState<Section>("general");
  const [aliases, setAliases] = useState<AliasView[]>([]);
  const [links, setLinks] = useState<LinkView[]>([]);
  const [history, setHistory] = useState<HistoryView[]>([]);
  const [sensitivity, setSensitivity] = useState<Sensitivity>("medium");
  const [historyEnabled, setHistoryEnabled] = useState(true);
  const [diagnosticsInfo, setDiagnosticsInfo] = useState<Diagnostics | null>(null);
  const [hotkeyDraft, setHotkeyDraft] = useState("");
  const [appliedHotkey, setAppliedHotkey] = useState("");
  const [applying, setApplying] = useState(false);
  const [alias, setAlias] = useState("");
  const [aliasTarget, setAliasTarget] = useState("");
  const [editingAlias, setEditingAlias] = useState<AliasView | null>(null);
  const [linkTitle, setLinkTitle] = useState("");
  const [linkTarget, setLinkTarget] = useState("");
  const [editingLink, setEditingLink] = useState<LinkView | null>(null);
  const [savingAlias, setSavingAlias] = useState(false);
  const [savingLink, setSavingLink] = useState(false);
  const [error, setError] = useState("");
  const [aliasPreview, setAliasPreview] = useState<TargetView | null>(null);
  // The text the preview was resolved for. A preview of an older text must
  // not be written.
  const [aliasPreviewFor, setAliasPreviewFor] = useState("");

  // `refresh` may run while the user is editing the shortcut. The ref holds
  // the live draft so a refresh never clobbers an unapplied value.
  const hotkeyDraftRef = useRef(hotkeyDraft);
  const appliedHotkeyRef = useRef(appliedHotkey);
  hotkeyDraftRef.current = hotkeyDraft;
  appliedHotkeyRef.current = appliedHotkey;

  const refresh = useCallback(async () => {
    try {
      const [aliasEntries, linkEntries, historyEntries, storedSensitivity, storedTheme, storedHistory, info] =
        await Promise.all([
          aliasList(),
          linkList(),
          historyList(20),
          settingsGet(SENSITIVITY_SETTING),
          settingsGet(THEME_SETTING),
          settingsGet(HISTORY_SETTING),
          diagnostics(),
        ]);
      setAliases(aliasEntries);
      setLinks(linkEntries);
      setHistory(historyEntries);
      setDiagnosticsInfo(info);
      setHistoryEnabled(storedHistory !== "false");
      if (storedSensitivity === "low" || storedSensitivity === "high") {
        setSensitivity(storedSensitivity);
      }
      if (storedTheme === "light" || storedTheme === "dark" || storedTheme === "auto") {
        onThemeChange(storedTheme);
      }
      const effective = (await settingsGet(HOTKEY_SETTING)) ?? (await hotkeyGet());
      setAppliedHotkey(effective);
      const draft = hotkeyDraftRef.current;
      if (!hotkeyDraftState(draft, appliedHotkeyRef.current).dirty || !draft) {
        setHotkeyDraft(effective);
      }
    } catch (failure) {
      setError(String(failure));
    }
  }, [onThemeChange]);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  useEffect(() => {
    const target = aliasTarget.trim();
    if (!target) {
      setAliasPreview(null);
      setAliasPreviewFor("");
      return;
    }
    let cancelled = false;
    const timer = window.setTimeout(() => {
      aliasResolve(target)
        .then((resolved) => {
          if (cancelled) return;
          setAliasPreview(resolved);
          setAliasPreviewFor(target);
        })
        .catch(() => {
          if (cancelled) return;
          setAliasPreview(null);
          setAliasPreviewFor("");
        });
    }, 180);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [aliasTarget]);

  const changeTheme = useCallback(
    async (value: Theme) => {
      onThemeChange(value);
      try {
        await settingsSet(THEME_SETTING, value);
      } catch (failure) {
        setError(String(failure));
      }
    },
    [onThemeChange],
  );

  const changeHistoryEnabled = useCallback(
    async (enabled: boolean) => {
      setHistoryEnabled(enabled);
      onHistoryChange(enabled);
      try {
        await settingsSet(HISTORY_SETTING, enabled ? "true" : "false");
        if (!enabled) {
          setHistory([]);
          notify("已关闭搜索历史记录");
        }
      } catch (failure) {
        setError(String(failure));
      }
    },
    [notify, onHistoryChange],
  );

  const changeSensitivity = useCallback(async (value: Sensitivity) => {
    setSensitivity(value);
    try {
      await settingsSet(SENSITIVITY_SETTING, value);
    } catch (failure) {
      setError(String(failure));
    }
  }, []);

  const applyHotkey = useCallback(async () => {
    if (applying) return;
    const validation = validateHotkey(hotkeyDraft);
    if (!validation.ok) {
      setError(validation.message);
      return;
    }
    setApplying(true);
    try {
      const applied = await hotkeySet(hotkeyDraft);
      setHotkeyDraft(applied);
      setAppliedHotkey(applied);
      setError("");
      notify(`全局快捷键已设为 ${formatShortcut(applied, platform)}`);
    } catch (failure) {
      // The old shortcut is still registered; keep both the applied value and
      // the draft so the user can fix it without retyping.
      setError(`快捷键不可用：${failure}`);
    } finally {
      setApplying(false);
    }
  }, [applying, hotkeyDraft, notify, platform]);

  const restoreDefaultHotkey = useCallback(async () => {
    setHotkeyDraft(DEFAULT_HOTKEY);
    if (applying) return;
    setApplying(true);
    try {
      const applied = await hotkeySet(DEFAULT_HOTKEY);
      setHotkeyDraft(applied);
      setAppliedHotkey(applied);
      setError("");
      notify(`已恢复默认快捷键 ${formatShortcut(applied, platform)}`);
    } catch (failure) {
      setError(`恢复默认快捷键失败：${failure}`);
    } finally {
      setApplying(false);
    }
  }, [applying, notify, platform]);

  const saveAlias = useCallback(async () => {
    if (savingAlias) return;
    const validation = validateAlias(alias, aliasTarget);
    if (!validation.ok) {
      setError(validation.message);
      return;
    }
    // The target has to be resolved to a command id before it is written.
    // The backend then changes the alias in one transaction, so a failure
    // keeps the previous alias.
    const target = aliasPreview;
    if (!target || aliasPreviewFor !== aliasTarget.trim()) {
      setError("没有找到匹配的命令，请先确认目标");
      return;
    }
    setSavingAlias(true);
    const previous = editingAlias;
    try {
      const saved = await aliasApply(
        alias.trim(),
        target.commandId,
        previous?.commandId,
        previous?.alias,
      );
      notify(previous ? `已更新别名「${saved.alias}」` : `已添加别名「${saved.alias}」`);
      setAlias("");
      setAliasTarget("");
      setEditingAlias(null);
      setAliasPreview(null);
      setError("");
      await refresh();
    } catch (failure) {
      setError(String(failure));
    } finally {
      setSavingAlias(false);
    }
  }, [
    alias,
    aliasPreview,
    aliasPreviewFor,
    aliasTarget,
    editingAlias,
    notify,
    refresh,
    savingAlias,
  ]);

  const dropAlias = useCallback(
    async (entry: AliasView) => {
      try {
        await aliasRemove(entry.commandId, entry.alias);
        notify(`已删除别名「${entry.alias}」`);
        await refresh();
      } catch (failure) {
        setError(String(failure));
      }
    },
    [notify, refresh],
  );

  const saveLink = useCallback(async () => {
    if (savingLink) return;
    const validation = validateLink(linkTitle, linkTarget);
    if (!validation.ok) {
      setError(validation.message);
      return;
    }
    setSavingLink(true);
    try {
      if (editingLink) {
        await linkUpdate(editingLink.id, linkTitle.trim(), linkTarget.trim());
        notify("已更新快捷链接");
      } else {
        await linkAdd(linkTitle.trim(), linkTarget.trim());
        notify("已添加快捷链接");
      }
      setLinkTitle("");
      setLinkTarget("");
      setEditingLink(null);
      setError("");
      await refresh();
    } catch (failure) {
      setError(String(failure));
    } finally {
      setSavingLink(false);
    }
  }, [editingLink, linkTitle, linkTarget, notify, refresh, savingLink]);

  const dropLink = useCallback(
    async (entry: LinkView) => {
      try {
        await linkRemove(entry.id);
        notify("已删除快捷链接");
        await refresh();
      } catch (failure) {
        setError(String(failure));
      }
    },
    [notify, refresh],
  );

  const clearHistory = useCallback(async () => {
    try {
      await historyClear();
      setHistory([]);
      notify("已清空搜索历史");
    } catch (failure) {
      setError(String(failure));
    }
  }, [notify]);

  const removeHistoryEntry = useCallback(
    async (entry: HistoryView) => {
      try {
        await historyRemove(entry.query);
        setHistory((current) => current.filter((item) => item.query !== entry.query));
      } catch (failure) {
        setError(String(failure));
      }
    },
    [],
  );

  function editAlias(entry: AliasView | null) {
    setEditingAlias(entry);
    setAlias(entry?.alias ?? "");
    setAliasTarget(entry?.title ?? "");
    setError("");
  }

  function editLink(entry: LinkView | null) {
    setEditingLink(entry);
    setLinkTitle(entry?.title ?? "");
    setLinkTarget(entry?.target ?? "");
    setError("");
  }

  return (
    <div className="settings">
      <aside className="settings-nav">
        <div className="settings-nav-title">设置</div>
        {SECTIONS.map((entry) => (
          <button
            key={entry.id}
            type="button"
            className={section === entry.id ? "nav-item active" : "nav-item"}
            onClick={() => {
              setSection(entry.id);
              setError("");
            }}
          >
            <span className="nav-label">{entry.label}</span>
            <span className="nav-hint">{entry.hint}</span>
          </button>
        ))}
        <button type="button" className="nav-close" onClick={onClose}>
          完成 · Esc
        </button>
      </aside>

      <div className="settings-content">
        <header className="settings-header">
          <h1>{SECTIONS.find((entry) => entry.id === section)?.label}</h1>
          <span className="settings-platform">{platform === "windows" ? "Windows" : "macOS"}</span>
        </header>

        {error ? <div className="settings-error">{error}</div> : null}

        {section === "general" ? (
          <GeneralPage
            theme={theme}
            material={material}
            materialStatus={materialStatus}
            sensitivity={sensitivity}
            historyEnabled={historyEnabled}
            changeTheme={changeTheme}
            onMaterialChange={onMaterialChange}
            changeSensitivity={changeSensitivity}
            changeHistoryEnabled={changeHistoryEnabled}
          />
        ) : null}

        {section === "hotkey" ? (
          <HotkeyPage
            platform={platform}
            hotkeyDraft={hotkeyDraft}
            appliedHotkey={appliedHotkey}
            applying={applying}
            setHotkeyDraft={setHotkeyDraft}
            applyHotkey={applyHotkey}
            restoreDefaultHotkey={restoreDefaultHotkey}
          />
        ) : null}

        {section === "aliases" ? (
          <AliasesPage
            aliases={aliases}
            alias={alias}
            aliasTarget={aliasTarget}
            aliasPreview={aliasPreview}
            editingAlias={editingAlias}
            savingAlias={savingAlias}
            setAlias={setAlias}
            setAliasTarget={setAliasTarget}
            saveAlias={saveAlias}
            editAlias={editAlias}
            dropAlias={dropAlias}
          />
        ) : null}

        {section === "links" ? (
          <LinksPage
            links={links}
            linkTitle={linkTitle}
            linkTarget={linkTarget}
            editingLink={editingLink}
            savingLink={savingLink}
            setLinkTitle={setLinkTitle}
            setLinkTarget={setLinkTarget}
            saveLink={saveLink}
            editLink={editLink}
            dropLink={dropLink}
          />
        ) : null}

        {section === "history" ? (
          <HistoryPage
            history={history}
            historyEnabled={historyEnabled}
            changeHistoryEnabled={changeHistoryEnabled}
            clearHistory={clearHistory}
            removeHistoryEntry={removeHistoryEntry}
          />
        ) : null}

        {section === "about" ? (
          <AboutPage
            platform={platform}
            diagnosticsInfo={diagnosticsInfo}
            defaultHotkey={DEFAULT_HOTKEY}
          />
        ) : null}
      </div>
    </div>
  );
}
