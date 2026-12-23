import { useCallback, useEffect, useRef, useState } from "react";
import { Button } from "./ui/button";
import { Input } from "./ui/input";

import {
  aliasApply,
  aliasList,
  aliasRemove,
  aliasResolve,
  clipApplyRetention,
  clipAdmitSimulated,
  clipPrivacyGet,
  clipPrivacyPause,
  clipPrivacySet,
  diagnostics,
  fileRootsAdd,
  fileRootsList,
  fileRootsRemove,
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
  AUTHORIZED_ROOTS_SETTING,
  HISTORY_SETTING,
  HOTKEY_SETTING,
  LOCALE_SETTING,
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
import { useI18n, type LocalePreference } from "../i18n";
import { changeLocale as persistLocale } from "../locale";
import type { MessageKey } from "../locales";
import {
  configFromSnapshot,
  isStoredOutcome,
  policyFromConfig,
  type PrivacyPolicyConfig,
} from "../privacyPolicy";
import type {
  AliasView,
  ClipboardPolicy,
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
import { ImportPage } from "./settings/ImportPage";
import { PrivacyAndFilesPage } from "./settings/PrivacyAndFilesPage";
import { ErrorBoundary } from "./ErrorBoundary";
import { ExtensionStoreView } from "./ExtensionStoreView";

import { errorMessage } from "../i18n";
interface SettingsViewProps {
  platform: string;
  /**
   * The page to open. The `builtin:import` command asks for the import one.
   * A change is applied even while the page is open, so a second activation
   * from the root list still lands on the right page.
   */
  section?: Section;
  theme: Theme;
  material: Material;
  materialStatus: MaterialStatus | null;
  onThemeChange: (theme: Theme) => void;
  onMaterialChange: (material: Material) => void;
  onHistoryChange: (enabled: boolean) => void;
  onClose: () => void;
  notify: (message: string, style?: "info" | "error" | "warning") => void;
}

export type Section =
  | "general"
  | "hotkey"
  | "aliases"
  | "links"
  | "history"
  | "privacy"
  | "store"
  | "import"
  | "about";

interface SectionMeta {
  id: Section;
  labelKey: MessageKey;
  hintKey: MessageKey;
  groupKey: MessageKey;
  keywords: string;
}

const SECTIONS: SectionMeta[] = [
  { id: "general", labelKey: "settings.section.general.label", hintKey: "settings.section.general.hint", groupKey: "settings.group.basic", keywords: "general theme appearance language 主题 材质 灵敏度 搜索 语言" },
  { id: "hotkey", labelKey: "settings.section.hotkey.label", hintKey: "settings.section.hotkey.hint", groupKey: "settings.group.basic", keywords: "hotkey shortcut 热键 按键" },
  { id: "aliases", labelKey: "settings.section.aliases.label", hintKey: "settings.section.aliases.hint", groupKey: "settings.group.efficiency", keywords: "alias 别名 简称" },
  { id: "links", labelKey: "settings.section.links.label", hintKey: "settings.section.links.hint", groupKey: "settings.group.efficiency", keywords: "link quicklink 网址 链接" },
  { id: "history", labelKey: "settings.section.history.label", hintKey: "settings.section.history.hint", groupKey: "settings.group.efficiency", keywords: "history 记录 最近" },
  { id: "privacy", labelKey: "settings.section.privacy.label", hintKey: "settings.section.privacy.hint", groupKey: "settings.group.privacy", keywords: "privacy clipboard file 剪贴板 授权 目录 敏感" },
  { id: "import", labelKey: "settings.section.import.label", hintKey: "settings.section.import.hint", groupKey: "settings.group.privacy", keywords: "import raycast rayconfig 导入 迁移" },
  { id: "store", labelKey: "settings.section.store.label", hintKey: "settings.section.store.hint", groupKey: "settings.group.extensions", keywords: "store extension plugin 扩展 插件 商店" },
  { id: "about", labelKey: "settings.section.about.label", hintKey: "settings.section.about.hint", groupKey: "settings.group.other", keywords: "about version diagnostics 版本 诊断" },
];

const SECTION_GROUPS: MessageKey[] = [
  "settings.group.basic",
  "settings.group.efficiency",
  "settings.group.privacy",
  "settings.group.extensions",
  "settings.group.other",
];

function SectionIcon({ id }: { id: Section }) {
  const common = {
    width: 14,
    height: 14,
    viewBox: "0 0 16 16",
    fill: "none",
    stroke: "currentColor",
    strokeWidth: 1.5,
    strokeLinecap: "round" as const,
    strokeLinejoin: "round" as const,
    className: "nav-icon",
    "aria-hidden": true,
  };
  switch (id) {
    case "general":
      return (
        <svg {...common}>
          <circle cx="8" cy="8" r="2.2" />
          <path d="M8 2v1.5M8 12.5V14M2 8h1.5M12.5 8H14M3.8 3.8l1.1 1.1M11.1 11.1l1.1 1.1M12.2 3.8l-1.1 1.1M4.9 11.1l-1.1 1.1" />
        </svg>
      );
    case "hotkey":
      return (
        <svg {...common}>
          <rect x="2" y="4" width="12" height="8" rx="1.5" />
          <path d="M5 7h1M7.5 7h1M10 7h1M5.5 9.5h5" />
        </svg>
      );
    case "aliases":
      return (
        <svg {...common}>
          <path d="M2.5 8.5l5.5 5.5 5.5-5.5V3h-5.5L2.5 8.5z" />
          <circle cx="10.5" cy="5.5" r="0.8" fill="currentColor" stroke="none" />
        </svg>
      );
    case "links":
      return (
        <svg {...common}>
          <path d="M6.8 9.2l2.4-2.4M5.8 6.4l-1.6 1.6a2.3 2.3 0 003.2 3.2l1.6-1.6M10.2 9.6l1.6-1.6a2.3 2.3 0 00-3.2-3.2L7 6.4" />
        </svg>
      );
    case "history":
      return (
        <svg {...common}>
          <circle cx="8" cy="8" r="5.5" />
          <path d="M8 5v3.2l2.2 1.3" />
        </svg>
      );
    case "privacy":
      return (
        <svg {...common}>
          <path d="M8 2.2L3.5 4v3.8c0 3 1.9 5.3 4.5 6 2.6-.7 4.5-3 4.5-6V4L8 2.2z" />
        </svg>
      );
    case "import":
      return (
        <svg {...common}>
          <path d="M8 2.5v7.5M5.2 7.2L8 10l2.8-2.8M3 12.5h10" />
        </svg>
      );
    case "store":
      return (
        <svg {...common}>
          <rect x="2.5" y="2.5" width="4.5" height="4.5" rx="1" />
          <rect x="9" y="2.5" width="4.5" height="4.5" rx="1" />
          <rect x="2.5" y="9" width="4.5" height="4.5" rx="1" />
          <rect x="9" y="9" width="4.5" height="4.5" rx="1" />
        </svg>
      );
    case "about":
      return (
        <svg {...common}>
          <circle cx="8" cy="8" r="5.5" />
          <path d="M8 7.5v3.2" />
          <circle cx="8" cy="5.2" r="0.7" fill="currentColor" stroke="none" />
        </svg>
      );
  }
}

const DEFAULT_HOTKEY = "cmd+space";

export default function SettingsView({
  platform,
  section: requestedSection = "general",
  theme,
  material,
  materialStatus,
  onThemeChange,
  onMaterialChange,
  onHistoryChange,
  onClose,
  notify,
}: SettingsViewProps) {
  const { preference: localePreference, setLocale: applyLocale, t } = useI18n();
  const [section, setSection] = useState<Section>(requestedSection);
  const [navQuery, setNavQuery] = useState("");
  const navSearchRef = useRef<HTMLInputElement>(null);
  // The controller can ask for a page while this view is already open.
  useEffect(() => {
    setSection(requestedSection);
  }, [requestedSection]);
  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === "f") {
        event.preventDefault();
        navSearchRef.current?.focus();
        navSearchRef.current?.select();
        return;
      }
      if (event.key === "ArrowDown" || event.key === "ArrowUp") {
        const target = event.target as HTMLElement | null;
        const inOtherField =
          target &&
          target !== navSearchRef.current &&
          (target.tagName === "INPUT" ||
            target.tagName === "TEXTAREA" ||
            target.tagName === "SELECT" ||
            target.isContentEditable);
        if (inOtherField) return;
        const list = navQuery.trim()
          ? SECTIONS.filter((entry) => {
              const q = navQuery.trim().toLowerCase();
              return (
                t(entry.labelKey).toLowerCase().includes(q) ||
                t(entry.hintKey).toLowerCase().includes(q) ||
                entry.keywords.toLowerCase().includes(q)
              );
            })
          : SECTIONS;
        if (list.length === 0) return;
        event.preventDefault();
        setSection((current) => {
          const idx = list.findIndex((entry) => entry.id === current);
          const step = event.key === "ArrowDown" ? 1 : -1;
          const next = idx === -1 ? 0 : (idx + step + list.length) % list.length;
          return list[next].id;
        });
        setError("");
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [navQuery, t]);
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
  const [privacy, setPrivacy] = useState<PrivacyPolicyConfig | null>(null);
  const [privacyBase, setPrivacyBase] = useState<ClipboardPolicy | null>(null);
  const [privacyPaused, setPrivacyPaused] = useState(false);
  const [savingPrivacy, setSavingPrivacy] = useState(false);
  const [privacyError, setPrivacyError] = useState("");
  const [privacyNotice, setPrivacyNotice] = useState("");

  // The privacy page reads the state the backend holds and the directories
  // that were authorized in an earlier session.
  const loadPrivacy = useCallback(async () => {
    try {
      const [snapshot, stored, live] = await Promise.all([
        clipPrivacyGet(),
        settingsGet(AUTHORIZED_ROOTS_SETTING),
        fileRootsList(),
      ]);
      let roots = live;
      if (stored) {
        try {
          const parsed: unknown = JSON.parse(stored);
          if (Array.isArray(parsed)) {
            const wanted = parsed.filter(
              (entry): entry is string => typeof entry === "string" && entry.length > 0,
            );
            for (const root of wanted) {
              if (!live.includes(root)) await fileRootsAdd(root);
            }
            roots = await fileRootsList();
          }
        } catch {
          // A damaged setting must not keep the page from opening.
        }
      }
      setPrivacyBase(snapshot.policy);
      setPrivacyPaused(snapshot.paused === true);
      setPrivacy(configFromSnapshot(snapshot, roots));
      setPrivacyError("");
    } catch (failure) {
      setPrivacyError(errorMessage(failure));
    }
  }, []);

  useEffect(() => {
    if (section !== "privacy") return;
    void loadPrivacy();
  }, [loadPrivacy, section]);

  const savePrivacy = useCallback(async () => {
    if (!privacy) return;
    setSavingPrivacy(true);
    setPrivacyError("");
    try {
      const snapshot = await clipPrivacySet(policyFromConfig(privacy, privacyBase));
      if (privacy.paused !== privacyPaused) {
        await clipPrivacyPause(privacy.paused);
      }
      await settingsSet(AUTHORIZED_ROOTS_SETTING, JSON.stringify(privacy.authorizedRoots));
      setPrivacyBase(snapshot.policy);
      setPrivacyPaused(snapshot.paused === true);
      setPrivacy(configFromSnapshot(snapshot, privacy.authorizedRoots));
      notify(t("settings.toast.privacySaved"));
    } catch (failure) {
      setPrivacyError(errorMessage(failure));
    } finally {
      setSavingPrivacy(false);
    }
  }, [notify, privacy, privacyBase, privacyPaused]);

  const authorizeRoot = useCallback(
    async (root: string) => {
      try {
        const roots = await fileRootsAdd(root);
        setPrivacy((current) =>
          current ? { ...current, authorizedRoots: roots } : current,
        );
        await settingsSet(AUTHORIZED_ROOTS_SETTING, JSON.stringify(roots));
        notify(t("settings.toast.rootAuthorized"));
      } catch (failure) {
        setPrivacyError(errorMessage(failure));
      }
    },
    [notify],
  );

  const revokeRoot = useCallback(async (root: string) => {
    try {
      const roots = await fileRootsRemove(root);
      setPrivacy((current) => (current ? { ...current, authorizedRoots: roots } : current));
      await settingsSet(AUTHORIZED_ROOTS_SETTING, JSON.stringify(roots));
    } catch (failure) {
      setPrivacyError(errorMessage(failure));
    }
  }, []);

  const simulateCapture = useCallback(
    async (processName: string) => {
      const name = processName.trim();
      if (!name) {
        setPrivacyError(t("settings.privacy.errorMissingApp"));
        return;
      }
      try {
        const outcome = await clipAdmitSimulated(name);
        const stored = isStoredOutcome(outcome);
        setPrivacyNotice(
          stored
            ? t("settings.privacy.simStored", { name })
            : t("settings.privacy.simDropped", { name }),
        );
      } catch (failure) {
        setPrivacyError(errorMessage(failure));
      }
    },
    [],
  );

  // `refresh` may run while the user is editing the shortcut. The ref holds
  // the live draft so a refresh never clobbers an unapplied value.
  const hotkeyDraftRef = useRef(hotkeyDraft);
  const appliedHotkeyRef = useRef(appliedHotkey);
  hotkeyDraftRef.current = hotkeyDraft;
  appliedHotkeyRef.current = appliedHotkey;

  const refresh = useCallback(async () => {
    try {
      const [aliasEntries, linkEntries, historyEntries, storedSensitivity, storedTheme, storedHistory, storedLocale, info] =
        await Promise.all([
          aliasList(),
          linkList(),
          historyList(20),
          settingsGet(SENSITIVITY_SETTING),
          settingsGet(THEME_SETTING),
          settingsGet(HISTORY_SETTING),
          settingsGet(LOCALE_SETTING),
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
      if (storedLocale === "system" || storedLocale === "zh-CN" || storedLocale === "en-US") {
        applyLocale(storedLocale);
      }
      const effective = (await settingsGet(HOTKEY_SETTING)) ?? (await hotkeyGet());
      setAppliedHotkey(effective);
      const draft = hotkeyDraftRef.current;
      if (!hotkeyDraftState(draft, appliedHotkeyRef.current).dirty || !draft) {
        setHotkeyDraft(effective);
      }
    } catch (failure) {
      setError(errorMessage(failure));
    }
  }, [applyLocale, onThemeChange]);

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
        setError(errorMessage(failure));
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
          notify(t("settings.toast.historyDisabled"));
        }
      } catch (failure) {
        setError(errorMessage(failure));
      }
    },
    [notify, onHistoryChange],
  );

  const changeSensitivity = useCallback(async (value: Sensitivity) => {
    setSensitivity(value);
    try {
      await settingsSet(SENSITIVITY_SETTING, value);
    } catch (failure) {
      setError(errorMessage(failure));
    }
  }, []);

  const changeLocale = useCallback(
    async (value: LocalePreference) => {
      applyLocale(value);
      try {
        await persistLocale(value);
      } catch (failure) {
        setError(errorMessage(failure));
      }
    },
    [applyLocale],
  );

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
      notify(
        t("settings.toast.hotkeySet", { shortcut: formatShortcut(applied, platform) }),
      );
    } catch (failure) {
      // The old shortcut is still registered; keep both the applied value and
      // the draft so the user can fix it without retyping.
      setError(t("settings.error.hotkeyUnavailable", { error: errorMessage(failure) }));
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
      notify(
        t("settings.toast.hotkeyRestored", { shortcut: formatShortcut(applied, platform) }),
      );
    } catch (failure) {
      setError(t("settings.error.hotkeyRestoreFailed", { error: errorMessage(failure) }));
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
      setError(t("settings.error.aliasTargetMissing"));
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
      notify(
        previous
          ? t("settings.toast.aliasUpdated", { alias: saved.alias })
          : t("settings.toast.aliasAdded", { alias: saved.alias }),
      );
      setAlias("");
      setAliasTarget("");
      setEditingAlias(null);
      setAliasPreview(null);
      setError("");
      await refresh();
    } catch (failure) {
      setError(errorMessage(failure));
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
        notify(t("settings.toast.aliasRemoved", { alias: entry.alias }));
        await refresh();
      } catch (failure) {
        setError(errorMessage(failure));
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
        notify(t("settings.toast.linkUpdated"));
      } else {
        await linkAdd(linkTitle.trim(), linkTarget.trim());
        notify(t("settings.toast.linkAdded"));
      }
      setLinkTitle("");
      setLinkTarget("");
      setEditingLink(null);
      setError("");
      await refresh();
    } catch (failure) {
      setError(errorMessage(failure));
    } finally {
      setSavingLink(false);
    }
  }, [editingLink, linkTitle, linkTarget, notify, refresh, savingLink]);

  const dropLink = useCallback(
    async (entry: LinkView) => {
      try {
        await linkRemove(entry.id);
        notify(t("settings.toast.linkRemoved"));
        await refresh();
      } catch (failure) {
        setError(errorMessage(failure));
      }
    },
    [notify, refresh],
  );

  const clearHistory = useCallback(async () => {
    try {
      await historyClear();
      setHistory([]);
      notify(t("settings.toast.historyCleared"));
    } catch (failure) {
      setError(errorMessage(failure));
    }
  }, [notify]);

  const removeHistoryEntry = useCallback(
    async (entry: HistoryView) => {
      try {
        await historyRemove(entry.query);
        setHistory((current) => current.filter((item) => item.query !== entry.query));
      } catch (failure) {
        setError(errorMessage(failure));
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

  const trimmedNavQuery = navQuery.trim().toLowerCase();
  const visibleSections = trimmedNavQuery
    ? SECTIONS.filter(
        (entry) =>
          t(entry.labelKey).toLowerCase().includes(trimmedNavQuery) ||
          t(entry.hintKey).toLowerCase().includes(trimmedNavQuery) ||
          entry.keywords.toLowerCase().includes(trimmedNavQuery),
      )
    : SECTIONS;
  const activeSection = SECTIONS.find((entry) => entry.id === section);

  // Keep the selected entry visible: the keyboard can walk past the fold of
  // a long sidebar, and a selection that cannot be seen looks like nothing
  // happened.
  useEffect(() => {
    const nav = document.querySelector<HTMLElement>(
      `[data-section="${section}"]`,
    );
    nav?.scrollIntoView({ block: "nearest" });
  }, [section]);

  return (
    <div className="grid h-full min-h-0 flex-1 grid-cols-[204px_1fr]">
      <aside className="flex min-h-0 flex-col gap-2 border-r border-border bg-sunken px-2 pt-3 pb-2">
        <div className="px-0.5">
          <Input
            ref={navSearchRef}
            type="search"
            className="h-7 bg-background text-[12px]"
            value={navQuery}
            onChange={(event) => setNavQuery(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === "Escape" && navQuery) {
                event.preventDefault();
                event.stopPropagation();
                setNavQuery("");
                return;
              }
              if (event.key === "ArrowDown" || event.key === "ArrowUp") {
                if (visibleSections.length === 0) return;
                event.preventDefault();
                const index = visibleSections.findIndex((entry) => entry.id === section);
                const step = event.key === "ArrowDown" ? 1 : -1;
                const next =
                  index === -1
                    ? 0
                    : (index + step + visibleSections.length) % visibleSections.length;
                setSection(visibleSections[next].id);
                setError("");
              }
            }}
            placeholder={t("settings.search.placeholder", {
              shortcut: platform === "windows" ? "Ctrl+F" : "⌘F",
            })}
            aria-label={t("settings.search.ariaLabel")}
          />
        </div>
        <nav className="flex min-h-0 flex-1 flex-col gap-2.5 overflow-y-auto pt-0.5" aria-label={t("settings.nav.ariaLabel")}>
          {visibleSections.length === 0 ? (
            <div className="px-2 py-3 text-center text-[12px] text-faint-foreground">
              {t("settings.nav.empty")}
            </div>
          ) : (
            SECTION_GROUPS.map((group) => {
              const items = visibleSections.filter((entry) => entry.groupKey === group);
              if (items.length === 0) return null;
              return (
                <div key={group} className="flex flex-col gap-px">
                  <div className="px-2 pt-0.5 pb-1 text-[11px] font-semibold tracking-wider text-faint-foreground">
                    {t(group)}
                  </div>
                  {items.map((entry) => (
                    <button
                      key={entry.id}
                      type="button"
                      data-section={entry.id}
                      className={
                        section === entry.id
                          ? "flex flex-row items-center gap-2 rounded-control bg-primary px-2 py-1.5 text-left font-medium text-primary-foreground"
                          : "flex flex-row items-center gap-2 rounded-control bg-transparent px-2 py-1.5 text-left text-foreground hover:bg-elevated"
                      }
                      onClick={() => {
                        setSection(entry.id);
                        setError("");
                      }}
                    >
                      <SectionIcon id={entry.id} />
                      <span className="truncate text-[13px]">{t(entry.labelKey)}</span>
                    </button>
                  ))}
                </div>
              );
            })
          )}
        </nav>
        <Button
          type="button"
          variant="outline"
          size="sm"
          className="mt-auto w-full bg-background text-muted-foreground hover:text-foreground"
          onClick={onClose}
        >
          {t("settings.close")}
        </Button>
      </aside>

      <div className="settings-content flex min-h-0 flex-col overflow-y-auto px-5 pt-4 pb-5">
        <header className="mb-3 flex items-center justify-between border-b border-border pb-3">
          <div className="flex min-w-0 items-baseline gap-2.5">
            <h1 className="text-[16px] font-semibold text-foreground">
              {activeSection ? t(activeSection.labelKey) : ""}
            </h1>
            {activeSection ? (
              <span className="truncate text-[12px] text-faint-foreground">
                {t(activeSection.hintKey)}
              </span>
            ) : null}
          </div>
          <span className="text-[11px] text-faint-foreground">
            {platform === "windows" ? "Windows" : "macOS"}
          </span>
        </header>

        {error ? (
          <div className="mb-3 rounded-control border border-destructive/30 bg-destructive/10 px-3 py-2 text-[12px] text-destructive">
            {error}
          </div>
        ) : null}

        <ErrorBoundary scope="settings" resetKey={section}>
        {section === "general" ? (
          <GeneralPage
            theme={theme}
            material={material}
            materialStatus={materialStatus}
            sensitivity={sensitivity}
            historyEnabled={historyEnabled}
            localePreference={localePreference}
            changeTheme={changeTheme}
            onMaterialChange={onMaterialChange}
            changeSensitivity={changeSensitivity}
            changeHistoryEnabled={changeHistoryEnabled}
            changeLocale={(value) => void changeLocale(value)}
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

        {section === "import" ? (
          <ImportPage onImported={() => void refresh()} notify={notify} />
        ) : null}

        {section === "store" ? (
          <ExtensionStoreView onChanged={() => void refresh()} notify={notify} />
        ) : null}

        {section === "privacy" ? (
          <PrivacyAndFilesPage
            value={privacy ?? configFromSnapshot(null)}
            onChange={setPrivacy}
            onSave={() => void savePrivacy()}
            onAuthorizeRoot={(root) => void authorizeRoot(root)}
            onRevokeRoot={(root) => void revokeRoot(root)}
            onApplyRetention={() => void clipApplyRetention()}
            onSimulateCapture={(name) => void simulateCapture(name)}
            saving={savingPrivacy}
            error={privacyError}
            notice={privacyNotice}
          />
        ) : null}

        {section === "about" ? (
          <AboutPage
            platform={platform}
            diagnosticsInfo={diagnosticsInfo}
            defaultHotkey={DEFAULT_HOTKEY}
          />
        ) : null}
        </ErrorBoundary>
      </div>
    </div>
  );
}
