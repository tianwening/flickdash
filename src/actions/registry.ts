import type { ActionItem } from "../components/ActionPanel";
import type { MessageKey } from "../locales";
import type { SettingsSection } from "../hooks/useLauncher";
import type { BookmarkMatchItem } from "../lib/bookmarks";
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
  ProcessRow,
  UninstallRow,
} from "../ipc";
import type { LayoutPreset } from "../lib/windowLayout";
import type { CommandKind, FileRow, Note, SearchResult, Snippet } from "../types";
import { platformModifierKeys, sortActionsBySection } from "../interaction/contract";

export type ActionContext =
  | {
      type: "root";
      result: SearchResult;
      details: CommandDetails | null;
      packageRows: PackageRow[];
      favoriteIds?: string[];
    }
  | { type: "files"; file: FileRow; index: number }
  | { type: "snippets"; snippet: Snippet; index: number }
  | { type: "notes"; note: Note | null }
  | { type: "window-layout"; preset: LayoutPreset | null; enabled: boolean }
  | { type: "uninstall"; entry: UninstallRow }
  | { type: "processes"; process: ProcessRow }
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
  deleteLink: (id: string, name: string) => void;
  killProcess: (entry: ProcessRow, force: boolean) => void;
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
  if (uninstallId) {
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
          message: deps.t("action.uninstallAppConfirm", { name: appName }),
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

function rootLinkProvider(
  context: Extract<ActionContext, { type: "root" }>,
  deps: ActionDeps,
): ActionItem[] {
  const { result, details } = context;
  if (result.kind !== "link") return [];
  const target = details?.target ?? result.subtitle ?? null;
  const linkName = deps.translateText(result.title);
  const linkId = result.id.startsWith("link:") ? result.id.slice("link:".length) : result.id;
  const actions: ActionItem[] = [
    {
      id: "link-edit",
      title: deps.t("action.editLink"),
      icon: "edit",
      shortcut: modKeys(deps.platform, "E"),
      hotkey: { key: "e", mod: true },
      keywords: ["edit", "quicklink", "link", "编辑", "快速链接"],
      section: "manage",
      onSelect: () => deps.editLink(linkId, linkName, target ?? ""),
    },
    {
      id: "link-duplicate",
      title: deps.t("action.duplicateLink"),
      icon: "duplicate",
      shortcut: modKeys(deps.platform, "D"),
      hotkey: { key: "d", mod: true },
      keywords: ["duplicate", "copy", "clone", "quicklink", "link", "复制", "快速链接"],
      section: "manage",
      onSelect: () => deps.duplicateLink(linkName, target ?? ""),
    },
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
  ];
  if (target) {
    actions.push({
      id: "link-copy-url",
      title: deps.t("action.copyLink"),
      icon: "link",
      shortcut: modKeys(deps.platform, "⇧", "C"),
      hotkey: { key: "c", mod: true, shift: true },
      keywords: ["copy", "url", "link", "链接", "复制"],
      section: "copy",
      onSelect: () => deps.copyText(target, deps.t("action.linkCopied")),
    });
  }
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
  return actions;
}

function rootSnippetProvider(
  context: Extract<ActionContext, { type: "root" }>,
  deps: ActionDeps,
): ActionItem[] {
  const { result } = context;
  if (result.kind !== "snippet") return [];
  return [
    {
      id: "snippet-copy",
      title: deps.t("action.copySnippet"),
      icon: "copy",
      shortcut: modKeys(deps.platform, "⇧", "C"),
      hotkey: { key: "c", mod: true, shift: true },
      keywords: ["copy", "snippet", "复制", "片段"],
      section: "copy",
      onSelect: () => deps.copySnippetByKeyword(result.subtitle ?? result.id),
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
    {
      id: "calc-copy-result",
      title: deps.t("action.copyResult"),
      icon: "copy",
      shortcut: modKeys(deps.platform, "⇧", "C"),
      hotkey: { key: "c", mod: true, shift: true },
      keywords: ["copy", "result", "answer", "结果", "复制"],
      section: "copy",
      onSelect: () => deps.copyText(answer, deps.t("action.resultCopied")),
    },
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
      section: "secondary",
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
        section: "secondary",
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
        section: "secondary",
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
        section: "secondary",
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

/**
 * Registration-time isolation: each `CommandKind` has its own provider bucket.
 * Adding or changing actions for `app` can never leak into `link`, `snippet`, etc.
 */
export const ROOT_PROVIDER_REGISTRY: Record<CommandKind, Array<ActionProvider<RootContext>>> = {
  app: [rootAppProvider, rootAppLifecycleProvider, rootPackageLinkProvider, rootFavoriteProvider],
  link: [rootLinkProvider, rootFavoriteProvider],
  snippet: [rootSnippetProvider],
  calculator: [rootCalculatorProvider],
  builtin: [rootCommandMetaProvider, rootFavoriteProvider],
  plugin: [rootCommandMetaProvider, rootFavoriteProvider],
  file: [],
};

export function buildActionsForContext(context: ActionContext, deps: ActionDeps): ActionItem[] {
  const actions: ActionItem[] = [];

  switch (context.type) {
    case "files":
      actions.push(
        {
          id: "file-open",
          title: deps.t("files.action.open"),
          icon: "open",
          shortcut: ["↩"],
          section: "primary",
          onSelect: () => deps.openFile(context.file, context.index),
        },
        ...(deps.previewFile
          ? [
              {
                id: "file-quick-look",
                title: deps.t("files.action.quickLook"),
                icon: "preview" as const,
                shortcut: modKeys(deps.platform, "Y"),
                hotkey: { key: "y", mod: true },
                keywords: ["preview", "quick", "look", "预览", "快速查看"],
                section: "primary" as const,
                onSelect: () => deps.previewFile?.(context.file),
              },
            ]
          : []),
        {
          id: "file-reveal",
          title: deps.t("files.action.reveal"),
          icon: "reveal",
          shortcut: modKeys(deps.platform, "↵"),
          hotkey: { key: "Enter", mod: true },
          keywords: ["reveal", "finder", "explorer", "访达", "资源管理器"],
          section: "primary",
          onSelect: () => deps.revealPath(context.file.path),
        },
        {
          id: "file-copy-path",
          title: deps.translateText("files.action.copyPath"),
          icon: "copy",
          shortcut: modKeys(deps.platform, "⇧", "C"),
          hotkey: { key: "c", mod: true, shift: true },
          keywords: ["copy", "path", "路径", "复制"],
          section: "copy",
          onSelect: () => deps.copyText(context.file.path, deps.translateText("files.action.pathCopied")),
        },
      );
      break;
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
        {
          id: "snippet-copy",
          title: deps.t("action.copySnippet"),
          icon: "copy",
          shortcut: modKeys(deps.platform, "⇧", "C"),
          hotkey: { key: "c", mod: true, shift: true },
          keywords: ["copy", "snippet", "复制", "片段"],
          section: "copy",
          onSelect: () => deps.copyText(context.snippet.body, deps.t("action.snippetCopied")),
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
            message: deps.t("action.uninstallAppConfirm", { name: context.entry.name }),
            destructive: true,
            onConfirm: () => deps.uninstallById(context.entry.id, context.entry.name),
          }),
      });
      break;
    case "processes":
      actions.push(
        {
          id: "process-terminate",
          title: deps.t("process.action.terminate"),
          icon: "stop",
          shortcut: ["↩"],
          section: "primary",
          onSelect: () => deps.killProcess(context.process, false),
        },
        {
          id: "process-force-kill",
          title: deps.t("process.action.forceKill"),
          icon: "close",
          section: "destructive",
          destructive: true,
          onSelect: () =>
            deps.confirm({
              title: deps.t("process.action.forceKill"),
              message: deps.t("process.action.forceKillConfirm", {
                name: context.process.name,
                pid: context.process.pid,
              }),
              destructive: true,
              onConfirm: () => deps.killProcess(context.process, true),
            }),
        },
      );
      break;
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
      if (deps.closeBrowserTab) {
        actions.push({
          id: "browser-tab-close",
          title: deps.t("browser.action.closeTab"),
          icon: "remove",
          shortcut: modKeys(deps.platform, "⌫"),
          hotkey: { key: "Backspace", mod: true },
          section: "danger",
          onSelect: () => deps.closeBrowserTab?.(context.tab),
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
      );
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
          section: "open",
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
    case "root":
      actions.push({
        id: "open",
        title:
          context.result.kind === "snippet"
            ? deps.t("snippets.expand")
            : context.result.kind === "calculator"
              ? deps.t("footer.copy")
              : deps.t("footer.open"),
        icon: "open",
        shortcut: ["↩"],
        section: "primary",
        onSelect: () => deps.runResult(context.result),
      });
      for (const provider of ROOT_PROVIDER_REGISTRY[context.result.kind] ?? []) {
        actions.push(...provider(context, deps));
      }
      break;
    case "none":
      break;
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
