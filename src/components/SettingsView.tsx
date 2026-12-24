import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  AppWindow,
  ArrowUpRight,
  Blocks,
  Bookmark,
  ClipboardList,
  Download,
  FileSearch,
  Info,
  Keyboard,
  LayoutGrid,
  Scissors,
  Settings as SettingsIcon,
  SlidersHorizontal,
  Store,
} from "lucide-react";
import {
  aliasApply,
  aliasList,
  aliasRemove,
  clipPrivacyGet,
  clipPrivacyPause,
  clipPrivacySet,
  commandHotkeyClear,
  commandHotkeySave,
  commandHotkeysList,
  diagnostics,
  fileRootsAdd,
  fileRootsList,
  fileRootsRemove,
  hotkeyGet,
  hotkeySet,
  linkAdd,
  linkList,
  linkRemove,
  linkUpdate,
  listPlugins,
  rescan,
  search,
  setPluginEnabled,
  settingsGet,
  settingsSet,
  snippetList,
  uninstallPlugin,
  windowLayoutCommands,
} from "../ipc";
import {
  AUTHORIZED_ROOTS_SETTING,
  HISTORY_SETTING,
  HOTKEY_SETTING,
  LOCALE_SETTING,
  SENSITIVITY_SETTING,
  THEME_SETTING,
  formatShortcut,
  validateHotkey,
  validateLink,
  type Material,
  type Theme,
} from "../settings/settings";
import {
  detectHotkeyConflict,
  normalizeShortcut,
  type CommandHotkeyBinding,
} from "../settings/commandHotkeys";
import {
  isActionShortcut,
  isFilterShortcut,
  platformModifier,
  sortActionsBySection,
} from "../interaction/contract";
import { errorMessage, translateText, useI18n, type LocalePreference } from "../i18n/i18n";
import { changeLocale as persistLocale } from "../i18n/locale";
import type { MessageKey } from "../locales";
import { configFromSnapshot, policyFromConfig, type PrivacyPolicyConfig } from "../settings/privacyPolicy";
import type {
  AliasView,
  ClipboardPolicy,
  Diagnostics,
  LinkView,
  LocalPlugin,
  MaterialStatus,
  SearchResult,
  Sensitivity,
  Snippet,
} from "../types";
import { onPluginPreferencesRequest } from "../plugin/pluginPreferencesTarget";
import { ActionPanel, type ActionItem } from "./ActionPanel";
import { ErrorBoundary } from "./ErrorBoundary";
import { ExtensionStoreView } from "./ExtensionStoreView";
import { FilterDropdown, type FilterOption } from "./FilterDropdown";
import { Input } from "./ui/input";
import { GeneralPage } from "./settings/GeneralPage";
import {
  ShortcutsOverviewPage,
  type OverviewCommandEntry,
  type ShortcutsFilter,
} from "./settings/ShortcutsOverviewPage";
import { AppsSettingsPage, type AppCommandEntry, type AppsFilter } from "./settings/AppsSettingsPage";
import { clearCommandIconCache } from "./settings/CommandIcon";
import { ClipboardSettingsPage } from "./settings/ClipboardSettingsPage";
import { QuicklinksSettingsPage } from "./settings/QuicklinksSettingsPage";
import { SnippetsSettingsPage } from "./settings/SnippetsSettingsPage";
import { FilesSettingsPage } from "./settings/FilesSettingsPage";
import {
  WindowLayoutSettingsPage,
  type LayoutCommandSummary,
} from "./settings/WindowLayoutSettingsPage";
import { BookmarksSettingsPage } from "./settings/BookmarksSettingsPage";
import { ExtensionDetailPage } from "./settings/ExtensionDetailPage";
import { ImportPage } from "./settings/ImportPage";
import { AdvancedPage } from "./settings/AdvancedPage";
import { AboutPage } from "./settings/AboutPage";

interface SettingsViewProps {
  platform: string;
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

export type CanonicalSection =
  | "general"
  | "shortcuts"
  | "advanced"
  | "about"
  | "apps"
  | "clipboard"
  | "quicklinks"
  | "snippets"
  | "files"
  | "window"
  | "bookmarks"
  | "extension"
  | "store"
  | "import";

export type Section =
  | CanonicalSection
  | "commands"
  | "extensions"
  | "privacy"
  | "hotkey"
  | "aliases"
  | "links"
  | "history";

interface SectionMeta {
  id: CanonicalSection;
  labelKey: MessageKey;
  subtitleKey: MessageKey;
  keywords: string;
  tileClass: string;
  area: "system" | "feature";
}

const SYSTEM_SECTIONS: SectionMeta[] = [
  {
    id: "general",
    labelKey: "settings.section.general.label",
    subtitleKey: "settings.general.subtitle",
    keywords: "general theme appearance material language autostart sensitivity hotkey 通用 主题 材质 语言 开机 启动 灵敏度 热键",
    tileClass: "bg-slate-500",
    area: "system",
  },
  {
    id: "shortcuts",
    labelKey: "settings.section.hotkey.label",
    subtitleKey: "settings.page.shortcuts.subtitle",
    keywords: "hotkey shortcut alias conflict 快捷键 热键 别名 冲突 总览",
    tileClass: "bg-slate-600",
    area: "system",
  },
  {
    id: "advanced",
    labelKey: "settings.section.advanced.label",
    subtitleKey: "settings.advanced.subtitle",
    keywords: "advanced runtime index plugin directory diagnostics 进阶 高级 运行时 索引 插件目录 诊断",
    tileClass: "bg-zinc-500",
    area: "system",
  },
  {
    id: "about",
    labelKey: "settings.section.about.label",
    subtitleKey: "settings.about.subtitle",
    keywords: "about version platform latency 关于 版本 平台 延迟",
    tileClass: "bg-slate-400",
    area: "system",
  },
];

const FEATURE_SECTIONS: SectionMeta[] = [
  {
    id: "apps",
    labelKey: "settings.nav.apps",
    subtitleKey: "settings.page.apps.subtitle",
    keywords: "applications apps index alias hotkey 应用 索引 别名 快捷键",
    tileClass: "bg-gradient-to-br from-blue-500 to-blue-600",
    area: "feature",
  },
  {
    id: "clipboard",
    labelKey: "settings.nav.clipboard",
    subtitleKey: "settings.clipboard.subtitle",
    keywords: "clipboard history retention excluded pause 剪贴板 历史 保留 敏感 应用 排除 暂停",
    tileClass: "bg-gradient-to-br from-amber-500 to-orange-600",
    area: "feature",
  },
  {
    id: "quicklinks",
    labelKey: "settings.nav.quicklinks",
    subtitleKey: "settings.page.quicklinks.subtitle",
    keywords: "quicklinks links url alias 快捷链接 链接 网址 别名",
    tileClass: "bg-gradient-to-br from-violet-500 to-purple-600",
    area: "feature",
  },
  {
    id: "snippets",
    labelKey: "settings.nav.snippets",
    subtitleKey: "settings.page.snippets.subtitle",
    keywords: "snippets expand keyword 文本片段 片段 关键词 展开",
    tileClass: "bg-gradient-to-br from-rose-500 to-rose-600",
    area: "feature",
  },
  {
    id: "files",
    labelKey: "settings.nav.files",
    subtitleKey: "settings.files.subtitle",
    keywords: "file folder directory root authorize index 文件 目录 文件夹 授权 索引",
    tileClass: "bg-gradient-to-br from-sky-500 to-sky-600",
    area: "feature",
  },
  {
    id: "window",
    labelKey: "settings.nav.window",
    subtitleKey: "settings.page.window.subtitle",
    keywords: "window layout management 窗口 布局 管理",
    tileClass: "bg-gradient-to-br from-indigo-500 to-indigo-600",
    area: "feature",
  },
  {
    id: "bookmarks",
    labelKey: "settings.nav.bookmarks",
    subtitleKey: "settings.page.bookmarks.subtitle",
    keywords: "bookmarks browser 书签 浏览器",
    tileClass: "bg-gradient-to-br from-teal-500 to-teal-600",
    area: "feature",
  },
];

const ALL_NAV_SECTIONS: SectionMeta[] = [...SYSTEM_SECTIONS, ...FEATURE_SECTIONS];

interface SearchIndexEntry {
  section: CanonicalSection;
  labelKey: MessageKey;
  sectionLabelKey: MessageKey;
  keywords: string;
}

const SETTING_SEARCH_ITEMS: SearchIndexEntry[] = [
  { section: "general", labelKey: "settings.theme.label", sectionLabelKey: "settings.section.general.label", keywords: "theme dark light auto 主题 深色 浅色 自动" },
  { section: "general", labelKey: "settings.material.label", sectionLabelKey: "settings.section.general.label", keywords: "material glass solid 材质 毛玻璃 实色" },
  { section: "general", labelKey: "settings.language.label", sectionLabelKey: "settings.section.general.label", keywords: "language locale zh en 语言 中文 英文" },
  { section: "general", labelKey: "settings.hotkey.toggleLabel", sectionLabelKey: "settings.section.general.label", keywords: "global hotkey toggle 热键 快捷键 呼出" },
  { section: "general", labelKey: "settings.autostart.label", sectionLabelKey: "settings.section.general.label", keywords: "autostart login 开机 自启 登录" },
  { section: "general", labelKey: "settings.sensitivity.label", sectionLabelKey: "settings.section.general.label", keywords: "sensitivity fuzzy 灵敏度 模糊" },
  { section: "general", labelKey: "settings.history.label", sectionLabelKey: "settings.section.general.label", keywords: "search history 搜索 历史 记录" },
  { section: "clipboard", labelKey: "settings.privacy.enableTitle", sectionLabelKey: "settings.nav.clipboard", keywords: "clipboard enable 剪贴板 启用" },
  { section: "clipboard", labelKey: "settings.privacy.pauseTitle", sectionLabelKey: "settings.nav.clipboard", keywords: "clipboard pause 剪贴板 暂停" },
  { section: "clipboard", labelKey: "settings.clipboard.retentionLabel", sectionLabelKey: "settings.nav.clipboard", keywords: "retention days 保留 时间 天" },
  { section: "clipboard", labelKey: "settings.privacy.maxItemsLabel", sectionLabelKey: "settings.nav.clipboard", keywords: "max items count 最大 条数" },
  { section: "clipboard", labelKey: "settings.privacy.excludedHeading", sectionLabelKey: "settings.nav.clipboard", keywords: "excluded sensitive app 排除 敏感 应用" },
  { section: "files", labelKey: "settings.privacy.rootsHeading", sectionLabelKey: "settings.nav.files", keywords: "folder root directory authorize 目录 文件夹 授权" },
  { section: "apps", labelKey: "settings.page.apps.indexedTitle", sectionLabelKey: "settings.nav.apps", keywords: "apps rescan index 应用 索引 重新扫描" },
  { section: "quicklinks", labelKey: "settings.links.addHeading", sectionLabelKey: "settings.nav.quicklinks", keywords: "quicklink add create 快捷链接 新增 创建" },
  { section: "snippets", labelKey: "settings.page.snippets.listHeading", sectionLabelKey: "settings.nav.snippets", keywords: "snippet keyword 片段 关键词" },
  { section: "advanced", labelKey: "settings.about.runtime", sectionLabelKey: "settings.section.advanced.label", keywords: "runtime node 运行时" },
  { section: "advanced", labelKey: "settings.about.pluginDir", sectionLabelKey: "settings.section.advanced.label", keywords: "plugin dir 插件 目录" },
  { section: "about", labelKey: "settings.about.version", sectionLabelKey: "settings.section.about.label", keywords: "version platform 关于 版本 平台" },
];

function resolveRoute(requested: Section): CanonicalSection {
  switch (requested) {
    case "hotkey":
    case "aliases":
    case "commands":
      return "shortcuts";
    case "links":
      return "quicklinks";
    case "extensions":
    case "store":
      return "store";
    case "import":
      return "import";
    case "history":
    case "privacy":
      return "general";
    default:
      return requested;
  }
}

function SectionIcon({ id }: { id: CanonicalSection }) {
  const size = 12;
  switch (id) {
    case "general":
      return <SettingsIcon size={size} aria-hidden="true" />;
    case "shortcuts":
      return <Keyboard size={size} aria-hidden="true" />;
    case "advanced":
      return <SlidersHorizontal size={size} aria-hidden="true" />;
    case "about":
      return <Info size={size} aria-hidden="true" />;
    case "apps":
      return <AppWindow size={size} aria-hidden="true" />;
    case "clipboard":
      return <ClipboardList size={size} aria-hidden="true" />;
    case "quicklinks":
      return <ArrowUpRight size={size} aria-hidden="true" />;
    case "snippets":
      return <Scissors size={size} aria-hidden="true" />;
    case "files":
      return <FileSearch size={size} aria-hidden="true" />;
    case "window":
      return <LayoutGrid size={size} aria-hidden="true" />;
    case "bookmarks":
      return <Bookmark size={size} aria-hidden="true" />;
    case "store":
      return <Store size={size} aria-hidden="true" />;
    case "import":
      return <Download size={size} aria-hidden="true" />;
    default:
      return <Blocks size={size} aria-hidden="true" />;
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
  const [section, setSection] = useState<CanonicalSection>(() => resolveRoute(requestedSection));
  const [activeExtensionId, setActiveExtensionId] = useState<string | null>(null);
  const [navQuery, setNavQuery] = useState("");
  const navSearchRef = useRef<HTMLInputElement>(null);

  const [selectedRowId, setSelectedRowId] = useState<string | null>(null);
  const [actionsOpen, setActionsOpen] = useState(false);
  const [filterOpen, setFilterOpen] = useState(false);
  const [shortcutsFilter, setShortcutsFilter] = useState<ShortcutsFilter>("all");
  const [appsFilter, setAppsFilter] = useState<AppsFilter>("all");

  const [links, setLinks] = useState<LinkView[]>([]);
  const [aliases, setAliases] = useState<AliasView[]>([]);
  const [bindings, setBindings] = useState<CommandHotkeyBinding[]>([]);
  const [allCommands, setAllCommands] = useState<SearchResult[]>([]);
  const [plugins, setPlugins] = useState<LocalPlugin[]>([]);
  const [snippets, setSnippets] = useState<Snippet[]>([]);
  const [layoutCommands, setLayoutCommands] = useState<LayoutCommandSummary[]>([]);
  const [sensitivity, setSensitivity] = useState<Sensitivity>("medium");
  const [historyEnabled, setHistoryEnabled] = useState(true);
  const [diagnosticsInfo, setDiagnosticsInfo] = useState<Diagnostics | null>(null);
  const [appliedHotkey, setAppliedHotkey] = useState("");
  const [rescanning, setRescanning] = useState(false);
  const [linkTitle, setLinkTitle] = useState("");
  const [linkTarget, setLinkTarget] = useState("");
  const [editingLink, setEditingLink] = useState<LinkView | null>(null);
  const [savingLink, setSavingLink] = useState(false);
  const [error, setError] = useState("");
  const [privacy, setPrivacy] = useState<PrivacyPolicyConfig | null>(null);
  const [privacyBase, setPrivacyBase] = useState<ClipboardPolicy | null>(null);
  const [privacyPaused, setPrivacyPaused] = useState(false);
  const [privacyError, setPrivacyError] = useState("");

  useEffect(() => {
    setSection(resolveRoute(requestedSection));
    setSelectedRowId(null);
    setActionsOpen(false);
    setFilterOpen(false);
  }, [requestedSection]);

  useEffect(() => {
    return onPluginPreferencesRequest((extensionId) => {
      setActiveExtensionId(extensionId);
      setSection("extension");
      setSelectedRowId(null);
    });
  }, []);

  const modifier = platformModifier(platform);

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
          // ignore damaged setting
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
    if (section !== "clipboard" && section !== "files") return;
    void loadPrivacy();
  }, [loadPrivacy, section]);

  const refresh = useCallback(async () => {
    try {
      const [
        linkEntries,
        aliasEntries,
        hotkeyEntries,
        searchEntries,
        pluginEntries,
        snippetEntries,
        layoutEntries,
        storedSensitivity,
        storedTheme,
        storedHistory,
        storedLocale,
        info,
      ] = await Promise.all([
        linkList(),
        aliasList().catch(() => [] as AliasView[]),
        commandHotkeysList().catch(() => [] as CommandHotkeyBinding[]),
        search("").catch(() => [] as SearchResult[]),
        listPlugins().catch(() => [] as LocalPlugin[]),
        snippetList().catch(() => [] as Snippet[]),
        windowLayoutCommands().catch(() => []),
        settingsGet(SENSITIVITY_SETTING),
        settingsGet(THEME_SETTING),
        settingsGet(HISTORY_SETTING),
        settingsGet(LOCALE_SETTING),
        diagnostics(),
      ]);
      setLinks(linkEntries);
      setAliases(aliasEntries);
      setBindings(hotkeyEntries);
      setAllCommands(searchEntries);
      setPlugins(pluginEntries);
      setSnippets(snippetEntries);
      setLayoutCommands(
        layoutEntries.map((entry) => ({
          id: `layout:${entry.id}`,
          title: translateText(entry.titleKey),
          subtitle: translateText(entry.descriptionKey),
        })),
      );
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
    } catch (failure) {
      setError(errorMessage(failure));
    }
  }, [applyLocale, onThemeChange]);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  const aliasMap = useMemo(() => {
    const map = new Map<string, string>();
    for (const entry of aliases) {
      if (!entry.missing && !map.has(entry.commandId)) {
        map.set(entry.commandId, entry.alias);
      }
    }
    return map;
  }, [aliases]);

  const hotkeyMap = useMemo(() => {
    const map = new Map<string, string>();
    for (const binding of bindings) {
      if (binding.enabled) {
        map.set(binding.command_id, binding.shortcut);
      }
    }
    return map;
  }, [bindings]);

  const conflictMap = useMemo(() => {
    const map = new Map<string, string>();
    for (const binding of bindings) {
      if (!binding.enabled) continue;
      const conflict = detectHotkeyConflict(
        binding.command_id,
        binding.shortcut,
        appliedHotkey,
        bindings,
      );
      if (conflict) map.set(binding.command_id, conflict);
    }
    return map;
  }, [appliedHotkey, bindings]);

  const saveAlias = useCallback(
    async (commandId: string, alias: string) => {
      try {
        await aliasApply(commandId, alias.trim());
        setError("");
        await refresh();
        notify(t("settings.autoSaved"));
      } catch (failure) {
        setError(errorMessage(failure));
      }
    },
    [notify, refresh, t],
  );

  const clearAlias = useCallback(
    async (commandId: string) => {
      const current = aliasMap.get(commandId);
      if (!current) return;
      try {
        await aliasRemove(commandId, current);
        setError("");
        await refresh();
      } catch (failure) {
        setError(errorMessage(failure));
      }
    },
    [aliasMap, refresh],
  );

  const saveCommandHotkey = useCallback(
    async (commandId: string, shortcut: string) => {
      const conflict = detectHotkeyConflict(commandId, shortcut, appliedHotkey, bindings);
      if (conflict) {
        setError(conflict);
        return;
      }
      const normalized = normalizeShortcut(shortcut);
      if (!normalized) return;
      try {
        await commandHotkeySave(commandId, normalized);
        setError("");
        await refresh();
        notify(t("settings.autoSaved"));
      } catch (failure) {
        setError(errorMessage(failure));
      }
    },
    [appliedHotkey, bindings, notify, refresh, t],
  );

  const clearCommandHotkey = useCallback(
    async (commandId: string) => {
      try {
        await commandHotkeyClear(commandId);
        setError("");
        await refresh();
      } catch (failure) {
        setError(errorMessage(failure));
      }
    },
    [refresh],
  );

  const saveGlobalHotkey = useCallback(
    async (shortcut: string) => {
      const validation = validateHotkey(shortcut);
      if (!validation.ok) {
        setError(validation.message);
        return;
      }
      try {
        const applied = await hotkeySet(shortcut);
        setAppliedHotkey(applied);
        setError("");
        notify(t("settings.toast.hotkeySet", { shortcut: formatShortcut(applied, platform) }));
      } catch (failure) {
        setError(t("settings.error.hotkeyUnavailable", { error: errorMessage(failure) }));
      }
    },
    [notify, platform, t],
  );

  const restoreDefaultHotkey = useCallback(async () => {
    try {
      const applied = await hotkeySet(DEFAULT_HOTKEY);
      setAppliedHotkey(applied);
      setError("");
      notify(t("settings.toast.hotkeyRestored", { shortcut: formatShortcut(applied, platform) }));
    } catch (failure) {
      setError(t("settings.error.hotkeyRestoreFailed", { error: errorMessage(failure) }));
    }
  }, [notify, platform, t]);

  const updateClipboardPrivacy = useCallback(
    async (next: PrivacyPolicyConfig) => {
      setPrivacy(next);
      setPrivacyError("");
      try {
        const snapshot = await clipPrivacySet(policyFromConfig(next, privacyBase));
        if (next.paused !== privacyPaused) {
          await clipPrivacyPause(next.paused);
        }
        setPrivacyBase(snapshot.policy);
        setPrivacyPaused(next.paused);
        setPrivacy(configFromSnapshot(snapshot, next.authorizedRoots));
      } catch (failure) {
        setPrivacyError(errorMessage(failure));
      }
    },
    [privacyBase, privacyPaused],
  );

  const authorizeRoot = useCallback(
    async (root: string) => {
      try {
        const roots = await fileRootsAdd(root);
        setPrivacy((current) => (current ? { ...current, authorizedRoots: roots } : current));
        await settingsSet(AUTHORIZED_ROOTS_SETTING, JSON.stringify(roots));
        notify(t("settings.toast.rootAuthorized"));
      } catch (failure) {
        setPrivacyError(errorMessage(failure));
      }
    },
    [notify, t],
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
        if (!enabled) notify(t("settings.toast.historyDisabled"));
      } catch (failure) {
        setError(errorMessage(failure));
      }
    },
    [notify, onHistoryChange, t],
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
  }, [editingLink, linkTitle, linkTarget, notify, refresh, savingLink, t]);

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
    [notify, refresh, t],
  );

  const handleRescan = useCallback(async () => {
    if (rescanning) return;
    setRescanning(true);
    try {
      await rescan();
      clearCommandIconCache();
      await refresh();
      notify(t("settings.autoSaved"));
    } catch (failure) {
      setError(errorMessage(failure));
    } finally {
      setRescanning(false);
    }
  }, [notify, refresh, rescanning, t]);

  const appEntries = useMemo<AppCommandEntry[]>(() => {
    return allCommands
      .filter((item) => item.kind === "app" || item.id.startsWith("app:"))
      .map((item) => ({
        id: item.id,
        title: item.title,
        subtitle: item.subtitle,
        alias: aliasMap.get(item.id) ?? null,
        shortcut: hotkeyMap.get(item.id) ?? null,
        conflict: conflictMap.get(item.id) ?? null,
        recent: true,
      }));
  }, [aliasMap, allCommands, conflictMap, hotkeyMap]);

  const overviewEntries = useMemo<OverviewCommandEntry[]>(() => {
    const list: OverviewCommandEntry[] = [];
    const seen = new Set<string>();
    const classify = (id: string, kind?: string): OverviewCommandEntry["group"] => {
      if (kind === "app" || id.startsWith("app:")) return "app";
      if (id === "builtin:clipboard-history" || id === "builtin:clipboard") return "clipboard";
      if (kind === "link" || id.startsWith("link:")) return "quicklinks";
      if (id === "builtin:snippets") return "snippets";
      if (id === "builtin:file-search" || id === "builtin:files") return "files";
      if (id === "builtin:window-layout" || id.startsWith("layout:")) return "window";
      if (id === "builtin:bookmarks") return "bookmarks";
      if (kind === "plugin" || id.startsWith("plugin:")) return "extension";
      return "builtin";
    };
    for (const item of allCommands) {
      if (item.kind === "calculator" || seen.has(item.id)) continue;
      seen.add(item.id);
      list.push({
        id: item.id,
        title: item.title,
        group: classify(item.id, item.kind),
        alias: aliasMap.get(item.id) ?? null,
        shortcut: hotkeyMap.get(item.id) ?? null,
        conflict: conflictMap.get(item.id) ?? null,
      });
    }
    for (const link of links) {
      const commandId = link.id.startsWith("link:") ? link.id : `link:${link.id}`;
      if (seen.has(commandId)) continue;
      seen.add(commandId);
      list.push({
        id: commandId,
        title: link.title,
        group: "quicklinks",
        alias: aliasMap.get(commandId) ?? null,
        shortcut: hotkeyMap.get(commandId) ?? null,
        conflict: conflictMap.get(commandId) ?? null,
      });
    }
    return list;
  }, [aliasMap, allCommands, conflictMap, hotkeyMap, links]);

  const activePlugin = useMemo(
    () => plugins.find((entry) => entry.id === activeExtensionId) ?? plugins[0] ?? null,
    [activeExtensionId, plugins],
  );

  const trimmedNavQuery = navQuery.trim().toLowerCase();
  const searchMatches = useMemo(() => {
    if (!trimmedNavQuery) return [];
    return SETTING_SEARCH_ITEMS.filter((entry) => {
      const label = t(entry.labelKey).toLowerCase();
      const sectionLabel = t(entry.sectionLabelKey).toLowerCase();
      return (
        label.includes(trimmedNavQuery) ||
        sectionLabel.includes(trimmedNavQuery) ||
        entry.keywords.toLowerCase().includes(trimmedNavQuery)
      );
    });
  }, [t, trimmedNavQuery]);

  const activeFilterOptions = useMemo<FilterOption<string>[] | null>(() => {
    if (section === "shortcuts") {
      return [
        { value: "all", label: t("settings.filter.all") },
        { value: "alias", label: t("settings.filter.withAlias") },
        { value: "hotkey", label: t("settings.filter.withHotkey") },
        { value: "conflict", label: t("settings.filter.conflict") },
      ];
    }
    if (section === "apps") {
      return [
        { value: "all", label: t("settings.filter.all") },
        { value: "recent", label: t("settings.filter.recent") },
        { value: "no-alias", label: t("settings.filter.noAlias") },
      ];
    }
    return null;
  }, [section, t]);

  const activeFilterValue = section === "shortcuts" ? shortcutsFilter : appsFilter;

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.isComposing) return;
      if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === "f") {
        event.preventDefault();
        navSearchRef.current?.focus();
        navSearchRef.current?.select();
        return;
      }
      if (isActionShortcut(event)) {
        event.preventDefault();
        event.stopPropagation();
        setFilterOpen(false);
        setActionsOpen((prev) => !prev);
        return;
      }
      if (activeFilterOptions && isFilterShortcut(event)) {
        event.preventDefault();
        event.stopPropagation();
        setActionsOpen(false);
        setFilterOpen((prev) => !prev);
        return;
      }
      if (actionsOpen || filterOpen) return;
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
        const navEntries: Array<{ section: CanonicalSection; extensionId?: string }> = [
          ...ALL_NAV_SECTIONS.map((entry) => ({ section: entry.id })),
          ...plugins.map((plugin) => ({ section: "extension" as const, extensionId: plugin.id })),
        ];
        if (navEntries.length === 0) return;
        event.preventDefault();
        const currentIndex = navEntries.findIndex((entry) =>
          entry.section === "extension"
            ? section === "extension" && activePlugin?.id === entry.extensionId
            : entry.section === section,
        );
        const step = event.key === "ArrowDown" ? 1 : -1;
        const nextIndex =
          currentIndex === -1
            ? 0
            : (currentIndex + step + navEntries.length) % navEntries.length;
        const next = navEntries[nextIndex];
        setSection(next.section);
        if (next.extensionId) setActiveExtensionId(next.extensionId);
        setSelectedRowId(null);
        setError("");
      }
    };
    window.addEventListener("keydown", onKeyDown, true);
    return () => window.removeEventListener("keydown", onKeyDown, true);
  }, [actionsOpen, activeFilterOptions, activePlugin?.id, filterOpen, plugins, section]);

  useEffect(() => {
    const selector =
      section === "extension" && activePlugin
        ? `[data-section="ext:${activePlugin.id}"]`
        : `[data-section="${section}"]`;
    document.querySelector<HTMLElement>(selector)?.scrollIntoView({ block: "nearest" });
  }, [activePlugin, section]);

  const jumpToEntry = useCallback((entry: OverviewCommandEntry) => {
    setError("");
    setSelectedRowId(entry.id);
    if (entry.group === "app") setSection("apps");
    else if (entry.group === "clipboard") setSection("clipboard");
    else if (entry.group === "quicklinks") setSection("quicklinks");
    else if (entry.group === "snippets") setSection("snippets");
    else if (entry.group === "files") setSection("files");
    else if (entry.group === "window") setSection("window");
    else if (entry.group === "bookmarks") setSection("bookmarks");
    else if (entry.group === "extension") {
      const parts = entry.id.split(":");
      if (parts.length >= 2) {
        setActiveExtensionId(parts[1]);
        setSection("extension");
      }
    }
  }, []);

  const panelActions = useMemo<ActionItem[]>(() => {
    const actions: ActionItem[] = [];
    if (section === "shortcuts" && selectedRowId) {
      const match = overviewEntries.find((entry) => entry.id === selectedRowId);
      if (match) {
        actions.push({
          id: "jump",
          title: t("settings.action.goToPage"),
          shortcut: ["↵"],
          section: "primary",
          onSelect: () => jumpToEntry(match),
        });
        if (match.shortcut) {
          actions.push({
            id: "clear-hotkey",
            title: t("settings.action.clearHotkey"),
            destructive: true,
            section: "item",
            onSelect: () => void clearCommandHotkey(match.id),
          });
        }
      }
    }
    if (section === "apps") {
      actions.push({
        id: "rescan",
        title: t("settings.page.apps.rescan"),
        section: "page",
        onSelect: () => void handleRescan(),
      });
    }
    if (section === "general") {
      actions.push({
        id: "restore-hotkey",
        title: t("settings.action.restoreDefaultHotkey"),
        section: "page",
        onSelect: () => void restoreDefaultHotkey(),
      });
    }
    actions.push(
      {
        id: "open-store",
        title: t("settings.extensions.tabStore"),
        section: "page",
        onSelect: () => setSection("store"),
      },
      {
        id: "open-import",
        title: t("settings.extensions.tabImport"),
        section: "page",
        onSelect: () => setSection("import"),
      },
      {
        id: "close-settings",
        title: t("settings.close"),
        shortcut: ["esc"],
        section: "app",
        onSelect: onClose,
      },
    );
    return sortActionsBySection(actions);
  }, [
    clearCommandHotkey,
    handleRescan,
    jumpToEntry,
    onClose,
    overviewEntries,
    restoreDefaultHotkey,
    section,
    selectedRowId,
    t,
  ]);

  const activeMeta = ALL_NAV_SECTIONS.find((entry) => entry.id === section);
  const headerTitle =
    section === "extension"
      ? activePlugin?.id ?? t("settings.nav.extensionsHeading")
      : section === "store"
        ? t("settings.extensions.tabStore")
        : section === "import"
          ? t("settings.extensions.tabImport")
          : activeMeta
            ? t(activeMeta.labelKey)
            : "";
  const headerSubtitle =
    section === "extension"
      ? t("settings.page.extension.subtitle")
      : section === "store"
        ? t("settings.section.store.hint")
        : section === "import"
          ? t("settings.section.import.hint")
          : activeMeta
            ? t(activeMeta.subtitleKey)
            : "";

  const renderNavButton = (entry: SectionMeta) => {
    const active = section === entry.id;
    return (
      <button
        key={entry.id}
        type="button"
        data-section={entry.id}
        aria-current={active ? "true" : undefined}
        className={
          active
            ? "flex w-full items-center gap-2.5 rounded-control bg-accent px-2.5 py-1.5 text-left text-[13px] font-medium text-foreground shadow-[inset_0_0_0_1px_var(--border-strong)]"
            : "flex w-full items-center gap-2.5 rounded-control bg-transparent px-2.5 py-1.5 text-left text-[13px] text-muted-foreground transition-colors hover:bg-elevated hover:text-foreground"
        }
        onClick={() => {
          setSection(entry.id);
          setSelectedRowId(null);
          setError("");
        }}
      >
        <span className={`inline-flex h-5 w-5 shrink-0 items-center justify-center rounded-[6px] text-white ${entry.tileClass}`}>
          <SectionIcon id={entry.id} />
        </span>
        <span className="truncate">{t(entry.labelKey)}</span>
      </button>
    );
  };

  return (
    <div className="relative grid h-full min-h-0 flex-1 grid-cols-[224px_1fr] grid-rows-[1fr_42px]">
      <aside className="row-span-2 flex min-h-0 flex-col gap-1 border-r border-border bg-sunken px-2.5 pt-3 pb-2.5">
        <div className="mb-1.5 px-0.5">
          <Input
            ref={navSearchRef}
            type="search"
            className="h-8 rounded-control bg-background text-[12.5px]"
            value={navQuery}
            onChange={(event) => setNavQuery(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === "Escape" && navQuery) {
                event.preventDefault();
                event.stopPropagation();
                setNavQuery("");
                return;
              }
              if (event.key === "Enter" && searchMatches.length > 0) {
                event.preventDefault();
                setSection(searchMatches[0].section);
                setNavQuery("");
              }
            }}
            placeholder={t("settings.search.placeholder", {
              shortcut: platform === "windows" ? "Ctrl+F" : "⌘F",
            })}
            aria-label={t("settings.search.ariaLabel")}
          />
        </div>

        <nav className="flex min-h-0 flex-1 flex-col gap-0.5 overflow-y-auto" aria-label={t("settings.nav.ariaLabel")}>
          {SYSTEM_SECTIONS.map(renderNavButton)}
          <div className="mx-1.5 my-2 h-px bg-border" aria-hidden="true" />
          {FEATURE_SECTIONS.map(renderNavButton)}
          <div className="mx-1.5 my-2 h-px bg-border" aria-hidden="true" />
          <div className="flex items-center justify-between px-2 pt-0.5 pb-1">
            <span className="text-[10.5px] font-semibold tracking-[0.06em] uppercase text-faint-foreground">
              {t("settings.nav.extensionsHeading")}
            </span>
            <span className="inline-flex items-center gap-0.5">
              <button
                type="button"
                className="rounded px-1 py-0.5 text-[10.5px] text-faint-foreground hover:bg-elevated hover:text-foreground"
                onClick={() => setSection("store")}
                title={t("settings.extensions.tabStore")}
              >
                <Store size={12} aria-hidden="true" />
              </button>
              <button
                type="button"
                className="rounded px-1 py-0.5 text-[10.5px] text-faint-foreground hover:bg-elevated hover:text-foreground"
                onClick={() => setSection("import")}
                title={t("settings.extensions.tabImport")}
              >
                <Download size={12} aria-hidden="true" />
              </button>
            </span>
          </div>
          {plugins.length === 0 ? (
            <button
              type="button"
              className={
                section === "store"
                  ? "flex w-full items-center gap-2.5 rounded-control bg-accent px-2.5 py-1.5 text-left text-[12.5px] font-medium text-foreground shadow-[inset_0_0_0_1px_var(--border-strong)]"
                  : "flex w-full items-center gap-2.5 rounded-control px-2.5 py-1.5 text-left text-[12.5px] text-faint-foreground hover:bg-elevated hover:text-foreground"
              }
              onClick={() => setSection("store")}
            >
              <span className="inline-flex h-5 w-5 shrink-0 items-center justify-center rounded-[6px] bg-gradient-to-br from-purple-500 to-violet-700 text-white">
                <Store size={12} aria-hidden="true" />
              </span>
              <span className="truncate">{t("settings.extensions.tabStore")}</span>
            </button>
          ) : (
            plugins.map((plugin) => {
              const active = section === "extension" && activePlugin?.id === plugin.id;
              return (
                <button
                  key={plugin.id}
                  type="button"
                  data-section={`ext:${plugin.id}`}
                  aria-current={active ? "true" : undefined}
                  className={
                    active
                      ? "flex w-full items-center gap-2.5 rounded-control bg-accent px-2.5 py-1.5 text-left text-[13px] font-medium text-foreground shadow-[inset_0_0_0_1px_var(--border-strong)]"
                      : "flex w-full items-center gap-2.5 rounded-control bg-transparent px-2.5 py-1.5 text-left text-[13px] text-muted-foreground transition-colors hover:bg-elevated hover:text-foreground"
                  }
                  onClick={() => {
                    setActiveExtensionId(plugin.id);
                    setSection("extension");
                    setSelectedRowId(null);
                    setError("");
                  }}
                >
                  <span className="inline-flex h-5 w-5 shrink-0 items-center justify-center rounded-[6px] bg-gradient-to-br from-purple-500 to-violet-700 text-white">
                    <Blocks size={12} aria-hidden="true" />
                  </span>
                  <span className="truncate">{plugin.id}</span>
                </button>
              );
            })
          )}
        </nav>
      </aside>

      <div className="settings-content flex min-h-0 flex-col overflow-y-auto px-6 pt-5 pb-6">
        <header className="mb-4 flex items-start justify-between gap-3 border-b border-border pb-3.5">
          <div className="min-w-0">
            <h1 className="text-[18px] font-semibold tracking-[-0.01em] text-foreground">
              {headerTitle}
            </h1>
            {headerSubtitle ? (
              <p className="mt-0.5 text-[12.5px] text-faint-foreground">
                {headerSubtitle}
              </p>
            ) : null}
          </div>
          <div className="flex shrink-0 items-center gap-2">
            {activeFilterOptions ? (
              <FilterDropdown
                open={filterOpen}
                value={activeFilterValue}
                options={activeFilterOptions}
                ariaLabel={t("filterDropdown.aria")}
                onToggle={() => setFilterOpen((prev) => !prev)}
                onClose={() => setFilterOpen(false)}
                onChange={(next) => {
                  if (section === "shortcuts") setShortcutsFilter(next as ShortcutsFilter);
                  else if (section === "apps") setAppsFilter(next as AppsFilter);
                }}
              />
            ) : null}
            <span className="rounded-control border border-border bg-elevated px-2 py-0.5 text-[11px] text-faint-foreground">
              {t("settings.autoSaved")}
            </span>
          </div>
        </header>

        {trimmedNavQuery ? (
          <div className="mb-4 rounded-[11px] border border-border bg-elevated p-2">
            <div className="px-2 pb-1 text-[10.5px] font-semibold tracking-[0.06em] uppercase text-faint-foreground">
              {t("settings.searchResults.heading")}
            </div>
            {searchMatches.length === 0 ? (
              <div className="px-2 py-3 text-center text-[12px] text-faint-foreground">
                {t("settings.nav.empty")}
              </div>
            ) : (
              <div className="flex flex-col gap-0.5">
                {searchMatches.map((item) => (
                  <button
                    key={`${item.section}:${item.labelKey}`}
                    type="button"
                    className="flex items-center justify-between gap-3 rounded-control px-2 py-1.5 text-left hover:bg-accent"
                    onClick={() => {
                      setSection(item.section);
                      setNavQuery("");
                      setError("");
                    }}
                  >
                    <span className="truncate text-[13px] font-medium text-foreground">
                      {t(item.labelKey)}
                    </span>
                    <span className="shrink-0 text-[11.5px] text-faint-foreground">
                      {t(item.sectionLabelKey)}
                    </span>
                  </button>
                ))}
              </div>
            )}
          </div>
        ) : null}

        {error ? (
          <div className="mb-4 rounded-control border border-destructive/30 bg-destructive/10 px-3 py-2 text-[12px] text-destructive" role="alert">
            {error}
          </div>
        ) : null}

        <ErrorBoundary scope="settings" resetKey={`${section}:${activePlugin?.id ?? ""}`}>
          {section === "general" ? (
            <GeneralPage
              platform={platform}
              theme={theme}
              material={material}
              materialStatus={materialStatus}
              sensitivity={sensitivity}
              historyEnabled={historyEnabled}
              localePreference={localePreference}
              appliedHotkey={appliedHotkey}
              onSaveHotkey={(shortcut) => void saveGlobalHotkey(shortcut)}
              onRestoreDefaultHotkey={() => void restoreDefaultHotkey()}
              changeTheme={changeTheme}
              onMaterialChange={onMaterialChange}
              changeSensitivity={changeSensitivity}
              changeHistoryEnabled={changeHistoryEnabled}
              changeLocale={(value) => void changeLocale(value)}
            />
          ) : null}

          {section === "shortcuts" ? (
            <ShortcutsOverviewPage
              items={overviewEntries}
              filter={shortcutsFilter}
              platform={platform}
              selectedId={selectedRowId}
              onSelect={setSelectedRowId}
              onJump={jumpToEntry}
            />
          ) : null}

          {section === "apps" ? (
            <AppsSettingsPage
              apps={appEntries}
              indexedCount={diagnosticsInfo?.indexSize ?? appEntries.length}
              filter={appsFilter}
              platform={platform}
              selectedId={selectedRowId}
              rescanning={rescanning}
              onSelect={setSelectedRowId}
              onRescan={() => void handleRescan()}
              onSaveAlias={(id, alias) => void saveAlias(id, alias)}
              onClearAlias={(id) => void clearAlias(id)}
              onSaveHotkey={(id, shortcut) => void saveCommandHotkey(id, shortcut)}
              onClearHotkey={(id) => void clearCommandHotkey(id)}
            />
          ) : null}

          {section === "clipboard" ? (
            <ClipboardSettingsPage
              value={privacy ?? configFromSnapshot(null)}
              onUpdate={(next) => void updateClipboardPrivacy(next)}
              error={privacyError}
              platform={platform}
              selectedId={selectedRowId}
              aliasMap={aliasMap}
              hotkeyMap={hotkeyMap}
              conflictMap={conflictMap}
              onSelect={setSelectedRowId}
              onSaveAlias={(id, alias) => void saveAlias(id, alias)}
              onClearAlias={(id) => void clearAlias(id)}
              onSaveHotkey={(id, shortcut) => void saveCommandHotkey(id, shortcut)}
              onClearHotkey={(id) => void clearCommandHotkey(id)}
            />
          ) : null}

          {section === "quicklinks" ? (
            <QuicklinksSettingsPage
              links={links}
              platform={platform}
              selectedId={selectedRowId}
              aliasMap={aliasMap}
              hotkeyMap={hotkeyMap}
              conflictMap={conflictMap}
              linkTitle={linkTitle}
              linkTarget={linkTarget}
              editingLink={editingLink}
              savingLink={savingLink}
              onSelect={setSelectedRowId}
              setLinkTitle={setLinkTitle}
              setLinkTarget={setLinkTarget}
              saveLink={() => void saveLink()}
              editLink={(entry) => {
                setEditingLink(entry);
                setLinkTitle(entry?.title ?? "");
                setLinkTarget(entry?.target ?? "");
                setError("");
              }}
              dropLink={(entry) => void dropLink(entry)}
              onSaveAlias={(id, alias) => void saveAlias(id, alias)}
              onClearAlias={(id) => void clearAlias(id)}
              onSaveHotkey={(id, shortcut) => void saveCommandHotkey(id, shortcut)}
              onClearHotkey={(id) => void clearCommandHotkey(id)}
            />
          ) : null}

          {section === "snippets" ? (
            <SnippetsSettingsPage
              snippets={snippets}
              platform={platform}
              selectedId={selectedRowId}
              aliasMap={aliasMap}
              hotkeyMap={hotkeyMap}
              conflictMap={conflictMap}
              onSelect={setSelectedRowId}
              onSaveAlias={(id, alias) => void saveAlias(id, alias)}
              onClearAlias={(id) => void clearAlias(id)}
              onSaveHotkey={(id, shortcut) => void saveCommandHotkey(id, shortcut)}
              onClearHotkey={(id) => void clearCommandHotkey(id)}
            />
          ) : null}

          {section === "files" ? (
            <FilesSettingsPage
              authorizedRoots={(privacy ?? configFromSnapshot(null)).authorizedRoots}
              onAuthorizeRoot={(root) => void authorizeRoot(root)}
              onRevokeRoot={(root) => void revokeRoot(root)}
              error={privacyError}
              platform={platform}
              selectedId={selectedRowId}
              aliasMap={aliasMap}
              hotkeyMap={hotkeyMap}
              conflictMap={conflictMap}
              onSelect={setSelectedRowId}
              onSaveAlias={(id, alias) => void saveAlias(id, alias)}
              onClearAlias={(id) => void clearAlias(id)}
              onSaveHotkey={(id, shortcut) => void saveCommandHotkey(id, shortcut)}
              onClearHotkey={(id) => void clearCommandHotkey(id)}
            />
          ) : null}

          {section === "window" ? (
            <WindowLayoutSettingsPage
              commands={layoutCommands}
              platform={platform}
              selectedId={selectedRowId}
              aliasMap={aliasMap}
              hotkeyMap={hotkeyMap}
              conflictMap={conflictMap}
              onSelect={setSelectedRowId}
              onSaveAlias={(id, alias) => void saveAlias(id, alias)}
              onClearAlias={(id) => void clearAlias(id)}
              onSaveHotkey={(id, shortcut) => void saveCommandHotkey(id, shortcut)}
              onClearHotkey={(id) => void clearCommandHotkey(id)}
            />
          ) : null}

          {section === "bookmarks" ? (
            <BookmarksSettingsPage
              platform={platform}
              selectedId={selectedRowId}
              aliasMap={aliasMap}
              hotkeyMap={hotkeyMap}
              conflictMap={conflictMap}
              onSelect={setSelectedRowId}
              onSaveAlias={(id, alias) => void saveAlias(id, alias)}
              onClearAlias={(id) => void clearAlias(id)}
              onSaveHotkey={(id, shortcut) => void saveCommandHotkey(id, shortcut)}
              onClearHotkey={(id) => void clearCommandHotkey(id)}
            />
          ) : null}

          {section === "extension" && activePlugin ? (
            <ExtensionDetailPage
              plugin={activePlugin}
              platform={platform}
              selectedId={selectedRowId}
              aliasMap={aliasMap}
              hotkeyMap={hotkeyMap}
              conflictMap={conflictMap}
              onSelect={setSelectedRowId}
              onToggleEnabled={async (id, enabled) => {
                await setPluginEnabled(id, enabled);
                await refresh();
              }}
              onUninstall={async (id) => {
                await uninstallPlugin(id);
                setActiveExtensionId(null);
                setSection("store");
                await refresh();
              }}
              onSaveAlias={(id, alias) => void saveAlias(id, alias)}
              onClearAlias={(id) => void clearAlias(id)}
              onSaveHotkey={(id, shortcut) => void saveCommandHotkey(id, shortcut)}
              onClearHotkey={(id) => void clearCommandHotkey(id)}
              notify={notify}
            />
          ) : null}

          {section === "store" ? (
            <ExtensionStoreView onChanged={() => void refresh()} notify={notify} />
          ) : null}

          {section === "import" ? (
            <ImportPage onImported={() => void refresh()} notify={notify} />
          ) : null}

          {section === "advanced" ? (
            <AdvancedPage diagnosticsInfo={diagnosticsInfo} />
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

      <footer className="col-start-2 flex h-[42px] items-center gap-3.5 border-t border-border bg-elevated px-4 text-[11.5px] text-muted-foreground">
        <span>
          <kbd className="fd-kbd">↑</kbd>
          <kbd className="fd-kbd">↓</kbd> {t("footer.select")}
        </span>
        <span>
          <kbd className="fd-kbd">esc</kbd> {t("footer.back")}
        </span>
        <span className="ml-auto inline-flex items-center gap-2.5 text-[12px] text-muted-foreground">
          <button
            type="button"
            className="inline-flex items-center gap-1.5 rounded-[7px] px-2 py-1 text-[12px] text-muted-foreground transition-colors hover:bg-accent hover:text-foreground"
            onClick={() => setActionsOpen((prev) => !prev)}
          >
            {t("actionPanel.aria")} <kbd className="fd-kbd">{modifier}</kbd>
            <kbd className="fd-kbd">K</kbd>
          </button>
        </span>
      </footer>

      <ActionPanel
        open={actionsOpen}
        title={headerTitle}
        actions={panelActions}
        onClose={() => setActionsOpen(false)}
      />
    </div>
  );
}
