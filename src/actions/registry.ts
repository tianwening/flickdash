import type { ActionItem } from "../components/ActionPanel";
import type { MessageKey } from "../locales";
import type { SettingsSection } from "../hooks/useLauncher";
import type { BookmarkMatchItem } from "../lib/bookmarks";
import { directUrlForResult } from "../lib/fallbackCommands";
import {
  displayEmojiName,
  formatCodePoints,
  formatHtmlEntity,
  type EmojiEntry,
  type EmojiPrimaryAction,
} from "../lib/emojiLogic";
import type {
  AppControlAction,
  CommandDetails,
  PackageRow,
  UninstallRow,
} from "../ipc";
import type { ProcessGroup } from "../lib/processSort";
import type { LayoutPreset } from "../lib/windowLayout";
import type { CommandKind, FileRow, Note, SearchResult, Snippet } from "../types";
import { platformModifierKeys, sortActionsBySection } from "../interaction/contract";
import { previewKindOf } from "../lib/fileSearchLogic";
import { applyQuickLinkPlaceholder, hasQuickLinkPlaceholder } from "../lib/quicklink";
import type {
  DesktopEntry,
  DesktopOperation,
  DesktopScreen,
  DesktopSearchMode,
} from "../launcher/desktopSearch";

export type ActionContext =
  | {
      type: "root";
      result: SearchResult;
      details: CommandDetails | null;
      packageRows: PackageRow[];
      favoriteIds?: string[];
      /** Set while the parameter input of a quick link holds the keyboard. */
      quickLink?: { active: boolean; value: string };
    }
  | { type: "files"; file: FileRow | null; index: number; query?: string }
  | {
      type: "desktop-search";
      mode: DesktopSearchMode;
      entry: DesktopEntry | null;
      screens?: readonly DesktopScreen[];
    }
  | { type: "snippets"; snippet: Snippet; index: number }
  | { type: "notes"; note: Note | null }
  | { type: "window-layout"; preset: LayoutPreset | null; enabled: boolean }
  | { type: "uninstall"; entry: UninstallRow }
  | { type: "processes"; process: ProcessGroup }
  | { type: "monitor"; process: ProcessGroup }
  | { type: "bookmarks"; bookmark: BookmarkMatchItem }
  | {
      type: "browser";
      tab: { hostId: string; id: number; title: string; url: string; browser: string };
    }
  | { type: "packages"; pkg: PackageRow }
  | {
      type: "emoji";
      entry: EmojiEntry;
      renderedChar: string;
      isPinned: boolean;
      primaryAction: EmojiPrimaryAction;
      previousAppName?: string | null;
    }
  | { type: "apple-shortcuts"; shortcut: { name: string; folder: string | null } }
  | { type: "powertoys" }
  | { type: "none" };

export type ActionTranslate = (
  key: MessageKey,
  params?: Record<string, string | number>,
) => string;

export interface ActionDeps {
  platform: string;
  t: ActionTranslate;
  translateText: (value: string) => string;
  providerLabel: (provider: string) => string;
  runResult: (result: SearchResult) => void;
  openFile: (file: FileRow, index: number) => void;
  previewFile?: (file: { name: string; path: string; isDir?: boolean; size?: number | null; modified?: number | null }) => void;
  revealPath: (path: string) => void;
  copyText: (text: string, copiedMessage: string) => void;
  expandSnippet: (index: number) => void;
  copySnippetByKeyword: (keyword: string) => void;
  uninstallById: (id: string, name: string) => void;
  controlApp: (id: string, name: string, action: AppControlAction) => void;
  editLink: (id: string, title: string, target: string) => void;
  duplicateLink: (title: string, target: string) => void;
  saveQuicklink?: (target: string) => void;
  /** Opens the quick link whose parameter input is filled in. */
  openQuickLink?: () => void;
  deleteLink: (id: string, name: string) => void;
  /**
   * Ends a process. Only called from the confirmation of `processes`; the
   * controller re-checks the process identity before the signal is sent.
   */
  killProcess: (entry: ProcessGroup, force: boolean) => void;
  /** Opens the process manager, optionally selecting the group with `pid`. */
  openProcesses?: (pid?: number) => void;
  openBookmark: (url: string) => void;
  activateBrowserTab?: (tab: { hostId: string; id: number; title: string; url: string; browser: string }) => void;
  closeBrowserTab?: (tab: { hostId: string; id: number; title: string; url: string; browser: string }) => void;
  upgradePackage: (entry: PackageRow) => void;
  upgradePackageInTerminal?: (entry: PackageRow) => void;
  upgradeAllPackages: (provider: string) => void;
  diagnosePackages: (provider: string) => void;
  openPackagesView: (initialQuery?: string) => void;
  pasteEmoji?: (entry: EmojiEntry) => void;
  copyEmoji?: (entry: EmojiEntry) => void;
  togglePinEmoji?: (entry: EmojiEntry) => void;
  runAppleShortcut?: (name: string) => void;
  viewAppleShortcut?: (name: string) => void;
  refreshPowerToys?: () => void;
  previewLayout?: (commandId: string) => void;
  applyLayoutReal?: (commandId: string) => void;
  openNote?: (id: string) => void;
  createNote?: () => void;
  createDailyNote?: () => void;
  togglePinNote?: (id: string, pinned: boolean) => void;
  deleteNote?: (id: string, title: string) => void;
  openSettings: (section?: SettingsSection) => void;
  setQuery?: (value: string) => void;
  locale?: string;
  toggleFavorite?: (id: string, currentlyFavorite: boolean) => void;
  continueFiles?: () => void;
  openFileSearch?: (path: string) => void;
  desktopSearch?: {
    open: (mode: DesktopSearchMode) => void;
    run: (id: string, operation?: DesktopOperation, screenId?: number) => void;
    save: () => void;
    accessibility: () => void;
  };
  reorderFavorites?: (orderedIds: string[]) => void;
  confirm: (options: {
    title: string;
    message: string;
    destructive?: boolean;
    onConfirm: () => void;
  }) => void;
}

export type ActionProvider<C extends ActionContext = ActionContext> = (
  context: C,
  deps: ActionDeps,
) => ActionItem[];

/** Strips punctuation and spaces so `Google Chrome`, `google-chrome`, and `googlechrome` compare equal. */
export function normalizeAppToken(value: string): string {
  return value.toLowerCase().replace(/[^a-z0-9\u4e00-\u9fff]+/g, "");
}

/** Finds the best matching cached package row for a root application result. */
export function findMatchingPackage(
  title: string,
  bundleId: string | null | undefined,
  packageRows: PackageRow[],
): PackageRow | null {
  if (packageRows.length === 0) return null;
  const titleToken = normalizeAppToken(title);
  const bundleTail = bundleId ? bundleId.split(".").pop() ?? "" : "";
  const bundleToken = normalizeAppToken(bundleTail);
  if (!titleToken && !bundleToken) return null;

  let fallback: PackageRow | null = null;
  for (const row of packageRows) {
    const idToken = normalizeAppToken(row.id);
    const nameToken = normalizeAppToken(row.name);
    if (
      (titleToken && (idToken === titleToken || nameToken === titleToken)) ||
      (bundleToken && bundleToken.length >= 3 && (idToken === bundleToken || nameToken === bundleToken))
    ) {
      return row;
    }
    if (
      !fallback &&
      row.kind === "cask" &&
      ((titleToken.length >= 4 && idToken.includes(titleToken)) ||
        (idToken.length >= 4 && titleToken.includes(idToken)))
    ) {
      fallback = row;
    }
  }
  return fallback;
}

/** Mirrors `flickdash_platform::packages::provider_command` for copy-to-clipboard actions. */
export function formatPackageUpgradeCommand(pkg: PackageRow): string {
  switch (pkg.provider) {
    case "brew":
      if (pkg.kind === "cask") return `brew upgrade --cask ${pkg.id}`;
      if (pkg.state === "broken") return `brew reinstall ${pkg.id}`;
      return `brew upgrade ${pkg.id}`;
    case "winget":
      return `winget upgrade --id ${pkg.id} --accept-package-agreements --accept-source-agreements`;
    case "scoop":
      return `scoop update ${pkg.id}`;
    case "choco":
      return `choco upgrade -y ${pkg.id}`;
    default:
      return `${pkg.provider} upgrade ${pkg.id}`;
  }
}

function modKeys(platform: string, ...extra: string[]): string[] {
  return [...platformModifierKeys(platform), ...extra];
}

export const DIRECT_URL_COPY_ACTION = "direct-url-copy";

function directUrlActions(result: SearchResult, url: string, deps: ActionDeps): ActionItem[] {
  const actions: ActionItem[] = [
    {
      id: "direct-url-open",
      title: deps.t("fallback.openUrl.title"),
      icon: "open",
      shortcut: ["↩"],
      section: "primary",
      onSelect: () => deps.runResult(result),
    },
    {
      id: DIRECT_URL_COPY_ACTION,
      title: deps.t("action.copyLink"),
      icon: "link",
      shortcut: modKeys(deps.platform, "⇧", "C"),
      hotkey: { key: "c", mod: true, shift: true },
      keywords: ["copy", "url", "link", "链接", "复制"],
      section: "copy",
      onSelect: () => deps.copyText(url, deps.t("action.linkCopied")),
    },
  ];
  const saveQuicklink = deps.saveQuicklink;
  if (saveQuicklink) {
    actions.push({
      id: "direct-url-save",
      title: deps.t("action.saveQuicklink"),
      icon: "create",
      keywords: ["save", "quicklink", "保存", "快捷链接"],
      section: "manage",
      onSelect: () => saveQuicklink(url),
    });
  }
  return actions;
}

function rootAppProvider(
  context: Extract<ActionContext, { type: "root" }>,
  deps: ActionDeps,
): ActionItem[] {
  const { result, details } = context;
  if (result.kind !== "app") return [];
  const actions: ActionItem[] = [];
  const path = details?.path ?? null;
  const bundleId = details?.bundleId ?? null;
  const uninstallId = details?.uninstallId ?? null;

  if (path) {
    actions.push(
      {
        id: "app-reveal",
        title:
          deps.platform === "macos"
            ? deps.t("action.revealInFinder")
            : deps.t("action.revealInExplorer"),
        icon: "reveal",
        shortcut: modKeys(deps.platform, "↵"),
        hotkey: { key: "Enter", mod: true },
        keywords: ["reveal", "finder", "explorer", "show", "打开所在位置", "访达", "资源管理器"],
        section: "item",
        onSelect: () => deps.revealPath(path),
      },
      {
        id: "app-copy-path",
        title: deps.t("files.action.copyPath"),
        icon: "copy",
        shortcut: modKeys(deps.platform, "⇧", "C"),
        hotkey: { key: "c", mod: true, shift: true },
        keywords: ["copy", "path", "路径", "复制"],
        section: "copy",
        onSelect: () => deps.copyText(path, deps.t("files.action.pathCopied")),
      },
    );
  }
  actions.push({
    id: "app-copy-name",
    title: deps.t("action.copyName"),
    icon: "copy",
    shortcut: modKeys(deps.platform, "⌥", "C"),
    hotkey: { key: "c", mod: true, alt: true },
    keywords: ["copy", "name", "名称", "复制"],
    section: "copy",
    onSelect: () => deps.copyText(deps.translateText(result.title), deps.t("action.nameCopied")),
  });
  if (bundleId) {
    actions.push({
      id: "app-copy-bundle-id",
      title: deps.t("action.copyBundleId"),
      icon: "copy",
      keywords: ["bundle", "id", "identifier", "复制"],
      section: "copy",
      onSelect: () => deps.copyText(bundleId, deps.t("action.bundleIdCopied")),
    });
  }
  actions.push({
    id: "app-configure-alias",
    title: deps.t("action.configureAlias"),
    icon: "alias",
    keywords: ["alias", "shortcut", "别名", "关键词"],
    section: "manage",
    onSelect: () => deps.openSettings("aliases"),
  });
  if (uninstallId && path && details?.id === result.id) {
    const appName = deps.translateText(result.title);
    actions.push({
      id: "app-uninstall",
      title: deps.t("action.uninstallApp"),
      icon: "remove",
      keywords: ["uninstall", "remove", "trash", "卸载", "废纸篓"],
      section: "destructive",
      destructive: true,
      onSelect: () =>
        deps.confirm({
          title: deps.t("action.uninstallApp"),
          message: deps.t("action.uninstallAppConfirm", { name: [appName, path].join("\n") }),
          destructive: true,
          onConfirm: () => deps.uninstallById(uninstallId, appName),
        }),
    });
  }
  return actions;
}

/** Overlay provider: links root `app` items with cached package updates. */
function rootAppLifecycleProvider(
  context: Extract<ActionContext, { type: "root" }>,
  deps: ActionDeps,
): ActionItem[] {
  const { result, details } = context;
  if (!details?.isRunning) return [];
  const appName = deps.translateText(result.title);
  const actions: ActionItem[] = [];
  if (deps.platform === "macos") {
    actions.push({
      id: "app-hide",
      title: deps.t("action.hideApp"),
      icon: "hide",
      keywords: ["hide", "conceal", "隐藏", "应用"],
      section: "manage",
      onSelect: () => deps.controlApp(result.id, appName, "hide"),
    });
  }
  actions.push(
    {
      id: "app-restart",
      title: deps.t("action.restartApp"),
      icon: "refresh",
      shortcut: modKeys(deps.platform, "R"),
      hotkey: { key: "r", mod: true },
      keywords: ["restart", "relaunch", "重启", "重新启动"],
      section: "manage",
      onSelect: () => deps.controlApp(result.id, appName, "restart"),
    },
    {
      id: "app-quit",
      title: deps.t("action.quitApp"),
      icon: "quit",
      shortcut: deps.platform === "macos" ? ["⌃", "⇧", "Q"] : ["Ctrl", "Shift", "Q"],
      keywords: ["quit", "close", "exit", "退出", "关闭"],
      section: "destructive",
      destructive: true,
      onSelect: () => deps.controlApp(result.id, appName, "quit"),
    },
    {
      id: "app-force-quit",
      title: deps.t("action.forceQuitApp"),
      icon: "close",
      shortcut: deps.platform === "macos" ? ["⌃", "⌥", "⇧", "Q"] : ["Ctrl", "Alt", "Shift", "Q"],
      keywords: ["force", "kill", "terminate", "强制退出", "结束"],
      section: "destructive",
      destructive: true,
      onSelect: () => deps.controlApp(result.id, appName, "forceQuit"),
    },
  );
  return actions;
}

function rootPackageLinkProvider(
  context: Extract<ActionContext, { type: "root" }>,
  deps: ActionDeps,
): ActionItem[] {
  if (context.result.kind !== "app") return [];
  const match = findMatchingPackage(
    context.result.title,
    context.details?.bundleId,
    context.packageRows,
  );
  if (!match) return [];
  const versionLabel = match.availableVersion
    ? `${match.installedVersion} → ${match.availableVersion}`
    : match.installedVersion;
  return [
    {
      id: "app-package-upgrade",
      title: deps.t("action.upgradePackage", {
        provider: deps.providerLabel(match.provider),
        version: versionLabel,
      }),
      icon: "upgrade",
      keywords: ["upgrade", "update", "package", match.provider, "更新", "升级", "软件包"],
      section: "manage",
      onSelect: () => deps.upgradePackage(match),
    },
    {
      id: "app-open-in-packages",
      title: deps.t("action.openInPackages"),
      icon: "packages",
      keywords: ["packages", "brew", "winget", "scoop", "choco", "包管理"],
      section: "manage",
      onSelect: () => deps.openPackagesView(match.name),
    },
  ];
}

export interface LinkActionState {
  /** The stored target (a URL or a template), when known. */
  target: string | null;
  /** True when the target carries a `{Query}` / `{argument}` placeholder. */
  template: boolean;
  /** True while the parameter input holds the keyboard. */
  active: boolean;
  /** What has been typed into the parameter input. */
  value: string;
  /** True when enough has been typed to open the link. */
  valid: boolean;
  /** The URL that opening and "copy URL" use right now, or null when none exists. */
  actualUrl: string | null;
}

/**
 * Where a quick link stands: a fixed URL, a template waiting for its
 * parameter, or a template whose input is being filled in. Opening the link
 * and copying its URL read the very same `actualUrl`, so the clipboard and
 * the browser never disagree.
 */
export function linkActionState(context: Extract<ActionContext, { type: "root" }>): LinkActionState | null {
  const { result, details } = context;
  if (result.kind !== "link") return null;
  const target = details?.target ?? result.subtitle ?? null;
  const template = typeof target === "string" && hasQuickLinkPlaceholder(target);
  const quick = context.quickLink ?? { active: false, value: "" };
  const active = quick.active && template;
  const value = active ? quick.value : "";
  const valid = value.trim().length > 0;
  const actualUrl =
    typeof target !== "string"
      ? null
      : !template
        ? target
        : active && valid
          ? applyQuickLinkPlaceholder(target, value)
          : null;
  return { target, template, active, value, valid, actualUrl };
}

function rootLinkProvider(
  context: Extract<ActionContext, { type: "root" }>,
  deps: ActionDeps,
): ActionItem[] {
  const state = linkActionState(context);
  if (!state) return [];
  const { result } = context;
  const target = state.target ?? "";
  const linkName = deps.translateText(result.title);
  const linkId = result.id.startsWith("link:") ? result.id.slice("link:".length) : result.id;
  const actions: ActionItem[] = [
    {
      id: "link-edit",
      title: deps.t(state.template ? "action.editLinkTemplate" : "action.editLink"),
      icon: "edit",
      shortcut: modKeys(deps.platform, "E"),
      hotkey: { key: "e", mod: true },
      keywords: ["edit", "quicklink", "link", "target", "template", "编辑", "模板", "快速链接"],
      section: "item",
      onSelect: () => deps.editLink(linkId, linkName, target),
    },
  ];
  // A template has no real URL before its parameter is filled in; while the
  // input is open and still blank the action is shown disabled.
  if (state.actualUrl) {
    const url = state.actualUrl;
    actions.push({
      id: "link-copy-url",
      title: deps.t("action.copyLink"),
      icon: "link",
      shortcut: modKeys(deps.platform, "⇧", "C"),
      hotkey: { key: "c", mod: true, shift: true },
      keywords: ["copy", "url", "link", "链接", "复制"],
      section: "copy",
      onSelect: () => deps.copyText(url, deps.t("action.linkCopied")),
    });
  } else if (state.active) {
    actions.push({
      id: "link-copy-url",
      title: deps.t("action.copyLink"),
      icon: "link",
      shortcut: modKeys(deps.platform, "⇧", "C"),
      hotkey: { key: "c", mod: true, shift: true },
      keywords: ["copy", "url", "link", "链接", "复制"],
      section: "copy",
      disabled: true,
      onSelect: () => undefined,
    });
  }
  if (state.template) {
    actions.push({
      id: "link-copy-template",
      title: deps.t("action.copyLinkTemplate"),
      icon: "link",
      keywords: ["copy", "template", "url", "模板", "复制"],
      section: "copy",
      onSelect: () => deps.copyText(target, deps.t("action.linkTemplateCopied")),
    });
  }
  actions.push(
    {
      id: "link-copy-name",
      title: deps.t("action.copyName"),
      icon: "copy",
      shortcut: modKeys(deps.platform, "⌥", "C"),
      hotkey: { key: "c", mod: true, alt: true },
      keywords: ["copy", "name", "名称", "复制"],
      section: "copy",
      onSelect: () => deps.copyText(linkName, deps.t("action.nameCopied")),
    },
    {
      id: "link-duplicate",
      title: deps.t("action.duplicateLink"),
      icon: "duplicate",
      shortcut: modKeys(deps.platform, "D"),
      hotkey: { key: "d", mod: true },
      keywords: ["duplicate", "copy", "clone", "quicklink", "link", "复制", "快速链接"],
      section: "manage",
      onSelect: () => deps.duplicateLink(linkName, target),
    },
    {
      id: "link-open-settings",
      title: deps.t("action.openLinkSettings"),
      icon: "settings",
      keywords: ["settings", "quicklinks", "设置", "快捷链接"],
      section: "app",
      onSelect: () => deps.openSettings("links"),
    },
  );
  // While the parameter input is open there is no way to delete the link.
  if (!state.active) {
    actions.push({
      id: "link-delete",
      title: deps.t("action.deleteLink"),
      icon: "remove",
      keywords: ["delete", "remove", "quicklink", "删除", "快速链接"],
      section: "destructive",
      destructive: true,
      onSelect: () =>
        deps.confirm({
          title: deps.t("action.deleteLink"),
          message: deps.t("action.deleteLinkConfirm", { name: linkName }),
          destructive: true,
          onConfirm: () => deps.deleteLink(linkId, linkName),
        }),
    });
  }
  return actions;
}

function rootSnippetProvider(
  context: Extract<ActionContext, { type: "root" }>,
  deps: ActionDeps,
): ActionItem[] {
  const { result } = context;
  if (result.kind !== "snippet") return [];
  return snippetActions(
    () => deps.copySnippetByKeyword(result.subtitle ?? result.id),
    deps,
  );
}

/**
 * Copy and edit of a snippet, shared by the home list and the snippet page so
 * both offer the same action under the same id.
 */
function snippetActions(copy: () => void, deps: ActionDeps): ActionItem[] {
  return [
    {
      id: "snippet-copy",
      title: deps.t("action.copySnippet"),
      icon: "copy",
      shortcut: modKeys(deps.platform, "⇧", "C"),
      hotkey: { key: "c", mod: true, shift: true },
      keywords: ["copy", "snippet", "复制", "片段"],
      section: "copy",
      onSelect: copy,
    },
    {
      id: "snippet-manage",
      title: deps.t("action.editSnippet"),
      icon: "edit",
      shortcut: modKeys(deps.platform, "E"),
      hotkey: { key: "e", mod: true },
      keywords: ["edit", "manage", "snippet", "编辑", "片段"],
      section: "manage",
      onSelect: () => deps.openSettings("commands"),
    },
  ];
}

function rootCalculatorProvider(
  context: Extract<ActionContext, { type: "root" }>,
  deps: ActionDeps,
): ActionItem[] {
  const { result } = context;
  if (result.kind !== "calculator") return [];
  const answer = result.title.replace(/^=\s*/, "");
  const actions: ActionItem[] = [
  ];
  if (result.subtitle) {
    const expression = result.subtitle;
    actions.push({
      id: "calc-copy-expression",
      title: deps.t("action.copyExpression"),
      icon: "copy",
      keywords: ["copy", "expression", "formula", "表达式", "复制"],
      section: "copy",
      onSelect: () => deps.copyText(expression, deps.t("action.expressionCopied")),
    });
    actions.push({
      id: "calc-copy-equation",
      title: deps.t("action.copyEquation"),
      icon: "copy",
      keywords: ["copy", "equation", "formula", "等式", "复制"],
      section: "copy",
      onSelect: () =>
        deps.copyText(`${expression} = ${answer}`, deps.t("action.equationCopied")),
    });
  }
  if (deps.setQuery) {
    const setQuery = deps.setQuery;
    actions.push({
      id: "calc-continue",
      title: deps.t("action.continueCalc"),
      icon: "open",
      keywords: ["continue", "reuse", "calculate", "继续", "计算"],
      section: "item",
      onSelect: () => setQuery(answer),
    });
  }
  return actions;
}

function rootCommandMetaProvider(
  context: Extract<ActionContext, { type: "root" }>,
  deps: ActionDeps,
): ActionItem[] {
  const { result } = context;
  if (result.kind !== "builtin" && result.kind !== "plugin") return [];
  return [
    {
      id: "command-copy-id",
      title: deps.t("action.copyCommandId"),
      icon: "copy",
      shortcut: modKeys(deps.platform, "⇧", "C"),
      hotkey: { key: "c", mod: true, shift: true },
      keywords: ["copy", "id", "command", "复制"],
      section: "copy",
      onSelect: () => deps.copyText(result.id, deps.t("action.commandIdCopied")),
    },
    {
      id: "command-configure-alias",
      title: deps.t("action.configureAlias"),
      icon: "alias",
      keywords: ["alias", "shortcut", "别名", "快捷键"],
      section: "manage",
      onSelect: () => deps.openSettings("aliases"),
    },
  ];
}

type RootContext = Extract<ActionContext, { type: "root" }>;

function rootFavoriteProvider(
  context: Extract<ActionContext, { type: "root" }>,
  deps: ActionDeps,
): ActionItem[] {
  const { toggleFavorite, reorderFavorites } = deps;
  if (!toggleFavorite) return [];
  const { result } = context;
  const isFavorite = result.favorite === true;
  const actions: ActionItem[] = [
    {
      id: "favorite-toggle",
      title: deps.t(isFavorite ? "action.favoriteRemove" : "action.favoriteAdd"),
      icon: isFavorite ? "unfavorite" : "favorite",
      section: "manage",
      onSelect: () => toggleFavorite(result.id, isFavorite),
    },
  ];
  if (isFavorite && reorderFavorites && context.favoriteIds && context.favoriteIds.length > 1) {
    const list = context.favoriteIds;
    const idx = list.indexOf(result.id);
    if (idx > 0) {
      actions.push({
        id: "favorite-move-up",
        title: deps.t("action.favoriteMoveUp"),
        icon: "up",
        section: "manage",
        onSelect: () => {
          const next = [...list];
          const prev = next[idx - 1];
          next[idx - 1] = next[idx];
          next[idx] = prev;
          reorderFavorites(next);
        },
      });
      actions.push({
        id: "favorite-move-top",
        title: deps.t("action.favoriteMoveTop"),
        icon: "top",
        section: "manage",
        onSelect: () => {
          const next = [result.id, ...list.filter((id) => id !== result.id)];
          reorderFavorites(next);
        },
      });
    }
    if (idx >= 0 && idx < list.length - 1) {
      actions.push({
        id: "favorite-move-down",
        title: deps.t("action.favoriteMoveDown"),
        icon: "down",
        section: "manage",
        onSelect: () => {
          const next = [...list];
          const after = next[idx + 1];
          next[idx + 1] = next[idx];
          next[idx] = after;
          reorderFavorites(next);
        },
      });
    }
  }
  return actions;
}

function rootFileProvider(context: RootContext, deps: ActionDeps): ActionItem[] {
  const actions: ActionItem[] = [];
  const file = { name: context.result.title, path: context.result.id.slice("file:".length) };
  actions.push(...fileActions(file, () => deps.runResult(context.result), deps));
  if (deps.continueFiles) actions.push({
    id: "file-all", title: deps.t("home.filter.moreFiles"), icon: "open",
    section: "page", onSelect: deps.continueFiles,
  });
  if (deps.openFileSearch) actions.push({
    id: "file-search", title: deps.t("home.filter.inFileSearch"), icon: "open",
    section: "page", onSelect: () => deps.openFileSearch?.(file.path),
  });
  return actions;
}

type RootProvider = ActionProvider<RootContext>;

/**
 * Registration-time isolation: each `CommandKind` has its own provider bucket.
 * Adding or changing actions for `app` can never leak into `link`, `snippet`, etc.
 */
export const ROOT_PROVIDER_REGISTRY: Record<CommandKind, readonly [RootProvider, ...RootProvider[]]> = {
  app: [rootAppProvider, rootAppLifecycleProvider, rootPackageLinkProvider, rootFavoriteProvider],
  link: [rootLinkProvider, rootFavoriteProvider],
  snippet: [rootSnippetProvider],
  calculator: [rootCalculatorProvider],
  builtin: [rootCommandMetaProvider, rootFavoriteProvider],
  plugin: [rootCommandMetaProvider, rootFavoriteProvider],
  file: [rootFileProvider],
};

export interface FileActionTarget {
  name: string;
  path: string;
  isDir?: boolean;
}

/** The preview class of a file, reusing the file search classification. */
export function filePreviewKindOf(file: FileActionTarget) {
  return previewKindOf({
    name: file.name,
    path: file.path,
    isDir: file.isDir === true,
    subtitle: "",
    size: null,
    modified: null,
  });
}

/**
 * Directories, archives and other files without a previewer hide the quick
 * look action — and with it the Mod+Y shortcut, which is read from the very
 * same action list.
 */
export function canPreviewFile(file: FileActionTarget): boolean {
  const kind = filePreviewKindOf(file);
  return kind !== "none" && kind !== "directory" && kind !== "unsupported";
}

function fileNameOf(file: FileActionTarget): string {
  const name = file.name.trim();
  if (name) return name;
  const segments = file.path.split(/[\\/]/).filter((segment) => segment !== "");
  return segments[segments.length - 1] ?? file.path;
}

function fileActions(file: FileActionTarget, open: () => void, deps: ActionDeps): ActionItem[] {
  const actions: ActionItem[] = [
    {
      id: "file-open",
      title: deps.t("files.action.open"),
      icon: "open",
      shortcut: ["↩"],
      section: "primary",
      onSelect: open,
    },
  ];
  if (deps.previewFile && canPreviewFile(file)) {
    actions.push({
      id: "file-quick-look",
      title: deps.t("files.action.quickLook"),
      icon: "preview",
      shortcut: modKeys(deps.platform, "Y"),
      hotkey: { key: "y", mod: true },
      keywords: ["preview", "quick", "look", "预览", "快速查看"],
      section: "item",
      onSelect: () => deps.previewFile?.(file),
    });
  }
  actions.push(
    {
      id: "file-reveal",
      title: deps.t("files.action.reveal"),
      icon: "reveal",
      shortcut: modKeys(deps.platform, "↵"),
      hotkey: { key: "Enter", mod: true },
      keywords: ["reveal", "finder", "explorer", "访达", "资源管理器"],
      section: "item",
      onSelect: () => deps.revealPath(file.path),
    },
    {
      id: "file-copy-path",
      title: deps.translateText("files.action.copyPath"),
      icon: "copy",
      shortcut: modKeys(deps.platform, "⇧", "C"),
      hotkey: { key: "c", mod: true, shift: true },
      keywords: ["copy", "path", "路径", "复制"],
      section: "copy",
      onSelect: () => deps.copyText(file.path, deps.translateText("files.action.pathCopied")),
    },
    {
      id: "file-copy-name",
      title: deps.t("files.action.copyName"),
      icon: "copy",
      keywords: ["copy", "name", "filename", "文件名", "复制"],
      section: "copy",
      onSelect: () =>
        deps.copyText(fileNameOf(file), deps.translateText("files.action.nameCopied")),
    },
  );
  return actions;
}

export function buildActionsForContext(context: ActionContext, deps: ActionDeps): ActionItem[] {
  const actions: ActionItem[] = [];

  switch (context.type) {
    case "files": {
      const file = context.file;
      if (file) actions.push(...fileActions(file, () => deps.openFile(file, context.index), deps));
      const desktop = deps.desktopSearch;
      // Only a real keyword makes the jump useful: it is carried over as is,
      // and the label says the whole page is searched, not the selected file.
      const keyword = (context.query ?? "").trim();
      if (desktop && keyword) {
        actions.push({
          id: "files-search-contents",
          title: deps.t("files.action.searchContents"),
          icon: "jump",
          section: "page",
          onSelect: () => {
            desktop.open("file-contents");
            deps.setQuery?.(keyword);
          },
        });
      }
      actions.push({
        id: "files-open-settings",
        title: deps.t("files.action.openSettings"),
        icon: "settings",
        section: "app",
        onSelect: () => deps.openSettings("files"),
      });
      break;
    }
    case "desktop-search": {
      const desktop = deps.desktopSearch;
      if (!desktop) break;
      const { entry, mode } = context;
      if (entry?.kind === "file") {
        actions.push(...fileActions({ name: entry.title, path: entry.path }, () => desktop.run(entry.id), deps));
      }
      if (entry?.kind === "window") actions.push({
        id: "desktop-switch-window",
        title: deps.t("desktop.windows.activate"),
        icon: "open",
        shortcut: ["↩"],
        section: "primary",
        onSelect: () => desktop.run(entry.id),
      }, {
        id: "desktop-minimize-window",
        title: deps.t("desktop.windows.minimize"),
        icon: "minimize",
        section: "item",
        onSelect: () => desktop.run(entry.id, "minimize"),
      });
      if (entry?.kind === "window") {
        for (const screen of context.screens ?? []) {
          if (entry.screenId !== null && screen.id === entry.screenId) continue;
          const label = screen.isPrimary
            ? deps.t("desktop.windows.filterScreenPrimary")
            : screen.name.trim() || deps.t("desktop.windows.filterScreen", { index: screen.index });
          actions.push({
            id: `desktop-move-window-${screen.id}`,
            title: deps.t("desktop.windows.moveTo", { screen: label }),
            icon: "move",
            keywords: ["move", "display", "screen", "移动", "显示器", "屏幕", label],
            section: "item",
            onSelect: () => desktop.run(entry.id, "move", screen.id),
          });
        }
      }
      if (entry?.kind === "workspace") actions.push(
        {
          id: "desktop-preview-workspace",
          title: deps.t("desktop.workspaces.preview"),
          icon: "preview",
          shortcut: ["↩"],
          section: "primary",
          onSelect: () => desktop.run(entry.id),
        },
        {
          id: "desktop-restore-workspace",
          title: deps.t("desktop.workspaces.restore"),
          icon: "restore",
          section: "item",
          onSelect: () => desktop.run(entry.id, "restore"),
        },
        {
          id: "desktop-delete-workspace",
          title: deps.t("desktop.workspaces.remove"),
          icon: "remove",
          destructive: true,
          section: "destructive",
          onSelect: () => deps.confirm({
            title: deps.t("desktop.workspaces.remove"),
            message: deps.t("desktop.workspaces.removeConfirm", { name: entry.title }),
            destructive: true,
            onConfirm: () => desktop.run(entry.id, "remove"),
          }),
        },
      );
      if (mode === "search-windows" || mode === "workspaces") {
        actions.push({
          id: "desktop-save-workspace",
          title: deps.t("desktop.workspaces.save"),
          icon: "create",
          section: "page",
          onSelect: desktop.save,
        });
        if (mode === "search-windows") actions.push({
          id: "desktop-open-workspaces",
          title: deps.t("builtin.workspaces.title"),
          icon: "jump",
          section: "page",
          onSelect: () => desktop.open("workspaces"),
        });
        if (deps.platform === "macos") actions.push({
          id: "desktop-window-permissions",
          title: deps.t("desktop.windows.permission"),
          icon: "settings",
          section: "app",
          onSelect: desktop.accessibility,
        });
      } else {
        actions.push({
          id: "desktop-authorized-folders",
          title: deps.t("desktop.files.settings"),
          icon: "settings",
          section: "app",
          onSelect: () => deps.openSettings("files"),
        });
      }
      break;
    }
    case "snippets":
      actions.push(
        {
          id: "snippet-expand",
          title: deps.t("snippets.expand"),
          icon: "open",
          shortcut: ["↩"],
          section: "primary",
          onSelect: () => deps.expandSnippet(context.index),
        },
        ...snippetActions(
          () => deps.copyText(context.snippet.body, deps.t("action.snippetCopied")),
          deps,
        ),
        {
          id: "snippet-create",
          title: deps.t("snippets.action.new"),
          icon: "create",
          keywords: ["new", "create", "snippet", "新建", "片段"],
          section: "page",
          onSelect: () => deps.openSettings("commands"),
        },
      );
      break;
    case "uninstall":
      actions.push({
        id: "app-uninstall",
        title: deps.t("footer.uninstall"),
        icon: "remove",
        shortcut: ["↩"],
        section: "destructive",
        destructive: true,
        onSelect: () =>
          deps.confirm({
            title: deps.t("action.uninstallApp"),
            message: deps.t("action.uninstallAppConfirm", { name: [context.entry.name, context.entry.location || context.entry.id].join("\n") }),
            destructive: true,
            onConfirm: () => deps.uninstallById(context.entry.id, context.entry.name),
          }),
      });
      break;
    case "processes": {
      // The primary only opens the confirmation. A row click, Enter, the
      // footer and the first panel item all reach the same guarded path; the
      // process identity is checked again right before the signal is sent.
      const group = context.process;
      const confirmKill = (force: boolean) =>
        deps.confirm({
          title: deps.t(force ? "process.action.forceKill" : "process.action.terminate"),
          message:
            group.count > 1
              ? deps.t(
                  force
                    ? "process.action.forceKillGroupConfirm"
                    : "process.action.terminateGroupConfirm",
                  { name: group.name, count: group.count },
                )
              : deps.t(
                  force
                    ? "process.action.forceKillConfirm"
                    : "process.action.terminateConfirm",
                  { name: group.name, pid: group.pids[0] ?? 0 },
                ),
          destructive: true,
          onConfirm: () => deps.killProcess(group, force),
        });
      actions.push(
        {
          id: "process-terminate",
          title: deps.t("process.action.terminate"),
          icon: "stop",
          shortcut: ["↩"],
          section: "primary",
          onSelect: () => confirmKill(false),
        },
      );
      actions.push(
        {
          id: "process-copy-pid",
          title: deps.t("process.copyPid"),
          icon: "copy",
          keywords: ["copy", "pid", "process", "复制"],
          section: "copy",
          onSelect: () => deps.copyText(group.pids.join(", "), deps.t("process.pidCopied")),
        },
        {
          id: "process-copy-name",
          title: deps.t("process.copyName"),
          icon: "copy",
          keywords: ["copy", "name", "process", "名称", "复制"],
          section: "copy",
          onSelect: () => deps.copyText(group.name, deps.t("process.nameCopied")),
        },
      );
      actions.push({
        id: "process-force-kill",
        title: deps.t("process.action.forceKill"),
        icon: "close",
        keywords: ["force", "kill", "sigkill", "强制结束", "终止"],
        section: "destructive",
        destructive: true,
        onSelect: () => confirmKill(true),
      });
      break;
    }
    case "monitor": {
      // The monitor looks at readings, it never ends a process. Ending one is
      // a separate page (`view/processes`) with its own confirmation.
      const group = context.process;
      const pid = group.pids[0] ?? 0;
      const openProcesses = deps.openProcesses;
      actions.push(
        {
          id: "monitor-process-detail",
          title: deps.t("monitor.action.detail"),
          icon: "open",
          shortcut: ["↩"],
          section: "primary",
          disabled: !openProcesses,
          onSelect: () => openProcesses?.(pid),
        },
        {
          id: "monitor-copy-metrics",
          title: deps.t("monitor.action.copyMetrics"),
          icon: "copy",
          keywords: ["copy", "metrics", "cpu", "memory", "指标", "复制"],
          section: "copy",
          onSelect: () =>
            deps.copyText(
              deps.t("monitor.metricsLine", {
                name: group.name,
                pid,
                cpu: group.cpuPercent,
                memory: group.memory,
              }),
              deps.t("monitor.metricsCopied"),
            ),
        },
        {
          id: "monitor-copy-pid",
          title: deps.t("process.copyPid"),
          icon: "copy",
          keywords: ["copy", "pid", "process", "复制"],
          section: "copy",
          onSelect: () => deps.copyText(String(pid), deps.t("process.pidCopied")),
        },
        {
          id: "monitor-open-processes",
          title: deps.t("monitor.action.openProcesses"),
          icon: "jump",
          keywords: ["processes", "kill", "process manager", "进程管理"],
          section: "page",
          onSelect: () => openProcesses?.(),
        },
      );
      break;
    }
    case "notes": {
      const { note } = context;
      if (note) {
        const noteTitle = note.title || note.dailyDate || deps.t("notes.untitled");
        actions.push(
          {
            id: "note.open",
            icon: "open",
            title: deps.t("notes.action.open"),
            section: "primary",
            shortcut: ["↩"],
            onSelect: () => deps.openNote?.(note.id),
          },
          {
            id: "note.copy",
            icon: "copy",
            title: deps.t("notes.action.copy"),
            section: "copy",
            shortcut: modKeys(deps.platform, "⇧", "C"),
            hotkey: { key: "c", mod: true, shift: true },
            onSelect: () => deps.copyText(note.content, deps.t("notes.notice.copied")),
          },
          {
            id: "note.pin",
            icon: note.pinned ? "unpin" : "pin",
            title: deps.t(note.pinned ? "notes.action.unpin" : "notes.action.pin"),
            section: "manage",
            shortcut: modKeys(deps.platform, "⇧", "P"),
            hotkey: { key: "p", mod: true, shift: true },
            onSelect: () => deps.togglePinNote?.(note.id, note.pinned),
          },
        );
        actions.push({
          id: "note.delete",
          icon: "remove",
          title: deps.t("notes.action.delete"),
          section: "destructive",
          destructive: true,
          onSelect: () =>
            deps.confirm({
              title: deps.t("notes.action.delete"),
              message: deps.t("notes.action.deleteConfirm", { name: noteTitle }),
              destructive: true,
              onConfirm: () => deps.deleteNote?.(note.id, noteTitle),
            }),
        });
      }
      actions.push(
        {
          id: "note.create",
          icon: "create",
          title: deps.t("notes.action.create"),
          section: "page",
          onSelect: () => deps.createNote?.(),
        },
        {
          id: "note.createDaily",
          icon: "create",
          title: deps.t("notes.action.createDaily"),
          section: "page",
          onSelect: () => deps.createDailyNote?.(),
        },
      );
      break;
    }
    case "window-layout": {
      const { preset, enabled } = context;
      if (preset) {
        actions.push(
          {
            id: "layout-preview",
            title: deps.t("window.action.simulatePreview"),
            icon: "preview",
            shortcut: ["↩"],
            section: "primary",
            disabled: !enabled,
            onSelect: () => {
              if (!enabled) return;
              deps.previewLayout?.(preset.id);
            },
          },
          {
            id: "layout-apply-real",
            title: deps.t("window.action.applyReal"),
            icon: "open",
            section: "manage",
            disabled: !enabled,
            onSelect: () => {
              if (!enabled) return;
              deps.applyLayoutReal?.(preset.id);
            },
          },
          {
            id: "layout-copy-id",
            title: deps.t("window.action.copyId"),
            icon: "copy",
            shortcut: modKeys(deps.platform, "⇧", "C"),
            hotkey: { key: "c", mod: true, shift: true },
            section: "copy",
            onSelect: () => deps.copyText(preset.id, deps.t("window.action.idCopied")),
          },
        );
      }
      actions.push({
        id: "layout-open-settings",
        title: deps.t("window.action.openSettings"),
        icon: "settings",
        section: "page",
        onSelect: () => deps.openSettings("commands"),
      });
      break;
    }
    case "browser":
      if (deps.activateBrowserTab) {
        actions.push({
          id: "browser-tab-activate",
          title: deps.t("browser.action.switchTo"),
          icon: "open",
          shortcut: ["↩"],
          section: "primary",
          onSelect: () => deps.activateBrowserTab?.(context.tab),
        });
      }
      actions.push({
        id: "browser-tab-copy-url",
        title: deps.t("action.copyLink"),
        icon: "link",
        shortcut: modKeys(deps.platform, "⇧", "C"),
        hotkey: { key: "c", mod: true, shift: true },
        keywords: ["copy", "url", "link", "链接", "复制"],
        section: "copy",
        onSelect: () => deps.copyText(context.tab.url, deps.t("action.linkCopied")),
      });
      actions.push({
        id: "browser-tab-copy-title",
        title: deps.t("browser.action.copyTitle"),
        icon: "copy",
        keywords: ["copy", "title", "tab", "标题", "复制"],
        section: "copy",
        onSelect: () => deps.copyText(context.tab.title, deps.t("browser.action.titleCopied")),
      });
      if (deps.closeBrowserTab) {
        actions.push({
          id: "browser-tab-close",
          title: deps.t("browser.action.closeTab"),
          icon: "remove",
          shortcut: modKeys(deps.platform, "⌫"),
          hotkey: { key: "Backspace", mod: true },
          section: "danger",
          destructive: true,
          onSelect: () =>
            deps.confirm({
              title: deps.t("browser.action.closeTab"),
              message: deps.t("browser.action.closeTabConfirm", {
                title: context.tab.title,
              }),
              destructive: true,
              onConfirm: () => deps.closeBrowserTab?.(context.tab),
            }),
        });
      }
      break;
    case "bookmarks":
      actions.push(
        {
          id: "bookmark-open",
          title: deps.t("footer.open"),
          icon: "open",
          shortcut: ["↩"],
          section: "primary",
          onSelect: () => deps.openBookmark(context.bookmark.bookmark.url),
        },
        {
          id: "bookmark-copy-url",
          title: deps.t("action.copyLink"),
          icon: "link",
          shortcut: modKeys(deps.platform, "⇧", "C"),
          hotkey: { key: "c", mod: true, shift: true },
          keywords: ["copy", "url", "link", "链接", "复制"],
          section: "copy",
          onSelect: () =>
            deps.copyText(context.bookmark.bookmark.url, deps.t("action.linkCopied")),
        },
        {
          id: "bookmark-copy-title",
          title: deps.t("bookmarks.action.copyTitle"),
          icon: "copy",
          keywords: ["copy", "title", "bookmark", "标题", "复制"],
          section: "copy",
          onSelect: () =>
            deps.copyText(context.bookmark.bookmark.title, deps.t("bookmarks.action.titleCopied")),
        },
      );
      // A bookmark belongs to the browser: saving it as a quick link creates
      // a Flickdash copy and never touches the source bookmark.
      if (deps.saveQuicklink) {
        const save = deps.saveQuicklink;
        actions.push({
          id: "bookmark-save-quicklink",
          title: deps.t("bookmarks.action.saveQuicklink"),
          icon: "create",
          keywords: ["save", "quicklink", "bookmark", "保存", "快捷链接"],
          section: "manage",
          onSelect: () => save(context.bookmark.bookmark.url),
        });
      }
      break;
    case "packages": {
      const label = deps.providerLabel(context.pkg.provider);
      const command = formatPackageUpgradeCommand(context.pkg);
      actions.push(
        {
          id: "package-upgrade",
          title: deps.t("packages.action.upgrade"),
          icon: "upgrade",
          shortcut: ["↩"],
          section: "primary",
          onSelect: () => deps.upgradePackage(context.pkg),
        },
        ...(deps.upgradePackageInTerminal
          ? [
              {
                id: "package-upgrade-terminal",
                title: deps.t("packages.action.upgradeInTerminal"),
                icon: "terminal" as const,
                keywords: ["terminal", "brew", "终端", "升级"],
                section: "manage" as const,
                onSelect: () => deps.upgradePackageInTerminal?.(context.pkg),
              },
            ]
          : []),
        {
          id: "package-upgrade-all",
          title: deps.t("packages.action.upgradeAll", { provider: label }),
          icon: "upgradeAll",
          section: "manage",
          onSelect: () => deps.upgradeAllPackages(context.pkg.provider),
        },
        {
          id: "package-diagnostics",
          title: deps.t("packages.action.diagnostics", { provider: label }),
          icon: "diagnostics",
          section: "manage",
          onSelect: () => deps.diagnosePackages(context.pkg.provider),
        },
        {
          id: "package-copy-command",
          title: deps.t("packages.action.copyCommand"),
          icon: "copy",
          shortcut: modKeys(deps.platform, "⇧", "C"),
          hotkey: { key: "c", mod: true, shift: true },
          keywords: ["copy", "command", "terminal", "命令", "复制"],
          section: "copy",
          onSelect: () => deps.copyText(command, deps.t("packages.action.commandCopied")),
        },
        {
          id: "package-copy-id",
          title: deps.t("packages.action.copyId"),
          icon: "copy",
          keywords: ["copy", "id", "package", "复制"],
          section: "copy",
          onSelect: () => deps.copyText(context.pkg.id, deps.t("packages.action.idCopied")),
        },
      );
      break;
    }
    case "emoji": {
      const pasteTitle = context.previousAppName
        ? deps.t("footer.pasteToApp", { name: context.previousAppName })
        : deps.t("emoji.action.paste");
      const copyTitle = deps.t("emoji.action.copy");
      const primaryIsCopy = context.primaryAction === "copy";
      const codePoint = formatCodePoints(context.renderedChar);
      const htmlEntity = formatHtmlEntity(context.renderedChar);
      const name = displayEmojiName(context.entry, deps.locale ?? "zh-CN");
      actions.push(
        primaryIsCopy
          ? {
              id: "emoji-copy",
              title: copyTitle,
              icon: "copy",
              shortcut: ["↩"],
              keywords: ["copy", "clipboard", "复制"],
              section: "primary",
              onSelect: () => deps.copyEmoji?.(context.entry),
            }
          : {
              id: "emoji-paste",
              title: pasteTitle,
              icon: "paste",
              shortcut: ["↩"],
              keywords: ["paste", "insert", "粘贴", "输入"],
              section: "primary",
              onSelect: () => deps.pasteEmoji?.(context.entry),
            },
        primaryIsCopy
          ? {
              id: "emoji-paste",
              title: pasteTitle,
              icon: "paste",
              shortcut: modKeys(deps.platform, "↵"),
              hotkey: { key: "Enter", mod: true },
              keywords: ["paste", "insert", "粘贴", "输入"],
              section: "item",
              onSelect: () => deps.pasteEmoji?.(context.entry),
            }
          : {
              id: "emoji-copy",
              title: copyTitle,
              icon: "copy",
              shortcut: modKeys(deps.platform, "↵"),
              hotkey: { key: "Enter", mod: true },
              keywords: ["copy", "clipboard", "复制"],
              section: "item",
              onSelect: () => deps.copyEmoji?.(context.entry),
            },
        {
          id: "emoji-pin",
          title: deps.t(context.isPinned ? "emoji.action.unpin" : "emoji.action.pin"),
          icon: context.isPinned ? "unpin" : "pin",
          shortcut: modKeys(deps.platform, "⇧", "P"),
          hotkey: { key: "p", mod: true, shift: true },
          keywords: ["pin", "unpin", "favorite", "置顶", "收藏"],
          section: "manage",
          onSelect: () => deps.togglePinEmoji?.(context.entry),
        },
        {
          id: "emoji-copy-codepoint",
          title: deps.t("emoji.action.copyCodePoint"),
          icon: "unicode",
          keywords: ["unicode", "codepoint", "hex", codePoint, "编码"],
          section: "copy",
          onSelect: () => deps.copyText(codePoint, deps.t("emoji.codePointCopied")),
        },
        {
          id: "emoji-copy-html",
          title: deps.t("emoji.action.copyHtmlEntity"),
          icon: "html",
          keywords: ["html", "entity", htmlEntity, "实体"],
          section: "copy",
          onSelect: () => deps.copyText(htmlEntity, deps.t("emoji.htmlEntityCopied")),
        },
        {
          id: "emoji-copy-name",
          title: deps.t("emoji.action.copyName"),
          icon: "copy",
          keywords: ["name", "title", "名称", "复制"],
          section: "copy",
          onSelect: () => deps.copyText(name, deps.t("emoji.nameCopied")),
        },
        {
          id: "emoji-open-settings",
          title: deps.t("emoji.action.openSettings"),
          icon: "settings",
          keywords: ["skin", "tone", "settings", "preferences", "肤色", "设置"],
          section: "manage",
          onSelect: () => deps.openSettings("emoji"),
        },
      );
      break;
    }
    case "apple-shortcuts": {
      const { shortcut } = context;
      actions.push(
        {
          id: "apple-shortcut-run",
          title: deps.t("appleShortcuts.action.run"),
          icon: "run",
          shortcut: ["↵"],
          section: "primary",
          onSelect: () => deps.runAppleShortcut?.(shortcut.name),
        },
        {
          id: "apple-shortcut-view",
          title: deps.t("appleShortcuts.action.openInApp"),
          icon: "external",
          keywords: ["edit", "view", "shortcuts", "编辑", "打开"],
          section: "item",
          onSelect: () => deps.viewAppleShortcut?.(shortcut.name),
        },
        {
          id: "apple-shortcut-copy-name",
          title: deps.t("appleShortcuts.action.copyName"),
          icon: "copy",
          keywords: ["copy", "name", "复制", "名称"],
          section: "copy",
          onSelect: () =>
            deps.copyText(shortcut.name, deps.t("appleShortcuts.nameCopied")),
        },
        {
          id: "apple-shortcut-settings",
          title: deps.t("appleShortcuts.action.openSettings"),
          icon: "settings",
          section: "manage",
          onSelect: () => deps.openSettings("apple-shortcuts"),
        },
      );
      break;
    }
    case "powertoys": {
      actions.push(
        {
          id: "powertoys-refresh",
          title: deps.t("powertoys.refresh"),
          icon: "refresh",
          section: "primary",
          onSelect: () => deps.refreshPowerToys?.(),
        },
        {
          id: "powertoys-settings",
          title: deps.t("powertoys.action.openSettings"),
          icon: "settings",
          section: "manage",
          onSelect: () => deps.openSettings("powertoys"),
        },
      );
      break;
    }
    case "root": {
      const directUrl = directUrlForResult(context.result);
      if (directUrl) {
        actions.push(...directUrlActions(context.result, directUrl, deps));
        break;
      }
      const providers = ROOT_PROVIDER_REGISTRY[context.result.kind];
      if (context.result.kind !== "file") {
        const link = linkActionState(context);
        const appRunning =
          context.result.kind === "app" && context.details?.isRunning === true;
        // "Switch to" is only promised when the backend confirmed the app is
        // running and can be brought to the front; otherwise it is "Open".
        const title =
          context.result.kind === "snippet"
            ? deps.t("snippets.expand")
            : context.result.kind === "calculator"
              ? deps.t("footer.copy")
              : link
                ? link.active
                  ? deps.t("footer.open")
                  : link.template
                    ? deps.t("home.filter.fillArgument")
                    : deps.t("footer.open")
                : appRunning
                  ? deps.t("action.switchToApp", {
                      name: deps.translateText(context.result.title),
                    })
                  : deps.t("footer.open");
        actions.push({
          id: "open",
          title,
          icon: "open",
          shortcut: ["↩"],
          section: "primary",
          // A template whose input is open needs a real value before it can
          // open; opening then uses the very URL the copy action offers.
          disabled: Boolean(link?.active && (!link.valid || !deps.openQuickLink)),
          onSelect: () =>
            link?.active ? deps.openQuickLink?.() : deps.runResult(context.result),
        });
      }
      for (const provider of providers) {
        actions.push(...provider(context, deps));
      }
      break;
    }
    case "none":
      break;
    default:
      context satisfies never;
  }

  actions.push({
    id: "settings",
    title: deps.t("footer.settings"),
    icon: "settings",
    shortcut: modKeys(deps.platform, ","),
    hotkey: { key: ",", mod: true },
    keywords: ["settings", "preferences", "设置", "偏好"],
    section: "app",
    onSelect: () => deps.openSettings(),
  });

  return sortActionsBySection(actions);
}
