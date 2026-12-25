import type { ActionItem } from "../components/ActionPanel";
import type { MessageKey } from "../locales";
import type { SettingsSection } from "../hooks/useLauncher";
import type { BookmarkMatchItem } from "../lib/bookmarks";
import type {
  AppControlAction,
  CommandDetails,
  PackageRow,
  ProcessRow,
  UninstallRow,
} from "../ipc";
import type { CommandKind, FileRow, SearchResult, Snippet } from "../types";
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
  | { type: "uninstall"; entry: UninstallRow }
  | { type: "processes"; process: ProcessRow }
  | { type: "bookmarks"; bookmark: BookmarkMatchItem }
  | { type: "packages"; pkg: PackageRow }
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
  upgradePackage: (entry: PackageRow) => void;
  upgradePackageInTerminal?: (entry: PackageRow) => void;
  upgradeAllPackages: (provider: string) => void;
  diagnosePackages: (provider: string) => void;
  openPackagesView: (initialQuery?: string) => void;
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
        icon: "⌖",
        shortcut: modKeys(deps.platform, "↵"),
        hotkey: { key: "Enter", mod: true },
        keywords: ["reveal", "finder", "explorer", "show", "打开所在位置", "访达", "资源管理器"],
        section: "item",
        onSelect: () => deps.revealPath(path),
      },
      {
        id: "app-copy-path",
        title: deps.t("files.action.copyPath"),
        icon: "⧉",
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
    icon: "⧉",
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
      icon: "⧉",
      keywords: ["bundle", "id", "identifier", "复制"],
      section: "copy",
      onSelect: () => deps.copyText(bundleId, deps.t("action.bundleIdCopied")),
    });
  }
  actions.push({
    id: "app-configure-alias",
    title: deps.t("action.configureAlias"),
    icon: "⌕",
    keywords: ["alias", "shortcut", "别名", "关键词"],
    section: "manage",
    onSelect: () => deps.openSettings("aliases"),
  });
  if (uninstallId) {
    const appName = deps.translateText(result.title);
    actions.push({
      id: "app-uninstall",
      title: deps.t("action.uninstallApp"),
      icon: "🗑",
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
      icon: "◌",
      keywords: ["hide", "conceal", "隐藏", "应用"],
      section: "manage",
      onSelect: () => deps.controlApp(result.id, appName, "hide"),
    });
  }
  actions.push(
    {
      id: "app-restart",
      title: deps.t("action.restartApp"),
      icon: "↻",
      shortcut: modKeys(deps.platform, "R"),
      hotkey: { key: "r", mod: true },
      keywords: ["restart", "relaunch", "重启", "重新启动"],
      section: "manage",
      onSelect: () => deps.controlApp(result.id, appName, "restart"),
    },
    {
      id: "app-quit",
      title: deps.t("action.quitApp"),
      icon: "⊗",
      shortcut: deps.platform === "macos" ? ["⌃", "⇧", "Q"] : ["Ctrl", "Shift", "Q"],
      keywords: ["quit", "close", "exit", "退出", "关闭"],
      section: "destructive",
      destructive: true,
      onSelect: () => deps.controlApp(result.id, appName, "quit"),
    },
    {
      id: "app-force-quit",
      title: deps.t("action.forceQuitApp"),
      icon: "✕",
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
      icon: "↑",
      keywords: ["upgrade", "update", "package", match.provider, "更新", "升级", "软件包"],
      section: "manage",
      onSelect: () => deps.upgradePackage(match),
    },
    {
      id: "app-open-in-packages",
      title: deps.t("action.openInPackages"),
      icon: "◈",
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
      icon: "✎",
      shortcut: modKeys(deps.platform, "E"),
      hotkey: { key: "e", mod: true },
      keywords: ["edit", "quicklink", "link", "编辑", "快速链接"],
      section: "manage",
      onSelect: () => deps.editLink(linkId, linkName, target ?? ""),
    },
    {
      id: "link-duplicate",
      title: deps.t("action.duplicateLink"),
      icon: "⧉",
      shortcut: modKeys(deps.platform, "D"),
      hotkey: { key: "d", mod: true },
      keywords: ["duplicate", "copy", "clone", "quicklink", "link", "复制", "快速链接"],
      section: "manage",
      onSelect: () => deps.duplicateLink(linkName, target ?? ""),
    },
    {
      id: "link-copy-name",
      title: deps.t("action.copyName"),
      icon: "⧉",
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
      icon: "⧉",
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
    icon: "🗑",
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
      icon: "⧉",
      shortcut: modKeys(deps.platform, "⇧", "C"),
      hotkey: { key: "c", mod: true, shift: true },
      keywords: ["copy", "snippet", "复制", "片段"],
      section: "copy",
      onSelect: () => deps.copySnippetByKeyword(result.subtitle ?? result.id),
    },
    {
      id: "snippet-manage",
      title: deps.t("action.editSnippet"),
      icon: "✎",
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
      icon: "⧉",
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
      icon: "⧉",
      keywords: ["copy", "expression", "formula", "表达式", "复制"],
      section: "copy",
      onSelect: () => deps.copyText(expression, deps.t("action.expressionCopied")),
    });
    actions.push({
      id: "calc-copy-equation",
      title: deps.t("action.copyEquation"),
      icon: "⧉",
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
      icon: "↩",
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
      icon: "⧉",
      shortcut: modKeys(deps.platform, "⇧", "C"),
      hotkey: { key: "c", mod: true, shift: true },
      keywords: ["copy", "id", "command", "复制"],
      section: "copy",
      onSelect: () => deps.copyText(result.id, deps.t("action.commandIdCopied")),
    },
    {
      id: "command-configure-alias",
      title: deps.t("action.configureAlias"),
      icon: "⌕",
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
      icon: isFavorite ? "☆" : "★",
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
        icon: "↑",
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
        icon: "⤒",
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
        icon: "↓",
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
          icon: "↩",
          shortcut: ["↩"],
          section: "primary",
          onSelect: () => deps.openFile(context.file, context.index),
        },
        ...(deps.previewFile
          ? [
              {
                id: "file-quick-look",
                title: deps.t("files.action.quickLook"),
                icon: "◉",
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
          icon: "⌖",
          shortcut: modKeys(deps.platform, "↵"),
          hotkey: { key: "Enter", mod: true },
          keywords: ["reveal", "finder", "explorer", "访达", "资源管理器"],
          section: "primary",
          onSelect: () => deps.revealPath(context.file.path),
        },
        {
          id: "file-copy-path",
          title: deps.translateText("files.action.copyPath"),
          icon: "⧉",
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
          icon: "↩",
          shortcut: ["↩"],
          section: "primary",
          onSelect: () => deps.expandSnippet(context.index),
        },
        {
          id: "snippet-copy",
          title: deps.t("action.copySnippet"),
          icon: "⧉",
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
        icon: "↓",
        shortcut: ["↩"],
        section: "destructive",
        destructive: true,
        onSelect: () => deps.uninstallById(context.entry.id, context.entry.name),
      });
      break;
    case "processes":
      actions.push(
        {
          id: "process-terminate",
          title: deps.t("process.action.terminate"),
          icon: "⏹",
          shortcut: ["↩"],
          section: "primary",
          onSelect: () => deps.killProcess(context.process, false),
        },
        {
          id: "process-force-kill",
          title: deps.t("process.action.forceKill"),
          icon: "✕",
          section: "destructive",
          destructive: true,
          onSelect: () => deps.killProcess(context.process, true),
        },
      );
      break;
    case "bookmarks":
      actions.push(
        {
          id: "bookmark-open",
          title: deps.t("footer.open"),
          icon: "↩",
          shortcut: ["↩"],
          section: "primary",
          onSelect: () => deps.openBookmark(context.bookmark.bookmark.url),
        },
        {
          id: "bookmark-copy-url",
          title: deps.t("action.copyLink"),
          icon: "⧉",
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
          icon: "↑",
          shortcut: ["↩"],
          section: "primary",
          onSelect: () => deps.upgradePackage(context.pkg),
        },
        ...(deps.upgradePackageInTerminal
          ? [
              {
                id: "package-upgrade-terminal",
                title: deps.t("packages.action.upgradeInTerminal"),
                icon: "⌘",
                keywords: ["terminal", "brew", "终端", "升级"],
                section: "manage" as const,
                onSelect: () => deps.upgradePackageInTerminal?.(context.pkg),
              },
            ]
          : []),
        {
          id: "package-upgrade-all",
          title: deps.t("packages.action.upgradeAll", { provider: label }),
          icon: "⇧",
          section: "manage",
          onSelect: () => deps.upgradeAllPackages(context.pkg.provider),
        },
        {
          id: "package-diagnostics",
          title: deps.t("packages.action.diagnostics", { provider: label }),
          icon: "✚",
          section: "manage",
          onSelect: () => deps.diagnosePackages(context.pkg.provider),
        },
        {
          id: "package-copy-command",
          title: deps.t("packages.action.copyCommand"),
          icon: "⧉",
          shortcut: modKeys(deps.platform, "⇧", "C"),
          hotkey: { key: "c", mod: true, shift: true },
          keywords: ["copy", "command", "terminal", "命令", "复制"],
          section: "copy",
          onSelect: () => deps.copyText(command, deps.t("packages.action.commandCopied")),
        },
        {
          id: "package-copy-id",
          title: deps.t("packages.action.copyId"),
          icon: "⧉",
          keywords: ["copy", "id", "package", "复制"],
          section: "copy",
          onSelect: () => deps.copyText(context.pkg.id, deps.t("packages.action.idCopied")),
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
        icon: "↩",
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
    icon: "⚙",
    shortcut: modKeys(deps.platform, ","),
    hotkey: { key: ",", mod: true },
    keywords: ["settings", "preferences", "设置", "偏好"],
    section: "app",
    onSelect: () => deps.openSettings(),
  });

  return sortActionsBySection(actions);
}
