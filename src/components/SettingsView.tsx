import {
  Suspense,
  lazy,
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  useSyncExternalStore,
} from "react";
import {
  ChevronLeft,
  ChevronRight,
  Plus,
  Search,
} from "lucide-react";
import type { ToastStyle } from "../launcher/toasts";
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
  commandsList,
  diagnostics,
  fileRootsAdd,
  fileRootsList,
  fileRootsRemove,
  historyClear,
  hotkeyGet,
  hotkeySet,
  linkAdd,
  linkList,
  linkRemove,
  linkUpdate,
  listPlugins,
  rescan,
  setPluginEnabled,
  settingsGet,
  settingsSet,
  settingsRevealDir,
  appleShortcutsAvailable,
  powertoysStatus,
  bookmarkOpen,
  snippetList,
  storeGetConfig,
  storeFetchRegistry,
  storeInstallRemote,
  storeSearchExtensions,
  toolsStatus,
  uninstallPlugin,
  windowLayoutCommands,
  type PowerToysStatus,
  type StoreExtensionView,
} from "../ipc";
import {
  AUTHORIZED_ROOTS_SETTING,
  DEFAULT_EMOJI_PRIMARY_ACTION,
  DEFAULT_EMOJI_SKIN_TONE,
  DEFAULT_ESCAPE_BEHAVIOR,
  DEFAULT_WINDOW_GAP,
  EMOJI_PINNED_SETTING,
  EMOJI_PRIMARY_ACTION_SETTING,
  EMOJI_RECENT_SETTING,
  EMOJI_SKIN_TONE_SETTING,
  ESCAPE_BEHAVIOR_SETTING,
  HISTORY_SETTING,
  HOTKEY_SETTING,
  LOCALE_SETTING,
  PACKAGES_PROVIDER_SETTING,
  SENSITIVITY_SETTING,
  THEME_SETTING,
  WINDOW_GAP_SETTING,
  formatShortcut,
  parseEmojiList,
  parseEmojiPrimaryAction,
  parseEmojiSkinTone,
  parseEscapeBehavior,
  parseWindowGap,
  validateHotkey,
  validateLink,
  type EmojiPrimaryActionSetting,
  type EmojiSkinToneSetting,
  type EscapeBehavior,
  type Material,
  type Theme,
  type WindowGap,
} from "../settings/settings";
import {
  DARK_THEME_SETTING,
  LIGHT_THEME_SETTING,
  parseDarkThemePreset,
  parseLightThemePreset,
  type DarkThemePreset,
  type LightThemePreset,
} from "../settings/themes";
import {
  detectHotkeyConflict,
  normalizeShortcut,
  type CommandHotkeyBinding,
} from "../settings/commandHotkeys";
import {
  isTextEntryTarget,
  nextContentRowId,
  type SettingsFocusZone,
} from "../settings/contentNavigation";
import { isEditorOpen, subscribeEditorFocus } from "../settings/editorFocus";
import {
  isActionShortcut,
  isFilterShortcut,
  isFindShortcut,
  isShortcutComposing,
  platformModifier,
  sortActionsBySection,
} from "../interaction/contract";
import {
  errorMessage,
  getLocalePreference,
  isLocalePreference,
  translateText,
  useI18n,
  type LocalePreference,
} from "../i18n/i18n";
import { changeLocale as persistLocale } from "../i18n/locale";
import type { MessageKey } from "../locales";
import { configFromSnapshot, policyFromConfig, type PrivacyPolicyConfig } from "../settings/privacyPolicy";
import type {
  AliasView,
  ClipboardPolicy,
  ConfirmRequest,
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
import { ConfirmDialog } from "./ConfirmDialog";
import { ErrorBoundary } from "./ErrorBoundary";
import { FilterDropdown, type FilterOption } from "./FilterDropdown";
import { GeneralPage } from "./settings/GeneralPage";
import { LoadingState } from "./ui/LoadingState";
import { InlineError } from "./ui/InlineError";
import { Artwork, type ArtName } from "./icons/Artwork";
import { FilterGlyph } from "./icons/FilterGlyphs";
import {
  SET_DRAG_TOP,
  SET_DRAG_TOP_WINDOWS,
  SET_EMPTY_HINT,
  SET_FOCUS_RING,
  SET_GROW,
  SET_LABEL,
  SET_LABEL_TITLE,
  SET_MAIN,
  SET_MUTED,
  SET_NAV,
  SET_NAV_BADGE,
  SET_NAV_BUTTON,
  SET_NAV_BUTTONS,
  SET_NAV_ITEM,
  SET_NAV_ITEM_ACTIVE,
  SET_NAV_ITEM_IDLE,
  SET_NAV_LABEL,
  SET_NAV_LABEL_BUTTON,
  SET_NAV_MORE,
  SET_PAGE,
  SET_ROW,
  SET_MARK,
  SET_SCROLL,
  SET_SIDE,
  SET_SIDE_GLASS,
  SET_SIDE_SEARCH,
  SET_SIDE_SEARCH_INPUT,
  SET_SIDE_SEARCH_KBD,
  SET_TOOLBAR,
  SET_TOOLBAR_TITLE,
  SET_WINDOW,
} from "./settings/styles";
import type {
  OverviewCommandEntry,
  ShortcutsFilter,
} from "./settings/ShortcutsOverviewPage";
import type { AppCommandEntry, AppsFilter } from "./settings/AppsSettingsPage";
import { CommandIcon, clearCommandIconCache } from "./settings/CommandIcon";
import type { LayoutCommandSummary } from "./settings/WindowLayoutSettingsPage";

const AboutPage = lazy(() =>
  import("./settings/AboutPage").then((mod) => ({ default: mod.AboutPage })),
);
const AdvancedPage = lazy(() =>
  import("./settings/AdvancedPage").then((mod) => ({ default: mod.AdvancedPage })),
);
const AppsSettingsPage = lazy(() =>
  import("./settings/AppsSettingsPage").then((mod) => ({ default: mod.AppsSettingsPage })),
);
const BookmarksSettingsPage = lazy(() =>
  import("./settings/BookmarksSettingsPage").then((mod) => ({ default: mod.BookmarksSettingsPage })),
);
const BrowserSettingsPage = lazy(() =>
  import("./settings/BrowserSettingsPage").then((mod) => ({ default: mod.BrowserSettingsPage })),
);
const ClipboardSettingsPage = lazy(() =>
  import("./settings/ClipboardSettingsPage").then((mod) => ({ default: mod.ClipboardSettingsPage })),
);
const EmojiSettingsPage = lazy(() =>
  import("./settings/EmojiSettingsPage").then((mod) => ({ default: mod.EmojiSettingsPage })),
);
const AppleShortcutsSettingsPage = lazy(() =>
  import("./settings/AppleShortcutsSettingsPage").then((mod) => ({
    default: mod.AppleShortcutsSettingsPage,
  })),
);
const PowerToysSettingsPage = lazy(() =>
  import("./settings/PowerToysSettingsPage").then((mod) => ({
    default: mod.PowerToysSettingsPage,
  })),
);
const ExtensionDetailPage = lazy(() =>
  import("./settings/ExtensionDetailPage").then((mod) => ({ default: mod.ExtensionDetailPage })),
);
const ExtensionStoreView = lazy(() =>
  import("./ExtensionStoreView").then((mod) => ({ default: mod.ExtensionStoreView })),
);
const FilesSettingsPage = lazy(() =>
  import("./settings/FilesSettingsPage").then((mod) => ({ default: mod.FilesSettingsPage })),
);
const ImportPage = lazy(() =>
  import("./settings/ImportPage").then((mod) => ({ default: mod.ImportPage })),
);
const PackagesSettingsPage = lazy(() =>
  import("./settings/PackagesSettingsPage").then((mod) => ({ default: mod.PackagesSettingsPage })),
);
const PrivacyDataPage = lazy(() =>
  import("./settings/PrivacyDataPage").then((mod) => ({ default: mod.PrivacyDataPage })),
);
const QuicklinksSettingsPage = lazy(() =>
  import("./settings/QuicklinksSettingsPage").then((mod) => ({ default: mod.QuicklinksSettingsPage })),
);
const ShortcutsOverviewPage = lazy(() =>
  import("./settings/ShortcutsOverviewPage").then((mod) => ({ default: mod.ShortcutsOverviewPage })),
);
const SnippetsSettingsPage = lazy(() =>
  import("./settings/SnippetsSettingsPage").then((mod) => ({ default: mod.SnippetsSettingsPage })),
);
const WindowLayoutSettingsPage = lazy(() =>
  import("./settings/WindowLayoutSettingsPage").then((mod) => ({
    default: mod.WindowLayoutSettingsPage,
  })),
);

interface SettingsViewProps {
  standalone?: boolean;
  platform: string;
  section?: Section;
  theme: Theme;
  material: Material;
  materialStatus: MaterialStatus | null;
  onThemeChange: (theme: Theme) => void;
  onMaterialChange: (material: Material) => void;
  onHistoryChange: (enabled: boolean) => void;
  onClose: () => void;
  notify: (message: string, style?: ToastStyle) => void;
}

export type CanonicalSection =
  | "general"
  | "shortcuts"
  | "privacy"
  | "advanced"
  | "about"
  | "apps"
  | "clipboard"
  | "emoji"
  | "apple-shortcuts"
  | "powertoys"
  | "quicklinks"
  | "snippets"
  | "files"
  | "window"
  | "bookmarks"
  | "browser"
  | "packages"
  | "extension"
  | "store"
  | "import";

export type Section =
  | CanonicalSection
  | "commands"
  | "extensions"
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
    id: "privacy",
    labelKey: "settings.nav.privacy",
    subtitleKey: "settings.page.privacy.subtitle",
    keywords: "privacy data import history local 隐私 数据 导入 历史 本机",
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
    id: "emoji",
    labelKey: "settings.nav.emoji",
    subtitleKey: "settings.page.emoji.subtitle",
    keywords: "emoji symbols skin tone paste copy pin 表情 符号 肤色 粘贴 复制 置顶",
    tileClass: "bg-gradient-to-br from-yellow-400 to-amber-500",
    area: "feature",
  },
  {
    id: "apple-shortcuts",
    labelKey: "settings.nav.appleShortcuts",
    subtitleKey: "settings.page.appleShortcuts.subtitle",
    keywords: "apple shortcuts siri automation 快捷指令 苹果 自动化",
    tileClass: "bg-gradient-to-br from-rose-500 to-indigo-500",
    area: "feature",
  },
  {
    id: "powertoys",
    labelKey: "settings.nav.powertoys",
    subtitleKey: "settings.page.powertoys.subtitle",
    keywords: "powertoys light switch dark mode awake microsoft 微软 深浅色 自动切换",
    tileClass: "bg-gradient-to-br from-sky-400 to-blue-600",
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
  {
    id: "browser",
    labelKey: "settings.nav.browser",
    subtitleKey: "settings.page.browser.subtitle",
    keywords: "browser tabs extension companion blocked 浏览器 标签页 扩展 屏蔽",
    tileClass: "bg-gradient-to-br from-sky-500 to-blue-600",
    area: "feature",
  },
  {
    id: "packages",
    labelKey: "settings.nav.packages",
    subtitleKey: "settings.page.packages.subtitle",
    keywords: "packages package manager brew winget scoop choco update upgrade 包管理 包更新 升级",
    tileClass: "bg-gradient-to-br from-green-500 to-emerald-600",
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
  { section: "emoji", labelKey: "settings.page.emoji.primaryActionLabel", sectionLabelKey: "settings.nav.emoji", keywords: "emoji symbols paste copy enter 表情 符号 粘贴 复制 回车" },
  { section: "emoji", labelKey: "settings.page.emoji.skinToneLabel", sectionLabelKey: "settings.nav.emoji", keywords: "emoji skin tone modifier 表情 肤色" },
  { section: "apple-shortcuts", labelKey: "settings.page.appleShortcuts.enableLabel", sectionLabelKey: "settings.nav.appleShortcuts", keywords: "apple shortcuts siri 快捷指令 苹果" },
  { section: "powertoys", labelKey: "settings.page.powertoys.enableLabel", sectionLabelKey: "settings.nav.powertoys", keywords: "powertoys light switch dark mode 深浅色 自动切换" },
  { section: "files", labelKey: "settings.privacy.rootsHeading", sectionLabelKey: "settings.nav.files", keywords: "folder root directory authorize 目录 文件夹 授权" },
  { section: "apps", labelKey: "settings.page.apps.indexedTitle", sectionLabelKey: "settings.nav.apps", keywords: "apps rescan index 应用 索引 重新扫描" },
  { section: "packages", labelKey: "settings.page.packages.providerLabel", sectionLabelKey: "settings.nav.packages", keywords: "packages provider brew winget scoop choco 包管理 包管理器" },
  { section: "quicklinks", labelKey: "settings.links.addHeading", sectionLabelKey: "settings.nav.quicklinks", keywords: "quicklink add create 快捷链接 新增 创建" },
  { section: "snippets", labelKey: "settings.page.snippets.listHeading", sectionLabelKey: "settings.nav.snippets", keywords: "snippet keyword 片段 关键词" },
  { section: "advanced", labelKey: "settings.about.runtime", sectionLabelKey: "settings.section.advanced.label", keywords: "runtime node 运行时" },
  { section: "advanced", labelKey: "settings.about.pluginDir", sectionLabelKey: "settings.section.advanced.label", keywords: "plugin dir 插件 目录" },
  { section: "about", labelKey: "settings.about.version", sectionLabelKey: "settings.section.about.label", keywords: "version platform 关于 版本 平台" },
];

function isSectionAvailableOnPlatform(id: CanonicalSection, platform: string): boolean {
  if (id === "apple-shortcuts") return platform === "macos";
  if (id === "powertoys") return platform === "windows";
  return true;
}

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
      return "privacy";
    case "privacy":
      return "privacy";
    default:
      return requested;
  }
}

/** The artwork of a settings section. */
function sectionArt(id: CanonicalSection): ArtName {
  switch (id) {
    case "general":
      return "general";
    case "shortcuts":
      return "shortcuts";
    case "privacy":
      return "privacy";
    case "advanced":
      return "advanced";
    case "about":
      return "about";
    case "apps":
      return "apps";
    case "clipboard":
      return "clipboard";
    case "emoji":
      return "emoji";
    case "apple-shortcuts":
      return "apple-shortcuts";
    case "powertoys":
      return "powertoys";
    case "quicklinks":
      return "quicklinks";
    case "snippets":
      return "snippets";
    case "files":
      return "files";
    case "window":
      return "layout";
    case "bookmarks":
      return "bookmarks";
    case "browser":
      return "browser";
    case "packages":
      return "packages";
    case "store":
      return "store";
    case "import":
      return "import";
    default:
      return "generic";
  }
}

function renderHighlightedLabel(text: string, query: string) {
  const needle = query.trim();
  if (!needle) return text;
  const idx = text.toLowerCase().indexOf(needle.toLowerCase());
  if (idx === -1) return text;
  return (
    <>
      {text.slice(0, idx)}
      <mark className={SET_MARK}>{text.slice(idx, idx + needle.length)}</mark>
      {text.slice(idx + needle.length)}
    </>
  );
}

interface NavHistoryEntry {
  section: CanonicalSection;
  extensionId: string | null;
}

const TOOLBAR_TITLE_SECTIONS = new Set<CanonicalSection>([
  "general",
  "shortcuts",
  "advanced",
  "about",
]);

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
  const { preference: localePreference, loadLocale, t } = useI18n();
  const [section, setSection] = useState<CanonicalSection>(() => resolveRoute(requestedSection));
  const [activeExtensionId, setActiveExtensionId] = useState<string | null>(null);
  const [navHistory, setNavHistory] = useState<NavHistoryEntry[]>(() => [
    { section: resolveRoute(requestedSection), extensionId: null },
  ]);
  const [navPos, setNavPos] = useState(0);
  const [navQuery, setNavQuery] = useState("");
  const navSearchRef = useRef<HTMLInputElement>(null);
  const scrollRef = useRef<HTMLDivElement>(null);
  const pageRef = useRef<HTMLDivElement>(null);
  const pendingScrollRowId = useRef<string | null>(null);
  const navSearchTimer = useRef<number | null>(null);

  const [selectedRowId, setSelectedRowId] = useState<string | null>(null);
  const [focusZone, setFocusZone] = useState<SettingsFocusZone>("nav");
  const editorOpen = useSyncExternalStore(subscribeEditorFocus, isEditorOpen, isEditorOpen);
  const editorWasOpen = useRef(false);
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
  const [escapeBehavior, setEscapeBehavior] = useState<EscapeBehavior>(DEFAULT_ESCAPE_BEHAVIOR);
  const [windowGap, setWindowGap] = useState<WindowGap>(DEFAULT_WINDOW_GAP);
  const [emojiSkinTone, setEmojiSkinTone] = useState<EmojiSkinToneSetting>(DEFAULT_EMOJI_SKIN_TONE);
  const [emojiPrimaryAction, setEmojiPrimaryAction] = useState<EmojiPrimaryActionSetting>(
    DEFAULT_EMOJI_PRIMARY_ACTION,
  );
  const [emojiPinned, setEmojiPinned] = useState<string[]>([]);
  const [emojiRecent, setEmojiRecent] = useState<string[]>([]);
  const [appleShortcutsEnabled, setAppleShortcutsEnabled] = useState(true);
  const [appleShortcutsAvailableState, setAppleShortcutsAvailableState] = useState(false);
  const [powerToysEnabled, setPowerToysEnabled] = useState(false);
  const [powerToysStatusState, setPowerToysStatusState] = useState<PowerToysStatus | null>(null);
  const [packagesProvider, setPackagesProvider] = useState("auto");
  const [historyEnabled, setHistoryEnabled] = useState(true);
  const [lightThemePreset, setLightThemePreset] = useState<LightThemePreset>("default");
  const [darkThemePreset, setDarkThemePreset] = useState<DarkThemePreset>("default");
  const [diagnosticsInfo, setDiagnosticsInfo] = useState<Diagnostics | null>(null);
  const [appliedHotkey, setAppliedHotkey] = useState("");
  const [rescanning, setRescanning] = useState(false);
  const [linkTitle, setLinkTitle] = useState("");
  const [linkTarget, setLinkTarget] = useState("");
  const [editingLink, setEditingLink] = useState<LinkView | null>(null);
  const [addingLink, setAddingLink] = useState(false);
  const [duplicatingLink, setDuplicatingLink] = useState(false);
  const [savingLink, setSavingLink] = useState(false);
  const [error, setError] = useState("");
  const [privacy, setPrivacy] = useState<PrivacyPolicyConfig | null>(null);
  const [privacyBase, setPrivacyBase] = useState<ClipboardPolicy | null>(null);
  const [privacyPaused, setPrivacyPaused] = useState(false);
  const [privacyError, setPrivacyError] = useState("");
  const [filesTruncated, setFilesTruncated] = useState(false);
  const [availableUpdates, setAvailableUpdates] = useState<Map<string, StoreExtensionView>>(
    () => new Map(),
  );
  const [pendingConfirm, setPendingConfirm] = useState<{
    request: ConfirmRequest;
    onConfirm: () => void | Promise<void>;
  } | null>(null);

  useEffect(() => {
    const nextSection = resolveRoute(requestedSection);
    setSection(nextSection);
    setSelectedRowId(null);
    setFocusZone("nav");
    setActionsOpen(false);
    setFilterOpen(false);
  }, [requestedSection]);

  useEffect(() => {
    return onPluginPreferencesRequest((extensionId) => {
      setActiveExtensionId(extensionId);
      setSection("extension");
      setSelectedRowId(null);
      setFocusZone("nav");
    });
  }, []);

  const navigateTo = useCallback(
    (nextSection: CanonicalSection, extId: string | null = null, push = true) => {
      setSection(nextSection);
      setActiveExtensionId(extId);
      setSelectedRowId(null);
      setFocusZone("nav");
      setError("");
      if (push) {
        setNavHistory((prev) => {
          const current = prev[navPos];
          if (current && current.section === nextSection && current.extensionId === extId) {
            return prev;
          }
          const next = [...prev.slice(0, navPos + 1), { section: nextSection, extensionId: extId }];
          setNavPos(next.length - 1);
          return next;
        });
      }
      if (scrollRef.current) {
        scrollRef.current.scrollTop = 0;
      }
    },
    [navPos],
  );

  const goBack = useCallback(() => {
    if (navPos <= 0) return;
    const nextPos = navPos - 1;
    const target = navHistory[nextPos];
    setNavPos(nextPos);
    navigateTo(target.section, target.extensionId, false);
  }, [navHistory, navPos, navigateTo]);

  const goForward = useCallback(() => {
    if (navPos >= navHistory.length - 1) return;
    const nextPos = navPos + 1;
    const target = navHistory[nextPos];
    setNavPos(nextPos);
    navigateTo(target.section, target.extensionId, false);
  }, [navHistory, navPos, navigateTo]);

  const isWindows = platform === "windows";
  const shortcutHint = isWindows ? "Ctrl F" : "⌘F";

  const handleRevealDir = useCallback(
    async (target: "plugins" | "data") => {
      try {
        await settingsRevealDir(target);
      } catch (failure) {
        notify(errorMessage(failure), "error");
      }
    },
    [notify],
  );

  const handleClearHistory = useCallback(async () => {
    try {
      await historyClear();
      notify(t("settings.advanced.historyCleared"), "success");
    } catch (failure) {
      notify(errorMessage(failure), "error");
    }
  }, [notify, t]);

  const requestClearHistory = useCallback(() => {
    setPendingConfirm({
      request: {
        sessionId: "settings",
        callId: 1,
        title: t("settings.advanced.clearHistoryTitle"),
        message: t("settings.advanced.clearHistoryConfirmMessage"),
        primaryTitle: t("settings.advanced.clearHistoryConfirm"),
        primaryStyle: "destructive",
        dismissTitle: t("common.cancel"),
      },
      onConfirm: handleClearHistory,
    });
  }, [handleClearHistory, t]);

  const handleResetSettings = useCallback(async () => {
    try {
      await Promise.all([
        settingsSet(THEME_SETTING, "auto"),
        settingsSet(LIGHT_THEME_SETTING, "default"),
        settingsSet(DARK_THEME_SETTING, "default"),
        settingsSet(SENSITIVITY_SETTING, "medium"),
        settingsSet(ESCAPE_BEHAVIOR_SETTING, DEFAULT_ESCAPE_BEHAVIOR),
        settingsSet(WINDOW_GAP_SETTING, DEFAULT_WINDOW_GAP),
        settingsSet(EMOJI_SKIN_TONE_SETTING, DEFAULT_EMOJI_SKIN_TONE),
        settingsSet(EMOJI_PRIMARY_ACTION_SETTING, DEFAULT_EMOJI_PRIMARY_ACTION),
        settingsSet(HISTORY_SETTING, "true"),
        hotkeySet(DEFAULT_HOTKEY),
      ]);
      onThemeChange("auto");
      setLightThemePreset("default");
      setDarkThemePreset("default");
      onMaterialChange("glass");
      setSensitivity("medium");
      setEscapeBehavior(DEFAULT_ESCAPE_BEHAVIOR);
      setWindowGap(DEFAULT_WINDOW_GAP);
      setEmojiSkinTone(DEFAULT_EMOJI_SKIN_TONE);
      setEmojiPrimaryAction(DEFAULT_EMOJI_PRIMARY_ACTION);
      setHistoryEnabled(true);
      onHistoryChange(true);
      setAppliedHotkey(DEFAULT_HOTKEY);
      notify(t("settings.advanced.resetDone"), "success");
    } catch (failure) {
      notify(errorMessage(failure), "error");
    }
  }, [notify, onHistoryChange, onMaterialChange, onThemeChange, t]);

  const requestResetSettings = useCallback(() => {
    setPendingConfirm({
      request: {
        sessionId: "settings",
        callId: 2,
        title: t("settings.advanced.resetTitle"),
        message: t("settings.advanced.resetConfirmMessage"),
        primaryTitle: t("settings.advanced.resetConfirm"),
        primaryStyle: "destructive",
        dismissTitle: t("common.cancel"),
      },
      onConfirm: handleResetSettings,
    });
  }, [handleResetSettings, t]);

  const refreshAvailableUpdates = useCallback(async (installed: LocalPlugin[]) => {
    if (installed.length === 0) {
      setAvailableUpdates(new Map());
      return;
    }
    try {
      const config = await storeGetConfig();
      if (!config.defaultRegistryUrl.startsWith("https://")) return;
      const registryJson = await storeFetchRegistry(config.defaultRegistryUrl);
      const results = await storeSearchExtensions(registryJson);
      const next = new Map<string, StoreExtensionView>();
      for (const entry of results) {
        if (entry.status === "update_available") {
          next.set(entry.extension.id, entry);
        }
      }
      setAvailableUpdates(next);
    } catch (failure) {
      console.warn("[settings] Failed to check extension updates", failure);
    }
  }, []);

  const loadPrivacy = useCallback(async () => {
    try {
      const [snapshot, stored, live, status] = await Promise.all([
        clipPrivacyGet(),
        settingsGet(AUTHORIZED_ROOTS_SETTING),
        fileRootsList(),
        toolsStatus().catch(() => null),
      ]);
      let roots = live;
      let truncated = Boolean(status?.truncated);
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
            const refreshed = await toolsStatus().catch(() => null);
            if (refreshed) truncated = Boolean(refreshed.truncated);
          }
        } catch {
          // ignore damaged setting
        }
      }
      setPrivacyBase(snapshot.policy);
      setPrivacyPaused(snapshot.paused === true);
      setPrivacy(configFromSnapshot(snapshot, roots));
      setFilesTruncated(truncated);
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
        storedEscapeBehavior,
        storedWindowGap,
        storedEmojiSkinTone,
        storedEmojiPrimaryAction,
        storedEmojiPinned,
        storedEmojiRecent,
        storedTheme,
        storedLightThemePreset,
        storedDarkThemePreset,
        storedHistory,
        storedLocale,
        storedPackagesProvider,
        info,
      ] = await Promise.all([
        linkList(),
        aliasList().catch(() => [] as AliasView[]),
        commandHotkeysList().catch(() => [] as CommandHotkeyBinding[]),
        commandsList().catch(() => [] as SearchResult[]),
        listPlugins().catch(() => [] as LocalPlugin[]),
        snippetList().catch(() => [] as Snippet[]),
        windowLayoutCommands().catch(() => []),
        settingsGet(SENSITIVITY_SETTING),
        settingsGet(ESCAPE_BEHAVIOR_SETTING),
        settingsGet(WINDOW_GAP_SETTING),
        settingsGet(EMOJI_SKIN_TONE_SETTING),
        settingsGet(EMOJI_PRIMARY_ACTION_SETTING),
        settingsGet(EMOJI_PINNED_SETTING),
        settingsGet(EMOJI_RECENT_SETTING),
        settingsGet(THEME_SETTING),
        settingsGet(LIGHT_THEME_SETTING),
        settingsGet(DARK_THEME_SETTING),
        settingsGet(HISTORY_SETTING),
        settingsGet(LOCALE_SETTING),
        settingsGet(PACKAGES_PROVIDER_SETTING),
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
      setEscapeBehavior(parseEscapeBehavior(storedEscapeBehavior));
      setWindowGap(parseWindowGap(storedWindowGap));
      setEmojiSkinTone(parseEmojiSkinTone(storedEmojiSkinTone));
      setEmojiPrimaryAction(parseEmojiPrimaryAction(storedEmojiPrimaryAction));
      setEmojiPinned(parseEmojiList(storedEmojiPinned, 64));
      setEmojiRecent(parseEmojiList(storedEmojiRecent, 48));
      if (storedTheme === "light" || storedTheme === "dark" || storedTheme === "auto") {
        onThemeChange(storedTheme);
      }
      setLightThemePreset(parseLightThemePreset(storedLightThemePreset));
      setDarkThemePreset(parseDarkThemePreset(storedDarkThemePreset));
      if (isLocalePreference(storedLocale) && storedLocale !== getLocalePreference()) {
        void loadLocale(storedLocale);
      }
      if (storedPackagesProvider) {
        setPackagesProvider(storedPackagesProvider);
      }
      const effective = (await settingsGet(HOTKEY_SETTING)) ?? (await hotkeyGet());
      setAppliedHotkey(effective);
    } catch (failure) {
      setError(errorMessage(failure));
    }
  }, [loadLocale, onThemeChange]);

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
      const trimmed = alias.trim();
      const previousAlias = aliasMap.get(commandId);
      try {
        await aliasApply(
          trimmed,
          commandId,
          previousAlias ? commandId : undefined,
          previousAlias,
        );
        setError("");
        await refresh();
        notify(t("settings.autoSaved"), "success");
      } catch (failure) {
        setError(errorMessage(failure));
      }
    },
    [aliasMap, notify, refresh, t],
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
        notify(t("settings.autoSaved"), "success");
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
        notify(
          t("settings.toast.hotkeySet", { shortcut: formatShortcut(applied, platform) }),
          "success",
        );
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
      notify(
        t("settings.toast.hotkeyRestored", { shortcut: formatShortcut(applied, platform) }),
        "success",
      );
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
        void toolsStatus()
          .then((status) => setFilesTruncated(Boolean(status.truncated)))
          .catch(() => undefined);
        notify(t("settings.toast.rootAuthorized"), "success");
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
      void toolsStatus()
        .then((status) => setFilesTruncated(Boolean(status.truncated)))
        .catch(() => undefined);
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

  const changeLightThemePreset = useCallback(async (value: LightThemePreset) => {
    setLightThemePreset(value);
    try {
      await settingsSet(LIGHT_THEME_SETTING, value);
    } catch (failure) {
      setError(errorMessage(failure));
    }
  }, []);

  const changeDarkThemePreset = useCallback(async (value: DarkThemePreset) => {
    setDarkThemePreset(value);
    try {
      await settingsSet(DARK_THEME_SETTING, value);
    } catch (failure) {
      setError(errorMessage(failure));
    }
  }, []);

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

  const changeEscapeBehavior = useCallback(async (value: EscapeBehavior) => {
    setEscapeBehavior(value);
    try {
      await settingsSet(ESCAPE_BEHAVIOR_SETTING, value);
    } catch (failure) {
      setError(errorMessage(failure));
    }
  }, []);

  const changeWindowGap = useCallback(async (value: WindowGap) => {
    setWindowGap(value);
    try {
      await settingsSet(WINDOW_GAP_SETTING, value);
    } catch (failure) {
      setError(errorMessage(failure));
    }
  }, []);

  const changeEmojiSkinTone = useCallback(async (value: EmojiSkinToneSetting) => {
    setEmojiSkinTone(value);
    try {
      await settingsSet(EMOJI_SKIN_TONE_SETTING, value);
    } catch (failure) {
      setError(errorMessage(failure));
    }
  }, []);

  const changeEmojiPrimaryAction = useCallback(async (value: EmojiPrimaryActionSetting) => {
    setEmojiPrimaryAction(value);
    try {
      await settingsSet(EMOJI_PRIMARY_ACTION_SETTING, value);
    } catch (failure) {
      setError(errorMessage(failure));
    }
  }, []);

  const clearEmojiRecent = useCallback(async () => {
    setEmojiRecent([]);
    try {
      await settingsSet(EMOJI_RECENT_SETTING, "[]");
      notify(t("settings.page.emoji.recentCleared"), "success");
    } catch (failure) {
      setError(errorMessage(failure));
    }
  }, [notify, t]);

  const clearEmojiPinned = useCallback(async () => {
    setEmojiPinned([]);
    try {
      await settingsSet(EMOJI_PINNED_SETTING, "[]");
      notify(t("settings.page.emoji.pinnedCleared"), "success");
    } catch (failure) {
      setError(errorMessage(failure));
    }
  }, [notify, t]);

  useEffect(() => {
    let cancelled = false;
    void Promise.all([
      settingsGet("apple_shortcuts.enabled").catch(() => null),
      settingsGet("powertoys.enabled").catch(() => null),
      appleShortcutsAvailable().catch(() => false),
      powertoysStatus().catch(() => null),
    ]).then(([scEnabled, ptEnabled, scAvail, ptStatus]) => {
      if (cancelled) return;
      if (scEnabled !== null) setAppleShortcutsEnabled(scEnabled !== "false");
      if (ptEnabled !== null) setPowerToysEnabled(ptEnabled === "true");
      setAppleShortcutsAvailableState(Boolean(scAvail));
      if (ptStatus) setPowerToysStatusState(ptStatus);
    });
    return () => {
      cancelled = true;
    };
  }, []);

  const changeAppleShortcutsEnabled = useCallback(async (next: boolean) => {
    setAppleShortcutsEnabled(next);
    try {
      await settingsSet("apple_shortcuts.enabled", next ? "true" : "false");
    } catch (failure) {
      setError(errorMessage(failure));
    }
  }, []);

  const changePowerToysEnabled = useCallback(
    async (next: boolean) => {
      if (next && !powerToysStatusState?.installed) {
        setPowerToysEnabled(false);
        notify(t("settings.page.powertoys.installFirstNotice"), "info");
        return;
      }
      setPowerToysEnabled(next);
      try {
        await settingsSet("powertoys.enabled", next ? "true" : "false");
      } catch (failure) {
        setError(errorMessage(failure));
      }
    },
    [notify, powerToysStatusState?.installed, t],
  );

  const redetectPowerToys = useCallback(async () => {
    try {
      const next = await powertoysStatus();
      setPowerToysStatusState(next);
      notify(
        next.installed
          ? t("settings.page.powertoys.detectedNotice")
          : t("settings.page.powertoys.notDetectedNotice"),
        next.installed ? "success" : "info",
      );
    } catch (failure) {
      setError(errorMessage(failure));
    }
  }, [notify, t]);

  const openPowerToysDownload = useCallback((url: string) => {
    void bookmarkOpen(url).catch((failure) => setError(errorMessage(failure)));
  }, []);

  const changePackagesProvider = useCallback(async (value: string) => {
    setPackagesProvider(value);
    try {
      await settingsSet(PACKAGES_PROVIDER_SETTING, value);
    } catch (failure) {
      setError(errorMessage(failure));
    }
  }, []);

  const changeLocale = useCallback(
    async (value: LocalePreference) => {
      try {
        await persistLocale(value);
      } catch (failure) {
        setError(errorMessage(failure));
      }
    },
    [],
  );

  const saveLink = useCallback(async (nextTitle?: string, nextTarget?: string) => {
    if (savingLink) return;
    const effectiveTitle = nextTitle ?? linkTitle;
    const effectiveTarget = nextTarget ?? linkTarget;
    const validation = validateLink(effectiveTitle, effectiveTarget);
    if (!validation.ok) {
      setError(validation.message);
      return;
    }
    setSavingLink(true);
    try {
      if (editingLink) {
        await linkUpdate(editingLink.id, effectiveTitle.trim(), effectiveTarget.trim());
        notify(t("settings.toast.linkUpdated"), "success");
      } else {
        await linkAdd(effectiveTitle.trim(), effectiveTarget.trim());
        notify(t("settings.toast.linkAdded"), "success");
      }
      setLinkTitle("");
      setLinkTarget("");
      setEditingLink(null);
      setAddingLink(false);
      setDuplicatingLink(false);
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
        notify(t("settings.toast.linkRemoved"), "success");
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
      notify(t("settings.autoSaved"), "success");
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
    const linkTargetMap = new Map<string, string>();
    for (const link of links) {
      const commandId = link.id.startsWith("link:") ? link.id : `link:${link.id}`;
      linkTargetMap.set(commandId, link.target);
    }
    const classify = (id: string, kind?: string): OverviewCommandEntry["group"] => {
      if (kind === "app" || id.startsWith("app:")) return "app";
      if (id === "builtin:clipboard-history" || id === "builtin:clipboard") return "clipboard";
      if (kind === "link" || id.startsWith("link:")) return "quicklinks";
      if (id === "builtin:snippets") return "snippets";
      if (id === "builtin:file-search" || id === "builtin:files") return "files";
      if (id === "builtin:window-layout" || id.startsWith("layout:")) return "window";
      if (id === "builtin:bookmarks") return "bookmarks";
      if (id === "builtin:browser" || id === "builtin:install-browser-extension") return "browser";
      if (kind === "plugin" || id.startsWith("plugin:")) return "extension";
      return "builtin";
    };
    for (const item of allCommands) {
      if (item.kind === "calculator" || seen.has(item.id)) continue;
      seen.add(item.id);
      const group = classify(item.id, item.kind);
      list.push({
        id: item.id,
        title: item.title,
        group,
        target: group === "quicklinks" ? (linkTargetMap.get(item.id) ?? item.subtitle ?? undefined) : undefined,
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
        target: link.target,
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

  // Picking a row of the page hands the keyboard over to the page. The
  // navigation keeps it until then.
  const handleRowSelect = useCallback((id: string) => {
    setSelectedRowId(id);
    setFocusZone("content");
  }, []);

  const moveContentSelection = useCallback(
    (step: number) => {
      const container = pageRef.current;
      if (!container) return;
      const rows = Array.from(container.querySelectorAll<HTMLElement>("[data-row-id]")).filter(
        (row) => (row.dataset.rowId ?? "").length > 0,
      );
      const rowIds = rows.map((row) => row.dataset.rowId ?? "");
      const nextId = nextContentRowId(rowIds, selectedRowId, step);
      if (!nextId) return;
      setSelectedRowId(nextId);
      const nextIndex = rowIds.indexOf(nextId);
      rows[nextIndex]?.scrollIntoView({ block: "nearest" });
    },
    [selectedRowId],
  );

  const searchMatches = useMemo(() => {
    if (!trimmedNavQuery) return [];
    return SETTING_SEARCH_ITEMS.filter((entry) => {
      if (!isSectionAvailableOnPlatform(entry.section, platform)) return false;
      const label = t(entry.labelKey).toLowerCase();
      const sectionLabel = t(entry.sectionLabelKey).toLowerCase();
      return (
        label.includes(trimmedNavQuery) ||
        sectionLabel.includes(trimmedNavQuery) ||
        entry.keywords.toLowerCase().includes(trimmedNavQuery)
      );
    });
  }, [platform, t, trimmedNavQuery]);

  const activeFilterOptions = useMemo<FilterOption<string>[] | null>(() => {
    if (section === "shortcuts") {
      return [
        { value: "all", label: t("settings.filter.all"), iconNode: <FilterGlyph name="all" /> },
        {
          value: "alias",
          label: t("settings.filter.withAlias"),
          iconNode: <FilterGlyph name="tag" />,
        },
        {
          value: "hotkey",
          label: t("settings.filter.withHotkey"),
          iconNode: <FilterGlyph name="keyboard" />,
        },
        {
          value: "conflict",
          label: t("settings.filter.conflict"),
          iconNode: <FilterGlyph name="warning" />,
        },
      ];
    }
    if (section === "apps") {
      return [
        { value: "all", label: t("settings.filter.all"), iconNode: <FilterGlyph name="all" /> },
        {
          value: "recent",
          label: t("settings.filter.recent"),
          iconNode: <FilterGlyph name="clock" />,
        },
        {
          value: "no-alias",
          label: t("settings.filter.noAlias"),
          iconNode: <FilterGlyph name="tagOff" />,
        },
      ];
    }
    return null;
  }, [section, t]);

  const activeFilterValue = section === "shortcuts" ? shortcutsFilter : appsFilter;

  useEffect(() => {
    // An editor that closes hands the keyboard back to the page it belongs
    // to, so the arrows walk the rows again.
    if (editorWasOpen.current && !editorOpen) {
      setFocusZone("content");
    }
    editorWasOpen.current = editorOpen;
  }, [editorOpen]);

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (isShortcutComposing(event)) return;
      if (isFindShortcut(event)) {
        event.preventDefault();
        navSearchRef.current?.focus();
        navSearchRef.current?.select();
        return;
      }
      if (editorOpen) return;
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
      if (focusZone === "content") {
        // The page owns the keyboard once a row of it has been picked. A
        // text field or a running hotkey recorder keeps it for itself.
        if (event.defaultPrevented) return;
        const target = event.target as HTMLElement | null;
        if (isTextEntryTarget(target)) return;
        if (event.key === "Escape") {
          event.preventDefault();
          event.stopPropagation();
          setFocusZone("nav");
          return;
        }
        if (event.key === "ArrowDown" || event.key === "ArrowUp") {
          event.preventDefault();
          event.stopPropagation();
          moveContentSelection(event.key === "ArrowDown" ? 1 : -1);
        }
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
        setFocusZone("nav");
        setError("");
      }
    };
    window.addEventListener("keydown", onKeyDown, true);
    return () => window.removeEventListener("keydown", onKeyDown, true);
  }, [
    actionsOpen,
    activeFilterOptions,
    activePlugin?.id,
    editorOpen,
    filterOpen,
    focusZone,
    moveContentSelection,
    plugins,
    section,
  ]);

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
    setFocusZone("content");
    if (entry.group === "app") setSection("apps");
    else if (entry.group === "clipboard") setSection("clipboard");
    else if (entry.group === "quicklinks") setSection("quicklinks");
    else if (entry.group === "snippets") setSection("snippets");
    else if (entry.group === "files") setSection("files");
    else if (entry.group === "window") setSection("window");
    else if (entry.group === "bookmarks") setSection("bookmarks");
    else if (entry.group === "browser") setSection("browser");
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
          icon: "jump",
          title: t("settings.action.goToPage"),
          shortcut: ["↵"],
          section: "primary",
          onSelect: () => jumpToEntry(match),
        });
        if (match.shortcut) {
          actions.push({
            id: "clear-hotkey",
            icon: "clear",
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
        icon: "refresh",
        title: t("settings.page.apps.rescan"),
        section: "page",
        onSelect: () => void handleRescan(),
      });
    }
    if (section === "quicklinks") {
      const selectedLink = selectedRowId
        ? links.find((entry) => {
            const commandId = entry.id.startsWith("link:") ? entry.id : `link:${entry.id}`;
            return commandId === selectedRowId;
          }) ?? null
        : null;
      if (selectedLink) {
        actions.push(
          {
            id: "quicklink-edit",
            icon: "edit",
            title: t("settings.links.editHeading"),
            shortcut: ["↵"],
            section: "primary",
            onSelect: () => {
              setAddingLink(false);
              setDuplicatingLink(false);
              setEditingLink(selectedLink);
              setLinkTitle(selectedLink.title);
              setLinkTarget(selectedLink.target);
              setError("");
            },
          },
          {
            id: "quicklink-duplicate",
            icon: "duplicate",
            title: t("action.duplicateLink"),
            shortcut: [platformModifier(platform), "D"],
            section: "item",
            onSelect: () => {
              setEditingLink(null);
              setDuplicatingLink(true);
              setLinkTitle(selectedLink.title);
              setLinkTarget(selectedLink.target);
              setAddingLink(true);
              setError("");
            },
          },
          {
            id: "quicklink-copy",
            icon: "link",
            title: t("settings.links.action.copyUrl"),
            section: "item",
            onSelect: () => {
              void navigator.clipboard
                ?.writeText(selectedLink.target)
                .then(() => notify(t("settings.links.copied"), "success"))
                .catch((failure) => {
                  console.error("[settings] copy quicklink failed:", failure);
                  notify(t("error.unknown"), "error");
                });
            },
          },
          {
            id: "quicklink-delete",
            icon: "remove",
            title: t("common.delete"),
            destructive: true,
            section: "item",
            onSelect: () => void dropLink(selectedLink),
          },
        );
      }
      actions.push({
        id: "quicklink-new",
        icon: "add",
        title: t("settings.links.action.new"),
        section: "page",
        onSelect: () => {
          setEditingLink(null);
          setDuplicatingLink(false);
          setLinkTitle("");
          setLinkTarget("");
          setAddingLink(true);
          setError("");
        },
      });
    }
    if (section === "general") {
      actions.push({
        id: "restore-hotkey",
        icon: "restore",
        title: t("settings.action.restoreDefaultHotkey"),
        section: "page",
        onSelect: () => void restoreDefaultHotkey(),
      });
    }
    actions.push(
      {
        id: "open-store",
        icon: "store",
        title: t("settings.extensions.tabStore"),
        section: "page",
        onSelect: () => setSection("store"),
      },
      {
        id: "open-import",
        icon: "install",
        title: t("settings.extensions.tabImport"),
        section: "page",
        onSelect: () => setSection("import"),
      },
      {
        id: "close-settings",
        icon: "close",
        title: t("settings.close"),
        shortcut: ["esc"],
        section: "app",
        onSelect: onClose,
      },
    );
    return sortActionsBySection(actions);
  }, [
    clearCommandHotkey,
    dropLink,
    handleRescan,
    jumpToEntry,
    links,
    notify,
    onClose,
    overviewEntries,
    platform,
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
  const toolbarTitle = TOOLBAR_TITLE_SECTIONS.has(section) && activeMeta ? t(activeMeta.labelKey) : "";

  const scrollToRow = useCallback((rowId: string, smooth = true) => {
    const container = scrollRef.current;
    if (!container) return false;
    const rows = container.querySelectorAll<HTMLElement>("[data-row-id]");
    for (const row of rows) {
      if (row.dataset.rowId === rowId) {
        const containerRect = container.getBoundingClientRect();
        const rowRect = row.getBoundingClientRect();
        const margin = 56;
        const alreadyVisible =
          rowRect.top >= containerRect.top + margin &&
          rowRect.bottom <= containerRect.bottom - margin;
        if (!alreadyVisible) {
          row.scrollIntoView({
            block: "center",
            behavior: smooth ? "smooth" : "auto",
          });
        }
        return true;
      }
    }
    return false;
  }, []);

  const revealApp = useCallback(
    (appId: string, push = false) => {
      setSelectedRowId(appId);
      pendingScrollRowId.current = appId;
      if (section !== "apps") {
        setSection("apps");
        setActiveExtensionId(null);
        setError("");
        if (push) {
          setNavHistory((prev) => {
            const current = prev[navPos];
            if (current && current.section === "apps" && current.extensionId === null) {
              return prev;
            }
            const next = [...prev.slice(0, navPos + 1), { section: "apps" as const, extensionId: null }];
            setNavPos(next.length - 1);
            return next;
          });
        }
      } else if (scrollToRow(appId)) {
        pendingScrollRowId.current = null;
      }
    },
    [navPos, scrollToRow, section],
  );

  useEffect(() => {
    const targetId = pendingScrollRowId.current;
    if (!targetId || section !== "apps") return;
    let cancelled = false;
    let attempts = 0;
    const tryScroll = () => {
      if (cancelled || pendingScrollRowId.current !== targetId) return;
      if (scrollToRow(targetId, true)) {
        pendingScrollRowId.current = null;
        return;
      }
      attempts += 1;
      if (attempts < 20) {
        window.requestAnimationFrame(tryScroll);
      }
    };
    tryScroll();
    return () => {
      cancelled = true;
    };
  }, [appEntries.length, scrollToRow, section, selectedRowId]);

  useEffect(() => {
    return () => {
      if (navSearchTimer.current !== null) {
        window.clearTimeout(navSearchTimer.current);
      }
    };
  }, []);

  const filteredSystem = trimmedNavQuery
    ? SYSTEM_SECTIONS.filter((entry) =>
        `${t(entry.labelKey)} ${entry.keywords}`.toLowerCase().includes(trimmedNavQuery.toLowerCase()),
      )
    : SYSTEM_SECTIONS;
  const platformFeatures = FEATURE_SECTIONS.filter((entry) =>
    isSectionAvailableOnPlatform(entry.id, platform),
  );
  const filteredFeatures = trimmedNavQuery
    ? platformFeatures.filter((entry) =>
        `${t(entry.labelKey)} ${entry.keywords}`.toLowerCase().includes(trimmedNavQuery.toLowerCase()),
      )
    : platformFeatures;
  const filteredPlugins = trimmedNavQuery
    ? plugins.filter((plugin) =>
        plugin.id.toLowerCase().includes(trimmedNavQuery.toLowerCase()),
      )
    : plugins;
  const filteredApps = trimmedNavQuery
    ? appEntries
        .filter((entry) =>
          `${entry.title} ${entry.subtitle ?? ""} ${entry.alias ?? ""}`
            .toLowerCase()
            .includes(trimmedNavQuery.toLowerCase()),
        )
        .slice(0, 8)
    : [];

  const autoSelectNavMatch = useCallback(
    (rawQuery: string) => {
      const needle = rawQuery.trim().toLowerCase();
      if (!needle) return;
      const sysTitleMatch = SYSTEM_SECTIONS.find((entry) =>
        t(entry.labelKey).toLowerCase().includes(needle),
      );
      if (sysTitleMatch) {
        if (section !== sysTitleMatch.id) navigateTo(sysTitleMatch.id, null, false);
        return;
      }
      const featTitleMatch = platformFeatures.find((entry) =>
        t(entry.labelKey).toLowerCase().includes(needle),
      );
      if (featTitleMatch) {
        if (section !== featTitleMatch.id) navigateTo(featTitleMatch.id, null, false);
        return;
      }
      const appWordMatch = appEntries.find((entry) => {
        const title = entry.title.toLowerCase();
        return title === needle || title.startsWith(needle) || title.split(/[\s\-_.]+/).some((part) => part.startsWith(needle));
      });
      if (appWordMatch) {
        revealApp(appWordMatch.id, false);
        return;
      }
      const pluginMatch = plugins.find((plugin) =>
        plugin.id.toLowerCase().includes(needle),
      );
      if (pluginMatch) {
        if (section !== "extension" || (activePlugin?.id ?? activeExtensionId) !== pluginMatch.id) {
          navigateTo("extension", pluginMatch.id, false);
        }
        return;
      }
      const appAnyMatch = appEntries.find((entry) =>
        `${entry.title} ${entry.subtitle ?? ""} ${entry.alias ?? ""}`
          .toLowerCase()
          .includes(needle),
      );
      if (appAnyMatch) {
        revealApp(appAnyMatch.id, false);
        return;
      }
      const sysKeywordMatch = SYSTEM_SECTIONS.find((entry) =>
        entry.keywords.toLowerCase().includes(needle),
      );
      if (sysKeywordMatch) {
        if (section !== sysKeywordMatch.id) navigateTo(sysKeywordMatch.id, null, false);
        return;
      }
      const featKeywordMatch = platformFeatures.find((entry) =>
        entry.keywords.toLowerCase().includes(needle),
      );
      if (featKeywordMatch) {
        if (section !== featKeywordMatch.id) navigateTo(featKeywordMatch.id, null, false);
      }
    },
    [
      activeExtensionId,
      activePlugin?.id,
      appEntries,
      navigateTo,
      platformFeatures,
      plugins,
      revealApp,
      section,
      t,
    ],
  );

  useEffect(() => {
    void refreshAvailableUpdates(plugins);
  }, [plugins, refreshAvailableUpdates]);

  const renderNavButton = (entry: SectionMeta) => {
    const active = section === entry.id;
    return (
      <button
        key={entry.id}
        type="button"
        data-section={entry.id}
        aria-current={active ? "true" : undefined}
        className={`${SET_NAV_ITEM} ${active ? SET_NAV_ITEM_ACTIVE : SET_NAV_ITEM_IDLE}`}
        onClick={() => navigateTo(entry.id, null)}
      >
        <Artwork name={sectionArt(entry.id)} size={22} />
        <span className={SET_GROW}>{renderHighlightedLabel(t(entry.labelKey), navQuery)}</span>
      </button>
    );
  };

  const noNavHits =
    filteredSystem.length === 0 &&
    filteredFeatures.length === 0 &&
    filteredPlugins.length === 0 &&
    filteredApps.length === 0;

  return (
    <div className={SET_WINDOW}>
      <aside
        className={`${SET_SIDE}${materialStatus?.effective === "glass" ? ` ${SET_SIDE_GLASS}` : ""}`}
      >
        <div className={`${SET_DRAG_TOP}${isWindows ? ` ${SET_DRAG_TOP_WINDOWS}` : ""}`} />
        <label className={SET_SIDE_SEARCH}>
          <Search size={14} aria-hidden="true" />
          <input
            ref={navSearchRef}
            className={SET_SIDE_SEARCH_INPUT}
            type="text"
            value={navQuery}
            onChange={(event) => {
              const nextQuery = event.target.value;
              setNavQuery(nextQuery);
              if (navSearchTimer.current !== null) {
                window.clearTimeout(navSearchTimer.current);
              }
              navSearchTimer.current = window.setTimeout(() => {
                navSearchTimer.current = null;
                autoSelectNavMatch(nextQuery);
              }, 110);
            }}
            onKeyDown={(event) => {
              if (event.key === "Escape" && navQuery) {
                event.preventDefault();
                event.stopPropagation();
                if (navSearchTimer.current !== null) {
                  window.clearTimeout(navSearchTimer.current);
                  navSearchTimer.current = null;
                }
                setNavQuery("");
                navSearchRef.current?.blur();
                return;
              }
              if (event.key === "Enter") {
                event.preventDefault();
                if (navSearchTimer.current !== null) {
                  window.clearTimeout(navSearchTimer.current);
                  navSearchTimer.current = null;
                }
                if (filteredApps.length > 0) {
                  revealApp(filteredApps[0].id, true);
                  setNavQuery("");
                } else if (filteredSystem.length > 0) {
                  navigateTo(filteredSystem[0].id, null);
                } else if (filteredFeatures.length > 0) {
                  navigateTo(filteredFeatures[0].id, null);
                } else if (filteredPlugins.length > 0) {
                  navigateTo("extension", filteredPlugins[0].id);
                } else if (searchMatches.length > 0) {
                  navigateTo(searchMatches[0].section, null);
                }
              }
            }}
            placeholder={t("settings.search.shortPlaceholder")}
            aria-label={t("settings.search.ariaLabel")}
          />
          <kbd className={SET_SIDE_SEARCH_KBD}>{shortcutHint}</kbd>
        </label>

        <nav className={SET_NAV} aria-label={t("settings.nav.ariaLabel")}>
          {noNavHits ? (
            <div className={SET_EMPTY_HINT}>{t("settings.nav.empty")}</div>
          ) : (
            <>
              {filteredSystem.map(renderNavButton)}

              {filteredFeatures.length > 0 ? (
                <>
                  <div className={SET_NAV_LABEL}>{t("settings.nav.featuresHeading")}</div>
                  {filteredFeatures.map(renderNavButton)}
                </>
              ) : null}

              {(!trimmedNavQuery || filteredPlugins.length > 0) ? (
                <>
                  <div className={SET_NAV_LABEL}>
                    <span>{t("settings.nav.extensionsHeading")}</span>
                    <button
                      type="button"
                      className={SET_NAV_LABEL_BUTTON}
                      title={t("settings.extensions.tabImport")}
                      aria-label={t("settings.extensions.tabImport")}
                      onClick={() => navigateTo("import", null)}
                    >
                      <Plus size={13} aria-hidden="true" />
                    </button>
                  </div>
                  {filteredPlugins.map((plugin) => {
                    const active = section === "extension" && activePlugin?.id === plugin.id;
                    const hasUpdate = availableUpdates.has(plugin.id);
                    return (
                      <button
                        key={plugin.id}
                        type="button"
                        data-section={`ext:${plugin.id}`}
                        aria-current={active ? "true" : undefined}
                        className={`${SET_NAV_ITEM} ${active ? SET_NAV_ITEM_ACTIVE : SET_NAV_ITEM_IDLE}`}
                        onClick={() => navigateTo("extension", plugin.id)}
                      >
                        <Artwork name="plugins" size={22} />
                        <span className={SET_GROW}>
                          {renderHighlightedLabel(plugin.id, navQuery)}
                        </span>
                        {hasUpdate ? (
                          <span className={SET_NAV_BADGE}>
                            {t("store.status.updateAvailable")}
                          </span>
                        ) : null}
                      </button>
                    );
                  })}
                  {!trimmedNavQuery ? (
                    <button
                      type="button"
                      data-section="store"
                      aria-current={section === "store" ? "true" : undefined}
                      className={`${SET_NAV_ITEM} ${SET_NAV_MORE}${section === "store" ? ` ${SET_NAV_ITEM_ACTIVE}` : ` ${SET_NAV_ITEM_IDLE}`}`}
                      onClick={() => navigateTo("store", null)}
                    >
                      <Artwork name="store" size={22} />
                      <span className={SET_GROW}>{t("settings.nav.browseStore")}</span>
                    </button>
                  ) : null}
                </>
              ) : null}

              {filteredApps.length > 0 ? (
                <>
                  <div className={SET_NAV_LABEL}>{t("settings.nav.apps")}</div>
                  {filteredApps.map((entry) => {
                    const active = section === "apps" && selectedRowId === entry.id;
                    return (
                      <button
                        key={entry.id}
                        type="button"
                        aria-current={active ? "true" : undefined}
                        className={`${SET_NAV_ITEM} ${active ? SET_NAV_ITEM_ACTIVE : SET_NAV_ITEM_IDLE}`}
                        onClick={() => {
                          revealApp(entry.id, true);
                        }}
                      >
                        <CommandIcon
                          id={entry.id}
                          size={20}
                          fallback={<Artwork name="apps" size={20} />}
                        />
                        <span className={SET_GROW}>
                          {renderHighlightedLabel(entry.title, navQuery)}
                        </span>
                      </button>
                    );
                  })}
                </>
              ) : null}
            </>
          )}
        </nav>
      </aside>

      <section className={SET_MAIN}>
        <div className={SET_TOOLBAR}>
          <div className={SET_NAV_BUTTONS}>
            <button
              type="button"
              className={SET_NAV_BUTTON}
              disabled={navPos <= 0}
              aria-label={t("settings.toolbar.back")}
              title={t("settings.toolbar.back")}
              onClick={goBack}
            >
              <ChevronLeft size={16} strokeWidth={1.9} aria-hidden="true" />
            </button>
            <button
              type="button"
              className={SET_NAV_BUTTON}
              disabled={navPos >= navHistory.length - 1}
              aria-label={t("settings.toolbar.forward")}
              title={t("settings.toolbar.forward")}
              onClick={goForward}
            >
              <ChevronRight size={16} strokeWidth={1.9} aria-hidden="true" />
            </button>
          </div>
          <div className={SET_TOOLBAR_TITLE}>{toolbarTitle}</div>
          {activeFilterOptions ? (
            <div className="ml-auto [-webkit-app-region:no-drag]">
              <FilterDropdown
                open={filterOpen}
                value={activeFilterValue}
                options={activeFilterOptions}
                ariaLabel={t("filterDropdown.aria")}
                platform={platform}
                onSwitchToActions={() => {
                  setFilterOpen(false);
                  setActionsOpen(true);
                }}
                onToggle={() => {
                  setActionsOpen(false);
                  setFilterOpen((prev) => !prev);
                }}
                onClose={() => setFilterOpen(false)}
                onChange={(next) => {
                  if (section === "shortcuts") setShortcutsFilter(next as ShortcutsFilter);
                  else if (section === "apps") setAppsFilter(next as AppsFilter);
                }}
              />
            </div>
          ) : null}
        </div>

        <div className={SET_SCROLL} ref={scrollRef}>
          <div className={SET_PAGE} ref={pageRef}>
            {trimmedNavQuery && searchMatches.length > 0 ? (
              <div className="mb-4 overflow-hidden rounded-[10px] border border-border/80 bg-elevated">
                {searchMatches.map((item) => (
                <button
                    key={`${item.section}:${item.labelKey}`}
                    type="button"
                    className={`${SET_ROW} w-full cursor-pointer border-0 bg-transparent text-left transition-colors hover:bg-sunken/50 ${SET_FOCUS_RING} focus-visible:ring-inset`}
                    onClick={() => {
                      navigateTo(item.section, null);
                      setNavQuery("");
                    }}
                  >
                    <div className={SET_LABEL}>
                      <span className={SET_LABEL_TITLE}>
                        {renderHighlightedLabel(t(item.labelKey), navQuery)}
                      </span>
                    </div>
                    <span className={SET_MUTED}>{t(item.sectionLabelKey)}</span>
                  </button>
                ))}
              </div>
            ) : null}

            {error ? <InlineError className="mt-2 mb-3" message={error} /> : null}

            <ErrorBoundary scope="settings" resetKey={`${section}:${activePlugin?.id ?? ""}`}>
              <Suspense fallback={<LoadingState />}>
              {section === "general" ? (
                <GeneralPage
                  platform={platform}
                  theme={theme}
                  lightThemePreset={lightThemePreset}
                  darkThemePreset={darkThemePreset}
                  material={material}
                  materialStatus={materialStatus}
                  sensitivity={sensitivity}
                  escapeBehavior={escapeBehavior}
                  historyEnabled={historyEnabled}
                  localePreference={localePreference}
                  appliedHotkey={appliedHotkey}
                  hotkeyError={diagnosticsInfo?.hotkeyError ?? null}
                  onSaveHotkey={(shortcut) => void saveGlobalHotkey(shortcut)}
                  onRestoreDefaultHotkey={() => void restoreDefaultHotkey()}
                  changeTheme={changeTheme}
                  changeLightThemePreset={(value) => void changeLightThemePreset(value)}
                  changeDarkThemePreset={(value) => void changeDarkThemePreset(value)}
                  onMaterialChange={onMaterialChange}
                  changeSensitivity={changeSensitivity}
                  changeEscapeBehavior={changeEscapeBehavior}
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
                  onSelect={handleRowSelect}
                  onJump={jumpToEntry}
                  onSaveAlias={(id, alias) => void saveAlias(id, alias)}
                  onClearAlias={(id) => void clearAlias(id)}
                  onSaveHotkey={(id, shortcut) => void saveCommandHotkey(id, shortcut)}
                  onClearHotkey={(id) => void clearCommandHotkey(id)}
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
              onSelect={handleRowSelect}
              onRescan={() => void handleRescan()}
              onSaveAlias={(id, alias) => void saveAlias(id, alias)}
              onClearAlias={(id) => void clearAlias(id)}
              onSaveHotkey={(id, shortcut) => void saveCommandHotkey(id, shortcut)}
              onClearHotkey={(id) => void clearCommandHotkey(id)}
            />
          ) : null}

          {section === "packages" ? (
            <PackagesSettingsPage
              platform={platform}
              selection={packagesProvider}
              onChange={(value) => void changePackagesProvider(value)}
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
              onSelect={handleRowSelect}
              onSaveAlias={(id, alias) => void saveAlias(id, alias)}
              onClearAlias={(id) => void clearAlias(id)}
              onSaveHotkey={(id, shortcut) => void saveCommandHotkey(id, shortcut)}
              onClearHotkey={(id) => void clearCommandHotkey(id)}
            />
          ) : null}

          {section === "emoji" ? (
            <EmojiSettingsPage
              platform={platform}
              skinTone={emojiSkinTone}
              primaryAction={emojiPrimaryAction}
              pinnedCount={emojiPinned.length}
              recentCount={emojiRecent.length}
              selectedId={selectedRowId}
              aliasMap={aliasMap}
              hotkeyMap={hotkeyMap}
              conflictMap={conflictMap}
              onSkinToneChange={(value) => void changeEmojiSkinTone(value)}
              onPrimaryActionChange={(value) => void changeEmojiPrimaryAction(value)}
              onClearPinned={() => void clearEmojiPinned()}
              onClearRecent={() => void clearEmojiRecent()}
              onSelect={handleRowSelect}
              onSaveAlias={(id, alias) => void saveAlias(id, alias)}
              onClearAlias={(id) => void clearAlias(id)}
              onSaveHotkey={(id, shortcut) => void saveCommandHotkey(id, shortcut)}
              onClearHotkey={(id) => void clearCommandHotkey(id)}
            />
          ) : null}

          {section === "apple-shortcuts" ? (
            <AppleShortcutsSettingsPage
              platform={platform}
              enabled={appleShortcutsEnabled}
              available={appleShortcutsAvailableState}
              selectedId={selectedRowId}
              aliasMap={aliasMap}
              hotkeyMap={hotkeyMap}
              conflictMap={conflictMap}
              onEnabledChange={(value) => void changeAppleShortcutsEnabled(value)}
              onSelect={handleRowSelect}
              onSaveAlias={(id, alias) => void saveAlias(id, alias)}
              onClearAlias={(id) => void clearAlias(id)}
              onSaveHotkey={(id, shortcut) => void saveCommandHotkey(id, shortcut)}
              onClearHotkey={(id) => void clearCommandHotkey(id)}
            />
          ) : null}

          {section === "powertoys" ? (
            <PowerToysSettingsPage
              platform={platform}
              enabled={powerToysEnabled}
              status={powerToysStatusState}
              selectedId={selectedRowId}
              aliasMap={aliasMap}
              hotkeyMap={hotkeyMap}
              conflictMap={conflictMap}
              onEnabledChange={(value) => void changePowerToysEnabled(value)}
              onRedetect={() => void redetectPowerToys()}
              onOpenDownload={openPowerToysDownload}
              onSelect={handleRowSelect}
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
              addingLink={addingLink}
              duplicatingLink={duplicatingLink}
              savingLink={savingLink}
              formError={error}
              onSelect={handleRowSelect}
              onOpenActions={(id) => {
                setSelectedRowId(id);
                setFilterOpen(false);
                setActionsOpen(true);
              }}
              setAddingLink={setAddingLink}
              setLinkTitle={setLinkTitle}
              setLinkTarget={setLinkTarget}
              saveLink={(nextTitle, nextTarget) => void saveLink(nextTitle, nextTarget)}
              editLink={(entry) => {
                setDuplicatingLink(false);
                setEditingLink(entry);
                setLinkTitle(entry?.title ?? "");
                setLinkTarget(entry?.target ?? "");
                setError("");
              }}
              cancelForm={() => {
                setEditingLink(null);
                setAddingLink(false);
                setDuplicatingLink(false);
                setLinkTitle("");
                setLinkTarget("");
                setError("");
              }}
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
              onSelect={handleRowSelect}
              onSaveAlias={(id, alias) => void saveAlias(id, alias)}
              onClearAlias={(id) => void clearAlias(id)}
              onSaveHotkey={(id, shortcut) => void saveCommandHotkey(id, shortcut)}
              onClearHotkey={(id) => void clearCommandHotkey(id)}
            />
          ) : null}

          {section === "files" ? (
            <FilesSettingsPage
              authorizedRoots={(privacy ?? configFromSnapshot(null)).authorizedRoots}
              truncated={filesTruncated}
              onAuthorizeRoot={(root) => void authorizeRoot(root)}
              onRevokeRoot={(root) => void revokeRoot(root)}
              error={privacyError}
              platform={platform}
              selectedId={selectedRowId}
              aliasMap={aliasMap}
              hotkeyMap={hotkeyMap}
              conflictMap={conflictMap}
              onSelect={handleRowSelect}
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
              windowGap={windowGap}
              onWindowGapChange={(value) => void changeWindowGap(value)}
              selectedId={selectedRowId}
              aliasMap={aliasMap}
              hotkeyMap={hotkeyMap}
              conflictMap={conflictMap}
              onSelect={handleRowSelect}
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
              onSelect={handleRowSelect}
              onSaveAlias={(id, alias) => void saveAlias(id, alias)}
              onClearAlias={(id) => void clearAlias(id)}
              onSaveHotkey={(id, shortcut) => void saveCommandHotkey(id, shortcut)}
              onClearHotkey={(id) => void clearCommandHotkey(id)}
            />
          ) : null}

          {section === "browser" ? (
            <BrowserSettingsPage
              platform={platform}
              selectedId={selectedRowId}
              aliasMap={aliasMap}
              hotkeyMap={hotkeyMap}
              conflictMap={conflictMap}
              onSelect={handleRowSelect}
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
              onSelect={handleRowSelect}
              onToggleEnabled={async (id, enabled) => {
                await setPluginEnabled(id, enabled);
                await refresh();
              }}
              onUninstall={async (id) => {
                setPendingConfirm({
                  request: {
                    sessionId: "settings",
                    callId: 3,
                    title: t("settings.page.extension.uninstallConfirmTitle"),
                    message: t("settings.page.extension.uninstallConfirmMessage", { name: id }),
                    primaryTitle: t("plugins.uninstall"),
                    primaryStyle: "destructive",
                    dismissTitle: t("common.cancel"),
                  },
                  onConfirm: async () => {
                    try {
                      await uninstallPlugin(id);
                      navigateTo("store", null);
                      await refresh();
                    } catch (failure) {
                      notify(errorMessage(failure), "error");
                    }
                  },
                });
              }}
                  onOpenStore={() => navigateTo("store", null)}
              availableUpdate={availableUpdates.get(activePlugin.id) ?? null}
              onRequestConfirm={(options) =>
                setPendingConfirm({
                  request: {
                    sessionId: "settings",
                    callId: 5,
                    title: options.title,
                    message: options.message,
                    primaryTitle: options.primaryTitle ?? options.title,
                    primaryStyle: options.destructive ? "destructive" : "default",
                    dismissTitle: t("common.cancel"),
                  },
                  onConfirm: options.onConfirm,
                })
              }
              onUpdateExtension={async (entry) => {
                try {
                  const updatedId = await storeInstallRemote(
                    entry.extension.archiveUrl,
                    entry.extension.sha256,
                    entry.extension.sizeBytes,
                  );
                  notify(
                    t("store.toast.installed", {
                      id: updatedId,
                      version: entry.extension.version,
                    }),
                    "success",
                  );
                  await refresh();
                } catch (failure) {
                  notify(errorMessage(failure), "error");
                  throw failure;
                }
              }}
              onSaveAlias={(id, alias) => void saveAlias(id, alias)}
              onClearAlias={(id) => void clearAlias(id)}
              onSaveHotkey={(id, shortcut) => void saveCommandHotkey(id, shortcut)}
              onClearHotkey={(id) => void clearCommandHotkey(id)}
              notify={notify}
            />
          ) : null}

          {section === "store" ? (
            <ExtensionStoreView
              onChanged={() => void refresh()}
              notify={notify}
              onManageInstalled={(id) => navigateTo("extension", id)}
              onRequestConfirm={(options) =>
                setPendingConfirm({
                  request: {
                    sessionId: "settings",
                    callId: 4,
                    title: options.title,
                    message: options.message,
                    primaryTitle: options.primaryTitle ?? options.title,
                    primaryStyle: options.destructive ? "destructive" : "default",
                    dismissTitle: t("common.cancel"),
                  },
                  onConfirm: options.onConfirm,
                })
              }
            />
          ) : null}

          {section === "import" ? (
            <ImportPage onImported={() => void refresh()} notify={notify} />
          ) : null}

          {section === "privacy" ? (
            <PrivacyDataPage
              platform={platform}
              onOpenImport={() => navigateTo("import", null)}
              onOpenClipboard={() => navigateTo("clipboard", null)}
              onOpenFiles={() => navigateTo("files", null)}
              onClearHistory={requestClearHistory}
              onRevealDataDir={() => void handleRevealDir("data")}
              onResetSettings={requestResetSettings}
            />
          ) : null}

          {section === "advanced" ? (
                <AdvancedPage
                  platform={platform}
                  diagnosticsInfo={diagnosticsInfo}
                  rescanning={rescanning}
                  onRevealPluginsDir={() => void handleRevealDir("plugins")}
                  onRescanAll={() => void handleRescan()}
                  onOpenImport={() => navigateTo("import", null)}
                  onClearHistory={requestClearHistory}
                  onResetSettings={requestResetSettings}
                />
          ) : null}

          {section === "about" ? (
            <AboutPage
              platform={platform}
              diagnosticsInfo={diagnosticsInfo}
              defaultHotkey={DEFAULT_HOTKEY}
                  onRevealDataDir={() => void handleRevealDir("data")}
                  onCheckUpdates={() => notify(t("settings.about.upToDate"), "info")}
            />
          ) : null}
              </Suspense>
        </ErrorBoundary>
      </div>
        </div>
      </section>

      <ActionPanel
        open={actionsOpen}
        title={headerTitle}
        actions={panelActions}
        onSwitchToFilter={
          activeFilterOptions
            ? () => {
                setActionsOpen(false);
                setFilterOpen(true);
              }
            : undefined
        }
        onClose={() => setActionsOpen(false)}
      />
      <ConfirmDialog
        request={pendingConfirm?.request ?? null}
        onReply={(confirmed) => {
          const current = pendingConfirm;
          setPendingConfirm(null);
          if (confirmed && current) {
            void current.onConfirm();
          }
        }}
      />
    </div>
  );
}
