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
  sensitivityLabel,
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

const SENSITIVITIES: Sensitivity[] = ["low", "medium", "high"];
const DEFAULT_HOTKEY = "ctrl+alt+space";
const THEMES: { id: Theme; label: string }[] = [
  { id: "auto", label: "跟随系统" },
  { id: "light", label: "浅色" },
  { id: "dark", label: "深色" },
];

const MATERIALS: { id: Material; label: string }[] = [
  { id: "glass", label: "毛玻璃" },
  { id: "solid", label: "实色" },
];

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

  const draftState = hotkeyDraftState(hotkeyDraft, appliedHotkey);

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
          <>
            <section className="settings-section">
              <h2>外观</h2>
              <div className="settings-row">
                <span className="settings-label">主题</span>
                <div className="segmented">
                  {THEMES.map((entry) => (
                    <button
                      key={entry.id}
                      type="button"
                      className={theme === entry.id ? "segment active" : "segment"}
                      onClick={() => void changeTheme(entry.id)}
                    >
                      {entry.label}
                    </button>
                  ))}
                </div>
              </div>
              <div className="settings-row">
                <span className="settings-label">材质</span>
                <div className="segmented">
                  {MATERIALS.map((entry) => (
                    <button
                      key={entry.id}
                      type="button"
                      className={material === entry.id ? "segment active" : "segment"}
                      onClick={() => onMaterialChange(entry.id)}
                    >
                      {entry.label}
                    </button>
                  ))}
                </div>
              </div>
              {materialStatus && !materialStatus.supported ? (
                <p className="settings-note">此系统没有可用的桌面材质，已使用实色面板。</p>
              ) : null}
              {materialStatus?.reason ? (
                <p className="settings-note">{materialStatus.reason}</p>
              ) : null}
              {materialStatus && materialStatus.effective !== material ? (
                <p className="settings-note">毛玻璃没有生效，当前使用实色面板。</p>
              ) : null}
            </section>
            <section className="settings-section">
              <h2>搜索</h2>
              <div className="settings-row">
                <span className="settings-label">匹配灵敏度</span>
                <div className="segmented">
                  {SENSITIVITIES.map((value) => (
                    <button
                      key={value}
                      type="button"
                      className={sensitivity === value ? "segment active" : "segment"}
                      onClick={() => void changeSensitivity(value)}
                    >
                      {sensitivityLabel(value)}
                    </button>
                  ))}
                </div>
              </div>
              <div className="settings-row">
                <span className="settings-label">记录搜索历史</span>
                <button
                  type="button"
                  className={historyEnabled ? "switch on" : "switch"}
                  role="switch"
                  aria-checked={historyEnabled}
                  onClick={() => void changeHistoryEnabled(!historyEnabled)}
                >
                  <span className="switch-knob" />
                </button>
              </div>
              <p className="settings-note">关闭后不再记录新的搜索词，已有记录保留在「搜索历史」中。</p>
            </section>
          </>
        ) : null}

        {section === "hotkey" ? (
          <section className="settings-section">
            <h2>全局快捷键</h2>
            <div className="settings-row">
              <span className="settings-label">呼出面板</span>
              <input
                value={hotkeyDraft}
                onChange={(event) => setHotkeyDraft(event.target.value)}
                onKeyDown={(event) => {
                  if (event.key === "Enter" && !event.nativeEvent.isComposing) {
                    event.preventDefault();
                    void applyHotkey();
                  }
                }}
                aria-label="全局快捷键"
                placeholder="ctrl+alt+space"
                spellCheck={false}
                autoComplete="off"
              />
              <button
                type="button"
                className="button primary"
                onClick={() => void applyHotkey()}
                disabled={applying || !draftState.dirty}
              >
                {applying ? "应用中…" : "应用"}
              </button>
            </div>
            {draftState.hint ? <div className="settings-hint">{draftState.hint}</div> : null}
            <div className="settings-row">
              <span className="settings-label">当前生效</span>
              <span className="shortcut-display">{formatShortcut(appliedHotkey, platform)}</span>
              <button type="button" className="button" onClick={() => void restoreDefaultHotkey()}>
                恢复默认
              </button>
            </div>
            <p className="settings-note">
              写入格式：修饰键 + 主键，例如 ctrl+alt+space。新快捷键注册成功后才会保存；若被其他应用占用，原快捷键继续有效。
            </p>
          </section>
        ) : null}

        {section === "aliases" ? (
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
              <button
                type="button"
                className="button primary"
                onClick={() => void saveAlias()}
                disabled={savingAlias}
              >
                {editingAlias ? "保存" : "添加"}
              </button>
              {editingAlias ? (
                <button
                  type="button"
                  className="button"
                  onClick={() => {
                    setEditingAlias(null);
                    setAlias("");
                    setAliasTarget("");
                    setError("");
                  }}
                >
                  取消
                </button>
              ) : null}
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
                    <span className="list-actions">
                      <button
                        type="button"
                        className="button ghost"
                        onClick={() => {
                          setEditingAlias(entry);
                          setAlias(entry.alias);
                          setAliasTarget(entry.title);
                          setError("");
                        }}
                      >
                        编辑
                      </button>
                      <button type="button" className="button ghost" onClick={() => void dropAlias(entry)}>
                        删除
                      </button>
                    </span>
                  </li>
                ))}
              </ul>
            )}
          </section>
        ) : null}

        {section === "links" ? (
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
              <button
                type="button"
                className="button primary"
                onClick={() => void saveLink()}
                disabled={savingLink}
              >
                {editingLink ? "保存" : "添加"}
              </button>
              {editingLink ? (
                <button
                  type="button"
                  className="button"
                  onClick={() => {
                    setEditingLink(null);
                    setLinkTitle("");
                    setLinkTarget("");
                    setError("");
                  }}
                >
                  取消
                </button>
              ) : null}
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
                    <span className="list-actions">
                      <button
                        type="button"
                        className="button ghost"
                        onClick={() => {
                          setEditingLink(entry);
                          setLinkTitle(entry.title);
                          setLinkTarget(entry.target);
                          setError("");
                        }}
                      >
                        编辑
                      </button>
                      <button type="button" className="button ghost" onClick={() => void dropLink(entry)}>
                        删除
                      </button>
                    </span>
                  </li>
                ))}
              </ul>
            )}
          </section>
        ) : null}

        {section === "history" ? (
          <section className="settings-section">
            <h2>搜索历史</h2>
            <div className="settings-row">
              <span className="settings-label">记录搜索</span>
              <button
                type="button"
                className={historyEnabled ? "switch on" : "switch"}
                role="switch"
                aria-checked={historyEnabled}
                onClick={() => void changeHistoryEnabled(!historyEnabled)}
              >
                <span className="switch-knob" />
              </button>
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
        ) : null}

        {section === "about" ? (
          <section className="settings-section">
            <h2>Flickdash</h2>
            <dl className="about-grid">
              <dt>版本</dt>
              <dd>{diagnosticsInfo?.version ?? "0.1.0"}</dd>
              <dt>平台</dt>
              <dd>{diagnosticsInfo?.platform ?? platform}</dd>
              <dt>已索引命令</dt>
              <dd>{diagnosticsInfo?.indexSize ?? "—"}</dd>
              <dt>插件目录</dt>
              <dd className="about-path">{diagnosticsInfo?.pluginDir ?? "—"}</dd>
              <dt>插件运行时</dt>
              <dd>{diagnosticsInfo?.runtimeExists ? "已就绪" : "未找到"}</dd>
              <dt>最近呼出延迟</dt>
              <dd>
                {diagnosticsInfo?.lastReadyMs != null
                  ? `${diagnosticsInfo.lastReadyMs.toFixed(1)} ms`
                  : "尚无样本"}
                {diagnosticsInfo?.readyFailures ? `（失败 ${diagnosticsInfo.readyFailures} 次）` : ""}
              </dd>
            </dl>
            <p className="settings-note">
              默认快捷键 {formatShortcut(DEFAULT_HOTKEY, platform)}。数据保存在本机，插件按需启动。
            </p>
          </section>
        ) : null}
      </div>
    </div>
  );
}
