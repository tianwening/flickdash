import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  Activity,
  Blocks,
  Bookmark,
  ClipboardList,
  Cpu,
  FileSearch as FileSearchIcon,
  FileText,
  Info,
  Keyboard,
  LayoutGrid,
  Package,
  Scissors,
  Settings,
  SlidersHorizontal,
  Smile,
  Store,
  Trash2,
} from "lucide-react";

import { BookmarksView } from "./components/BookmarksView";
import { NotesView } from "./components/NotesView";
import { EmojiPickerView } from "./components/EmojiPickerView";
import { KillProcessView } from "./components/KillProcessView";
import { PackagesView, providerLabel } from "./components/PackagesView";
import { SystemMonitorView } from "./components/SystemMonitorView";
import { UninstallView } from "./components/UninstallView";
import { ExtensionStoreView } from "./components/ExtensionStoreView";
import { OverlayScrollbar } from "./components/OverlayScrollbar";
import {
  aliasList,
  appControl,
  bookmarkOpen,
  clipWrite,
  commandDetails,
  fileOpen,
  fileReveal,
  linkAdd,
  linkRemove,
  linkUpdate,
  onEvent,
  panelSetHeight,
  panelStartDrag,
  previewOpen,
  snippetExpand,
  uninstallRun,
  type CommandDetails,
} from "./ipc";
import { buildActionsForContext, type ActionContext } from "./actions/registry";
import { ActionPanel, type ActionItem } from "./components/ActionPanel";
import {
  ClipboardHistory,
  CONTENT_TYPE_LABELS,
  type ClipboardTypeFilter,
} from "./components/ClipboardHistory";
import { ConfirmDialog } from "./components/ConfirmDialog";
import { QuicklinkFormDialog, type QuicklinkFormMode } from "./components/QuicklinkFormDialog";
import { ErrorBoundary } from "./components/ErrorBoundary";
import { FileSearch } from "./components/FileSearch";
import { FilterDropdown, type FilterOption } from "./components/FilterDropdown";
import { Footer } from "./components/Footer";
import { OnboardingView } from "./components/OnboardingView";
import { isOnboardingCompleted } from "./components/settings/importHistory";
import { PluginView } from "./components/PluginView";
import { looksLikeMathExpression } from "./lib/calculatorDisplay";
import { isFallbackResult } from "./lib/fallbackCommands";
import { ResultList } from "./components/ResultList";
import { EmptyState } from "./components/ui/EmptyState";
import { SearchBar } from "./components/SearchBar";
import { SnippetsView } from "./components/SnippetsView";
import { ToastStack } from "./components/ToastStack";
import { WindowLayoutView } from "./components/WindowLayoutView";
import SettingsView from "./components/SettingsView";
import { useLauncher } from "./hooks/useLauncher";
import { useI18n } from "./i18n/i18n";
import {
  isActionShortcut,
  isFilterShortcut,
  platformModifier,
} from "./interaction/contract";
import type { ConfirmRequest } from "./types";
import { getQuickLinkPlaceholderLabel, isParameterizedQuickLink } from "./lib/quicklink";

import { errorMessage, translateText } from "./i18n/i18n";
/**
 * The panel.
 *
 * The view only wires the controller to the components. Everything that
 * decides something lives in the controller or in the backend.
 */
/// Elements that keep their own behaviour instead of dragging the panel.
const DRAG_IGNORE_SELECTOR =
  'input, textarea, select, button, a, li, [role="button"], [role="switch"], ' +
  '[role="radio"], [contenteditable="true"], [data-no-drag]';

export default function App() {
  const { t } = useI18n();
  const launcher = useLauncher();
  const [showOnboarding, setShowOnboarding] = useState(() => !isOnboardingCompleted());
  const [clipTypeFilter, setClipTypeFilter] = useState<ClipboardTypeFilter>("all");
  const [clipFilterOpen, setClipFilterOpen] = useState(false);
  const [packageFilterOpen, setPackageFilterOpen] = useState(false);
  const [rootActionsOpen, setRootActionsOpen] = useState(false);
  const [rootMenuOpen, setRootMenuOpen] = useState(false);
  const [activeCommandDetails, setActiveCommandDetails] = useState<CommandDetails | null>(null);
  const [localConfirm, setLocalConfirm] = useState<{
    request: ConfirmRequest;
    onConfirm: () => void;
  } | null>(null);
  const [quicklinkDialog, setQuicklinkDialog] = useState<{
    mode: QuicklinkFormMode;
    id?: string;
    title: string;
    target: string;
  } | null>(null);
  const [quicklinkSaving, setQuicklinkSaving] = useState(false);
  const [quicklinkError, setQuicklinkError] = useState("");
  const [aliasesById, setAliasesById] = useState<Record<string, string[]>>({});
  const lastPanelHeightRef = useRef<number>(460);
  useEffect(() => {
    let cancelled = false;
    void aliasList()
      .then((list) => {
        if (cancelled) return;
        const map: Record<string, string[]> = {};
        for (const entry of list) {
          if (!entry.commandId || !entry.alias) continue;
          if (!map[entry.commandId]) map[entry.commandId] = [];
          map[entry.commandId].push(entry.alias);
        }
        setAliasesById(map);
      })
      .catch(() => undefined);
    return () => {
      cancelled = true;
    };
  }, []);
  const clipboardActionStateRef = useRef<{ title: string | undefined; actions: ActionItem[] }>({
    title: undefined,
    actions: [],
  });
  const handleClipboardActionState = useCallback(
    (title: string | undefined, actions: ActionItem[]) => {
      clipboardActionStateRef.current = { title, actions };
    },
    [],
  );
  const clipFilterOptions = useMemo<FilterOption<ClipboardTypeFilter>[]>(
    () =>
      (["all", "text", "link", "email", "code", "color", "image"] as ClipboardTypeFilter[]).map(
        (value) => ({
          value,
          label: CONTENT_TYPE_LABELS[value],
        }),
      ),
    [],
  );
  const {
    mode,
    query,
    results,
    searching,
    stale,
    selected,
    icons,
    items,
    pluginRoot,
    treeGeneration,
    sessionId,
    toasts,
    confirmRequest,
    replyConfirm,
    theme,
    material,
    platform,
    status,
    inputRef,
    listRef,
    placeholder,
    onKeyDown: launcherOnKeyDown,
    notify: launcherNotify,
  } = launcher;

  // Keep the selected row visible when the keyboard walks past the fold.
  useEffect(() => {
    const list = listRef.current;
    if (!list) return;
    if (selected === 0) {
      list.scrollTop = 0;
      const innerList = list.querySelector<HTMLElement>('ul[role="listbox"]');
      if (innerList) innerList.scrollTop = 0;
      return;
    }
    const row = list.querySelector(`[data-index="${selected}"]`);
    row?.scrollIntoView({ block: "nearest" });
  }, [selected, results, items, launcher.clipEntries, launcher.fileEntries, listRef]);

  const platformLabel = platform === "windows" ? "windows" : "macos";
  const packageFilterOptions: FilterOption[] = useMemo(() => {
    const options: FilterOption[] = [{ value: "all", label: t("packages.filter.all") }];
    for (const provider of launcher.packageProviders) {
      if (!provider.installed) continue;
      options.push({ value: provider.id, label: providerLabel(provider.id) });
    }
    options.push({ value: "duplicate", label: t("packages.filter.duplicate") });
    return options;
  }, [launcher.packageProviders, t]);
  const settingsHint = platformLabel === "macos" ? "⌘," : "Ctrl+,";
  const subview =
    mode === "clipboard" ||
    mode === "files" ||
    mode === "snippets" ||
    mode === "notes" ||
    mode === "window-layout" ||
    mode === "bookmarks" ||
    mode === "emoji" ||
    mode === "processes" ||
    mode === "monitor" ||
    mode === "uninstall" ||
    mode === "packages" ||
    mode === "store";
  // The keys of the panel are handled on the window, not on the panel
  // element. A key press only bubbles through the element that holds the
  // focus, so a handler on the panel stayed silent whenever the focus sat
  // outside of it — after a click on a heading, for example. Escape then
  // did nothing, and the settings could not be left.
  useEffect(() => {
    let active = true;
    let unlisten: (() => void) | null = null;
    void onEvent("launcher://create-quicklink", () => {
      setRootActionsOpen(false);
      setRootMenuOpen(false);
      setQuicklinkError("");
      setQuicklinkDialog({ mode: "create", title: "", target: "" });
    })
      .then((fn) => {
        if (!active) {
          fn();
          return;
        }
        unlisten = fn;
      })
      .catch(() => undefined);
    return () => {
      active = false;
      unlisten?.();
    };
  }, []);

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (
        rootActionsOpen ||
        rootMenuOpen ||
        localConfirm !== null ||
        quicklinkDialog !== null
      ) {
        return;
      }
      launcherOnKeyDown(event);
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [launcherOnKeyDown, localConfirm, quicklinkDialog, rootActionsOpen, rootMenuOpen]);

  useEffect(() => {
    const onWindowFocus = () => {
      if (mode === "settings" || rootActionsOpen || rootMenuOpen || clipFilterOpen) return;
      if (launcher.quickLinkTarget) {
        launcher.quickLinkInputRef.current?.focus();
        return;
      }
      inputRef.current?.focus();
    };
    window.addEventListener("focus", onWindowFocus);
    return () => window.removeEventListener("focus", onWindowFocus);
  }, [clipFilterOpen, inputRef, launcher.quickLinkInputRef, launcher.quickLinkTarget, mode, rootActionsOpen, rootMenuOpen]);

  useEffect(() => {
    if (mode !== "clipboard") {
      setClipFilterOpen(false);
    }
    if (mode !== "packages") {
      setPackageFilterOpen(false);
    }
    if (mode === "clipboard" || mode === "plugin" || mode === "settings") {
      setRootActionsOpen(false);
    }
    if (mode !== "root") {
      setRootMenuOpen(false);
    }
    const onKeyDown = (event: KeyboardEvent) => {
      if (mode === "clipboard" && isFilterShortcut(event)) {
        event.preventDefault();
        event.stopPropagation();
        setClipFilterOpen((prev) => !prev);
        return;
      }
      if (mode === "packages" && isFilterShortcut(event)) {
        event.preventDefault();
        event.stopPropagation();
        setPackageFilterOpen((prev) => !prev);
        return;
      }
      if (
        mode !== "plugin" &&
        mode !== "settings" &&
        isActionShortcut(event)
      ) {
        event.preventDefault();
        event.stopPropagation();
        setRootMenuOpen(false);
        setRootActionsOpen((prev) => !prev);
      }
    };
    window.addEventListener("keydown", onKeyDown, true);
    return () => window.removeEventListener("keydown", onKeyDown, true);
  }, [mode]);

  // The panel can be moved by its background, the way a launcher window
  // should behave. Interactive elements keep their own clicks.
  const startPanelDrag = useCallback((event: React.MouseEvent<HTMLDivElement>) => {
    if (event.button !== 0) return;
    const target = event.target as HTMLElement | null;
    if (!target || target.closest(DRAG_IGNORE_SELECTOR)) return;
    if (target.scrollHeight > target.clientHeight) {
      const rect = target.getBoundingClientRect();
      if (event.clientX >= rect.left + target.clientWidth) return;
    }
    void panelStartDrag().catch(() => undefined);
  }, []);

  const selectedRootResult = mode === "root" ? results[selected] ?? null : null;
  const activeQuickLink =
    launcher.quickLinkTarget ??
    (mode === "root" && isParameterizedQuickLink(selectedRootResult)
      ? selectedRootResult
      : null);
  const isCalculatorSelected =
    selectedRootResult !== null &&
    (selectedRootResult.kind === "calculator" ||
      selectedRootResult.id.startsWith("calc-history:"));
  const footerPrimaryLabel = useMemo(() => {
    const targetApp = launcher.hasFocusedInput ? launcher.previousAppName : null;
    if (isCalculatorSelected) {
      if (targetApp) return t("footer.pasteToApp", { name: targetApp });
      return launcher.hasFocusedInput ? t("footer.pasteResult") : t("footer.copyResult");
    }
    if (mode === "clipboard") {
      if (targetApp) return t("footer.pasteToApp", { name: targetApp });
      return t("footer.restore");
    }
    if (mode === "root" && selectedRootResult) {
      const targetTitle = translateText(selectedRootResult.title);
      if (selectedRootResult.kind === "plugin") {
        return t("footer.runTarget", { name: targetTitle });
      }
      if (selectedRootResult.kind === "snippet") {
        return targetApp
          ? t("footer.pasteToApp", { name: targetApp })
          : t("footer.previewExpand");
      }
      return t("footer.openTarget", { name: targetTitle });
    }
    return undefined;
  }, [isCalculatorSelected, launcher.hasFocusedInput, launcher.previousAppName, mode, selectedRootResult, t]);
  const accessoryCount = useMemo<number | null>(() => {
    if (mode === "root") {
      const hasRealResults = results.some((item) => !isFallbackResult(item));
      return hasRealResults ? results.length : null;
    }
    if (mode === "files" || mode === "snippets") return launcher.rowCount;
    return null;
  }, [mode, results, launcher.rowCount]);
  useEffect(() => {
    const desired = showOnboarding || mode === "settings" ? 480 : 460;
    if (Math.abs(desired - lastPanelHeightRef.current) < 2) return;
    lastPanelHeightRef.current = desired;
    void panelSetHeight(desired).catch(() => undefined);
  }, [showOnboarding, mode]);
  const selectedFile = mode === "files" ? launcher.fileEntries[selected] ?? null : null;
  const activePreviewFile = useMemo<{ name: string; path: string } | null>(() => {
    if (mode === "files" && selectedFile) {
      return {
        name: selectedFile.name,
        path: selectedFile.path,
      };
    }
    if (mode === "root" && selectedRootResult?.kind === "file") {
      return {
        name: selectedRootResult.title,
        path: selectedRootResult.id.startsWith("file:")
          ? selectedRootResult.id.slice(5)
          : selectedRootResult.id,
      };
    }
    return null;
  }, [mode, selectedFile, selectedRootResult]);

  useEffect(() => {
    const onPreviewKeyDown = (event: KeyboardEvent) => {
      if (event.isComposing || event.keyCode === 229) return;
      if (
        !(event.metaKey || event.ctrlKey) ||
        event.altKey ||
        event.shiftKey ||
        event.key.toLowerCase() !== "y"
      ) {
        return;
      }
      if (!activePreviewFile) return;
      event.preventDefault();
      event.stopPropagation();
      setRootActionsOpen(false);
      void previewOpen(activePreviewFile.path, activePreviewFile.name).catch((error) =>
        launcher.notify(errorMessage(error), "error"),
      );
    };
    window.addEventListener("keydown", onPreviewKeyDown, true);
    return () => window.removeEventListener("keydown", onPreviewKeyDown, true);
  }, [activePreviewFile, launcher]);
  const selectedSnippet = mode === "snippets" ? launcher.snippetEntries[selected] ?? null : null;
  const selectedNote = mode === "notes" ? launcher.noteVisible[selected] ?? null : null;
  const selectedBookmark = mode === "bookmarks" ? launcher.bookmarkEntries[selected] ?? null : null;
  const selectedProcess =
    mode === "processes" || mode === "monitor"
      ? launcher.processEntries[selected] ?? null
      : null;
  const selectedUninstall =
    mode === "uninstall" ? launcher.uninstallEntries[selected] ?? null : null;
  const selectedPackage =
    mode === "packages" ? launcher.packageEntries[selected] ?? null : null;
  const activeRootId =
    rootActionsOpen && mode === "root" && selectedRootResult && selectedRootResult.kind !== "calculator"
      ? selectedRootResult.id
      : null;

  useEffect(() => {
    if (!activeRootId) {
      setActiveCommandDetails(null);
      return;
    }
    let cancelled = false;
    void commandDetails(activeRootId)
      .then((details) => {
        if (!cancelled) setActiveCommandDetails(details);
      })
      .catch(() => {
        if (!cancelled) setActiveCommandDetails(null);
      });
    return () => {
      cancelled = true;
    };
  }, [activeRootId]);

  const copyTextValue = useCallback(
    (text: string, copiedMessage: string) => {
      void clipWrite(text)
        .then(() => launcherNotify(copiedMessage, "success"))
        .catch(() => {
          if (!navigator.clipboard?.writeText) return;
          void navigator.clipboard
            .writeText(text)
            .then(() => launcherNotify(copiedMessage, "success"))
            .catch((error) => launcherNotify(errorMessage(error), "error"));
        });
    },
    [launcherNotify],
  );

  const actionContext: ActionContext =
    mode === "files" && selectedFile
      ? { type: "files", file: selectedFile, index: selected }
      : mode === "snippets" && selectedSnippet
        ? { type: "snippets", snippet: selectedSnippet, index: selected }
        : mode === "uninstall" && selectedUninstall
          ? { type: "uninstall", entry: selectedUninstall }
          : (mode === "processes" || mode === "monitor") && selectedProcess
            ? { type: "processes", process: selectedProcess }
            : mode === "bookmarks" && selectedBookmark
              ? { type: "bookmarks", bookmark: selectedBookmark }
              : mode === "packages" && selectedPackage
                ? { type: "packages", pkg: selectedPackage }
                : mode === "root" && selectedRootResult
                  ? {
                      type: "root",
                      result: selectedRootResult,
                      details:
                        activeCommandDetails?.id === selectedRootResult.id
                          ? activeCommandDetails
                          : null,
                      packageRows: launcher.allPackageRows,
                      favoriteIds: launcher.favoriteIds,
                    }
                  : { type: "none" };

  let sortedPanelActions: ActionItem[];
  try {
    sortedPanelActions = buildActionsForContext(actionContext, {
      platform: platformLabel,
      t,
      translateText,
      providerLabel,
      runResult: (result) => {
        void launcher.runResult(result, "keyboard");
      },
      openFile: (file, index) => {
        launcher.previewFileAt(index);
        void fileOpen(file.path).catch((error) =>
          launcher.notify(errorMessage(error), "error"),
        );
      },
      previewFile: (file) => {
        void previewOpen(file.path, file.name).catch((error) =>
          launcher.notify(errorMessage(error), "error"),
        );
      },
      revealPath: (path) => {
        void fileReveal(path).catch((error) =>
          launcher.notify(errorMessage(error), "error"),
        );
      },
      copyText: copyTextValue,
      expandSnippet: (index) => {
        void launcher.expandSnippetAt(index);
      },
      copySnippetByKeyword: (keyword) => {
        void snippetExpand(keyword, true)
          .then(() => launcher.notify(t("action.snippetCopied"), "success"))
          .catch((error) => launcher.notify(errorMessage(error), "error"));
      },
      uninstallById: (id, name) => {
        if (selectedUninstall && selectedUninstall.id === id) {
          launcher.uninstallAppAt(selectedUninstall);
          return;
        }
        void uninstallRun(id)
          .then(() => launcher.notify(t("uninstall.done", { name }), "success"))
          .catch((error) => launcher.notify(errorMessage(error), "error"));
      },
    controlApp: (id, name, action) => {
      void appControl(id, action)
        .then(() => {
          const message =
            action === "hide"
              ? t("action.appHidden", { name })
              : action === "quit"
                ? t("action.appQuit", { name })
                : action === "forceQuit"
                  ? t("action.appForceQuit", { name })
                  : t("action.appRestarted", { name });
          launcher.notify(message, "success");
        })
        .catch((error) => launcher.notify(errorMessage(error), "error"));
    },
      editLink: (id, title, target) => {
        setQuicklinkError("");
        setQuicklinkDialog({ mode: "edit", id, title, target });
      },
      duplicateLink: (title, target) => {
        setQuicklinkError("");
        setQuicklinkDialog({ mode: "duplicate", title, target });
      },
      deleteLink: (id, name) => {
        void linkRemove(id)
          .then(() => {
            launcher.notify(t("action.linkDeleted", { name }), "success");
            launcher.setQueryValue(query);
          })
          .catch((error) => launcher.notify(errorMessage(error), "error"));
      },
      killProcess: (entry, force) => {
        launcher.killProcessAt(entry, force);
      },
      openBookmark: (url) => {
        void bookmarkOpen(url).catch((error) =>
          launcher.notify(errorMessage(error), "error"),
        );
      },
      upgradePackage: launcher.upgradePackageAt,
      upgradePackageInTerminal: launcher.upgradePackageInTerminal,
      upgradeAllPackages: launcher.upgradeAllPackages,
      diagnosePackages: launcher.diagnosePackages,
      openPackagesView: launcher.openPackagesView,
      openSettings: (section) => launcher.openSettings(section),
      setQuery: (nextQuery) => launcher.setQueryValue(nextQuery),
      toggleFavorite: launcher.toggleFavorite,
      reorderFavorites: launcher.reorderFavorites,
      confirm: ({ title, message, destructive, onConfirm }) => {
        setLocalConfirm({
          request: {
            sessionId: "local",
            callId: Date.now(),
            title,
            message,
            primaryTitle: title,
            primaryStyle: destructive ? "destructive" : "default",
            dismissTitle: t("common.cancel"),
          },
          onConfirm,
        });
      },
    });
  } catch {
    sortedPanelActions = [];
  }
  if (footerPrimaryLabel && sortedPanelActions.length > 0 && mode === "root") {
    sortedPanelActions = [
      { ...sortedPanelActions[0], title: footerPrimaryLabel },
      ...sortedPanelActions.slice(1),
    ];
  }

  const searchViewMeta = useMemo(() => {
    switch (mode) {
      case "clipboard":
        return { title: t("builtin.clipboard-history.title"), icon: <ClipboardList size={13} /> };
      case "files":
        return { title: t("builtin.file-search.title"), icon: <FileSearchIcon size={13} /> };
      case "snippets":
        return { title: t("builtin.snippets.title"), icon: <Scissors size={13} /> };
      case "notes":
        return { title: t("builtin.search-notes.title"), icon: <FileText size={13} /> };
      case "window-layout":
        return { title: t("builtin.window-layout.title"), icon: <LayoutGrid size={13} /> };
      case "bookmarks":
        return { title: t("builtin.bookmarks.title"), icon: <Bookmark size={13} /> };
      case "emoji":
        return { title: t("builtin.emoji.title"), icon: <Smile size={13} /> };
      case "processes":
        return { title: t("builtin.kill-process.title"), icon: <Activity size={13} /> };
      case "monitor":
        return { title: t("builtin.system-monitor.title"), icon: <Cpu size={13} /> };
      case "uninstall":
        return { title: t("builtin.uninstall-app.title"), icon: <Trash2 size={13} /> };
      case "packages":
        return { title: t("builtin.packages.title"), icon: <Package size={13} /> };
      case "store":
        return { title: t("builtin.store.title"), icon: <Store size={13} /> };
      case "plugin": {
        if (!launcher.tree) return null;
        const navTitle = launcher.tree.children[0]?.props?.navigationTitle;
        return {
          title: typeof navTitle === "string" && navTitle.trim() ? navTitle : null,
          icon: <Blocks size={13} />,
        };
      }
      default:
        return null;
    }
  }, [launcher.tree, mode, t]);

  const menuActions = useMemo<ActionItem[]>(() => {
    const mod = platformModifier(platformLabel);
    return [
      {
        id: "menu.about",
        title: t("footer.menu.about"),
        icon: <Info size={14} />,
        section: "app",
        onSelect: () => launcher.openSettings("about"),
      },
      {
        id: "menu.settings",
        title: t("footer.menu.settings"),
        icon: <Settings size={14} />,
        shortcut: [mod, ","],
        hotkey: { key: ",", mod: true },
        section: "app",
        onSelect: () => launcher.openSettings(),
      },
      {
        id: "menu.shortcuts",
        title: t("footer.menu.shortcuts"),
        icon: <Keyboard size={14} />,
        section: "more",
        onSelect: () => launcher.openSettings("hotkey"),
      },
      {
        id: "menu.extensions",
        title: t("footer.menu.extensions"),
        icon: <Store size={14} />,
        section: "more",
        onSelect: () => launcher.openSettings("import"),
      },
      {
        id: "menu.advanced",
        title: t("footer.menu.advanced"),
        icon: <SlidersHorizontal size={14} />,
        section: "more",
        onSelect: () => launcher.openSettings("advanced"),
      },
    ];
  }, [launcher, platformLabel, t]);

  if (showOnboarding) {
    return (
      <OnboardingView
        onDone={() => setShowOnboarding(false)}
        onImported={() => undefined}
        notify={(message, style) => launcher.pushToast({ title: message, message, style: style ?? "info" })}
      />
    );
  }

  return (
    <div
      onMouseDown={startPanelDrag}
      className={`relative flex h-full flex-col overflow-hidden rounded-panel border border-border bg-background shadow-[inset_0_0.5px_0_rgba(255,255,255,0.45)] dark:shadow-[inset_0_0.5px_0_rgba(255,255,255,0.16)] mode-${mode}`}
    >
      {mode === "settings" ? (
        <ErrorBoundary
          scope="settings"
          resetKey={launcher.settingsSection}
          onReset={launcher.closeSettings}
        >
          <SettingsView
            platform={platform}
            section={launcher.settingsSection}
            theme={theme}
            material={material}
            materialStatus={launcher.materialStatus}
            onThemeChange={launcher.changeTheme}
            onMaterialChange={launcher.changeMaterial}
            onHistoryChange={launcher.changeHistoryEnabled}
            onClose={launcher.closeSettings}
            notify={launcher.notify}
          />
        </ErrorBoundary>
      ) : (
        <>
          <SearchBar
            value={query}
            placeholder={placeholder}
            inputRef={inputRef}
            crumb={
              subview ||
              (mode === "plugin" && launcher.tree)
                ? t("app.backCrumb")
                : null
            }
            viewTitle={searchViewMeta?.title ?? null}
            leadingIcon={searchViewMeta?.icon ?? null}
            accessory={
              mode === "clipboard" ? (
                <FilterDropdown
                  open={clipFilterOpen}
                  value={clipTypeFilter}
                  options={clipFilterOptions}
                  disabled={launcher.subviewBusy}
                  ariaLabel={t("clipboard.filterAria")}
                  platform={platformLabel}
                  onToggle={() => setClipFilterOpen((prev) => !prev)}
                  onClose={() => setClipFilterOpen(false)}
                  onChange={(next) => {
                    setClipTypeFilter(next);
                    launcher.setSelected(0);
                  }}
                />
              ) : mode === "packages" ? (
                <FilterDropdown
                  open={packageFilterOpen}
                  value={launcher.packageFilter}
                  options={packageFilterOptions}
                  disabled={launcher.subviewBusy}
                  ariaLabel={t("packages.filter.aria")}
                  platform={platformLabel}
                  onToggle={() => setPackageFilterOpen((prev) => !prev)}
                  onClose={() => setPackageFilterOpen(false)}
                  onChange={(next) => {
                    launcher.setPackageFilter(next);
                    launcher.setSelected(0);
                  }}
                />
              ) : accessoryCount !== null ? (
                <span className="inline-flex h-[22px] shrink-0 items-center rounded-[6px] border border-border bg-sunken px-2 text-[11px] font-medium tabular-nums text-muted-foreground">
                  {t("search.resultCount", { count: accessoryCount })}
                </span>
              ) : null
            }
            quickLinkParam={
              activeQuickLink
                ? {
                    label: activeQuickLink.title,
                    url: activeQuickLink.subtitle ?? undefined,
                    value: launcher.quickLinkTarget ? launcher.quickLinkArg : "",
                    placeholder:
                      getQuickLinkPlaceholderLabel(activeQuickLink.subtitle ?? "") ??
                      t("quicklink.paramPlaceholder"),
                    active: launcher.quickLinkTarget !== null,
                    inputRef: launcher.quickLinkInputRef,
                    onChange: launcher.setQuickLinkArg,
                    onActivate: () => launcher.activateQuickLink(activeQuickLink),
                    onDeactivate: launcher.cancelQuickLink,
                  }
                : null
            }
            onChange={launcher.setQueryValue}
            onCompositionStart={launcher.onCompositionStart}
            onCompositionEnd={launcher.onCompositionEnd}
            onCrumb={() => void launcher.escape()}
          />

          <div className="relative flex min-h-0 flex-1 flex-col">
            <div
              className={
                mode === "clipboard"
                  ? "body flex min-h-0 flex-1 flex-col overflow-hidden px-2 pt-1 pb-0"
                  : "body flex flex-1 flex-col overflow-y-auto px-2 pt-1 pb-[50px] [mask-image:linear-gradient(to_bottom,black_0%,black_calc(100%-54px),rgba(0,0,0,0.45)_calc(100%-24px),transparent_100%)]"
              }
              ref={listRef}
            >
            <ErrorBoundary scope="view" resetKey={mode}>
            {mode === "clipboard" ? (
              <ClipboardHistory
                clips={launcher.clipEntries}
                query={query}
                selected={selected}
                memoryOnly={launcher.subviewMemory}
                busy={launcher.subviewBusy}
                error={launcher.subviewError}
                typeFilter={clipTypeFilter}
                onTypeFilterChange={setClipTypeFilter}
                onSelect={launcher.setSelected}
                onRun={(_clip, index) => void launcher.restoreClipAt(index)}
                onTogglePin={launcher.pinClip}
                onRemove={launcher.removeClip}
                onClearUnpinned={launcher.clearUnpinnedClips}
                externalActions
                onActionStateChange={handleClipboardActionState}
              />
            ) : mode === "files" ? (
              <FileSearch
                rows={launcher.fileEntries}
                query={query}
                selected={selected}
                indexed={launcher.subviewIndexed}
                authorizedRoots={launcher.fileAuthorizedRoots}
                truncated={launcher.fileTruncated}
                loading={launcher.subviewBusy}
                requestId={launcher.fileRequestId}
                error={launcher.subviewError}
                onSelect={launcher.setSelected}
                onRun={(row, index) => {
                  launcher.previewFileAt(index);
                  void fileOpen(row.path).catch(() => {
                    void fileReveal(row.path).catch(() => {});
                  });
                }}
              />
            ) : mode === "snippets" ? (
              <SnippetsView
                snippets={launcher.snippetEntries}
                query={query}
                selected={selected}
                clipboardEnabled={true}
                busy={launcher.subviewBusy}
                error={launcher.subviewError}
                onSelect={launcher.setSelected}
                onExpand={(_snippet, _preview, index) => launcher.expandSnippetAt(index)}
                onBack={() => void launcher.escape()}
              />
            ) : mode === "notes" ? (
              <NotesView
                notes={launcher.noteEntries}
                query={query}
                selected={selected}
                onSelect={launcher.setSelected}
                onOpen={(note) => launcher.openNoteAt(note.id)}
              />
            ) : mode === "window-layout" ? (
              <WindowLayoutView
                enabled={launcher.layoutPreviewEnabled}
                screens={launcher.layoutScreens}
                selectedIndex={selected}
                shortcutDrafts={launcher.layoutDrafts}
                onSelectIndex={launcher.setSelected}
                onShortcutDraftChange={launcher.setLayoutDraft}
                onPreviewCommand={(result) => launcher.applyLayoutCommand(result.commandId)}
                onBack={() => void launcher.escape()}
              />
            ) : mode === "bookmarks" ? (
              <BookmarksView
                items={launcher.bookmarkEntries}
                selectedIndex={selected}
                loading={launcher.subviewBusy}
                error={launcher.subviewError}
                onSelect={launcher.setSelected}
                onOpen={(item) => {
                  void bookmarkOpen(item.bookmark.url).catch((error) =>
                    launcher.notify(errorMessage(error), "error"),
                  );
                }}
              />
            ) : mode === "emoji" ? (
              <EmojiPickerView
                entries={launcher.emojiEntries}
                selectedIndex={selected}
                onSelect={launcher.setSelected}
                onCopy={launcher.copyEmojiAt}
              />
            ) : mode === "processes" ? (
              <KillProcessView
                entries={launcher.processEntries}
                metrics={launcher.metrics}
                selectedIndex={selected}
                loading={launcher.subviewBusy}
                error={launcher.subviewError}
                onSelect={launcher.setSelected}
                onKill={launcher.killProcessAt}
              />
            ) : mode === "uninstall" ? (
              <UninstallView
                entries={launcher.uninstallEntries}
                selectedIndex={selected}
                loading={launcher.subviewBusy}
                error={launcher.subviewError}
                onSelect={launcher.setSelected}
                onUninstall={launcher.uninstallAppAt}
              />
            ) : mode === "monitor" ? (
              <SystemMonitorView
                metrics={launcher.metrics}
                entries={launcher.processEntries}
                selectedIndex={selected}
                loading={launcher.subviewBusy}
                error={launcher.metricsError}
                onSelect={launcher.setSelected}
                onKill={launcher.killProcessAt}
              />
            ) : mode === "packages" ? (
              <PackagesView
                rows={launcher.packageEntries}
                providers={launcher.packageProviders}
                cleanupBytes={launcher.packageCleanupBytes}
                tasks={launcher.packageTasks}
                selectedIndex={selected}
                loading={launcher.subviewBusy}
                error={launcher.subviewError}
                onSelect={launcher.setSelected}
                onUpgrade={launcher.upgradePackageAt}
                onUpgradeInTerminal={launcher.upgradePackageInTerminal}
                onCancelTask={launcher.cancelPackageTask}
                onDismissTask={launcher.dismissPackageTask}
                onRefresh={launcher.refreshPackages}
              />
            ) : mode === "store" ? (
              <ExtensionStoreView
                embedded
                query={query}
                onBack={() => void launcher.escape()}
                notify={launcher.notify}
              />
            ) : mode === "root" ? (
              results.length === 0 ? (
                searching || stale ? (
                  <EmptyState
                    artwork="generic"
                    title={t("app.empty.searching")}
                  />
                ) : query && looksLikeMathExpression(query) ? (
                  <EmptyState
                    artwork="calculator"
                    title={t("app.empty.mathTitle")}
                    hint={t("app.empty.mathHint")}
                  />
                ) : query ? (
                  <EmptyState
                    artwork="generic"
                    title={t("app.empty.noResults")}
                    hint={t("app.empty.hint")}
                  />
                ) : (
                  <EmptyState
                    artwork="general"
                    title={t("app.empty.startTyping")}
                    hint={t("app.empty.startHint")}
                  />
                )
              ) : (
                <ResultList
                  results={results}
                  selected={selected}
                  icons={icons}
                  stale={stale}
                  query={query}
                  isEmptyQuery={query.trim().length === 0}
                  aliasesById={aliasesById}
                  selectedPrimaryActionLabel={footerPrimaryLabel}
                  onSelect={launcher.quickLinkTarget ? () => {} : launcher.setSelected}
                  onRun={(result) => void launcher.runResult(result)}
                  onVisible={launcher.requestIcon}
                  onReorderFavorites={launcher.reorderFavorites}
                  onCopyCalcInsight={(value) => copyTextValue(value, t("action.resultCopied"))}
                  onFillCalcExpression={(expression) => launcher.setQueryValue(expression)}
                  onRemoveCalcHistory={launcher.removeCalcHistoryEntry}
                  onClearCalcHistory={launcher.clearCalcHistoryEntries}
                />
              )
            ) : (
              <PluginView
                key={sessionId}
                root={pluginRoot}
                items={items}
                selected={selected}
                emptyText={t("app.empty.noItems")}
                sessionId={sessionId}
                generation={treeGeneration}
                platform={platformLabel}
                onNotice={(message) => launcher.notify(message, "warning")}
              />
            )}
            </ErrorBoundary>
            </div>
            {mode !== "clipboard" ? <OverlayScrollbar scrollRef={listRef} resetKey={mode} /> : null}
          </div>

          <ErrorBoundary scope="view" resetKey={mode} fallback={null}>
            <Footer
              mode={mode}
              settingsHint={settingsHint}
              status={status}
              primaryLabelOverride={footerPrimaryLabel}
              modifier={platformModifier(platformLabel)}
              menuOpen={rootMenuOpen}
              onOpenMenu={
                mode === "root"
                  ? () => {
                      setRootActionsOpen(false);
                      setRootMenuOpen((prev) => !prev);
                    }
                  : undefined
              }
              onRunPrimary={() => {
                void launcher.runPrimary();
              }}
              onOpenActions={
                mode !== "plugin"
                  ? () => {
                      setRootMenuOpen(false);
                      setRootActionsOpen((prev) => !prev);
                    }
                  : undefined
              }
            />
          </ErrorBoundary>
        </>
      )}

      <ErrorBoundary scope="view" resetKey={mode} fallback={null}>
        <QuicklinkFormDialog
          open={quicklinkDialog !== null}
          mode={quicklinkDialog?.mode ?? "create"}
          initialTitle={quicklinkDialog?.title ?? ""}
          initialTarget={quicklinkDialog?.target ?? ""}
          platform={platform}
          saving={quicklinkSaving}
          error={quicklinkError}
          onClose={() => {
            setQuicklinkDialog(null);
            setQuicklinkError("");
          }}
          onSave={(title, target) => {
            if (!quicklinkDialog || quicklinkSaving) return;
            setQuicklinkSaving(true);
            setQuicklinkError("");
            const current = quicklinkDialog;
            const task =
              current.mode === "edit" && current.id
                ? linkUpdate(current.id, title, target).then(() => {
                    launcher.notify(t("settings.toast.linkUpdated"), "success");
                  })
                : linkAdd(title, target).then(() => {
                    launcher.notify(t("settings.toast.linkAdded"), "success");
                  });
            void task
              .then(() => {
                setQuicklinkDialog(null);
                launcher.setQueryValue(query);
              })
              .catch((error) => {
                setQuicklinkError(errorMessage(error));
              })
              .finally(() => {
                setQuicklinkSaving(false);
              });
          }}
        />
      </ErrorBoundary>
      <ErrorBoundary scope="view" resetKey={mode} fallback={null}>
        <ConfirmDialog
          request={localConfirm?.request ?? confirmRequest}
          onReply={(confirmed) => {
            if (localConfirm) {
              const current = localConfirm;
              setLocalConfirm(null);
              if (confirmed) current.onConfirm();
              return;
            }
            replyConfirm(confirmed);
          }}
        />
      </ErrorBoundary>
      <ToastStack toasts={toasts} />
      <ErrorBoundary scope="view" resetKey={`${mode}:menu:${String(rootMenuOpen)}`} fallback={null}>
        <ActionPanel
          open={mode === "root" && rootMenuOpen}
          align="left"
          ariaLabel={t("footer.menu.aria")}
          title="Flickdash v0.1.0"
          actions={menuActions}
          onClose={() => setRootMenuOpen(false)}
        />
      </ErrorBoundary>
      <ErrorBoundary scope="view" resetKey={`${mode}:${String(rootActionsOpen)}`} fallback={null}>
        <ActionPanel
          open={
            mode !== "plugin" &&
            mode !== "settings" &&
            rootActionsOpen
          }
          title={
            mode === "clipboard"
              ? clipboardActionStateRef.current.title
              : mode === "files"
              ? selectedFile?.name
              : mode === "snippets"
                ? selectedSnippet?.name || selectedSnippet?.keyword
                : mode === "notes"
                  ? selectedNote?.title || selectedNote?.dailyDate || t("notes.untitled")
                : mode === "bookmarks"
                  ? selectedBookmark?.bookmark.title
                    : mode === "uninstall"
                      ? selectedUninstall?.name
                      : mode === "processes" || mode === "monitor"
                        ? selectedProcess?.name
                        : mode === "packages"
                          ? selectedPackage?.name
              : selectedRootResult
                ? translateText(selectedRootResult.title)
                : undefined
          }
          actions={
            mode === "clipboard"
              ? clipboardActionStateRef.current.actions
              : mode === "notes"
                ? [
                    ...(selectedNote
                      ? [
                          {
                            id: "note.open",
                            title: t("notes.action.open"),
                            section: "primary",
                            shortcut: ["↵"],
                            onSelect: () => launcher.openNoteAt(selectedNote.id),
                          },
                          {
                            id: "note.copy",
                            title: t("notes.action.copy"),
                            section: "copy",
                            onSelect: () =>
                              copyTextValue(selectedNote.content, t("notes.notice.copied")),
                          },
                          {
                            id: "note.pin",
                            title: selectedNote.pinned
                              ? t("notes.action.unpin")
                              : t("notes.action.pin"),
                            section: "item",
                            onSelect: () =>
                              launcher.togglePinNote(selectedNote.id, selectedNote.pinned),
                          },
                        ]
                      : []),
                    {
                      id: "note.create",
                      title: t("notes.action.create"),
                      section: "manage",
                      onSelect: () => launcher.createNote(),
                    },
                    {
                      id: "note.createDaily",
                      title: t("notes.action.createDaily"),
                      section: "manage",
                      onSelect: () => launcher.createDailyNote(),
                    },
                    ...(selectedNote
                      ? [
                          {
                            id: "note.delete",
                            title: t("notes.action.delete"),
                            section: "destructive",
                            destructive: true,
                            onSelect: () => launcher.deleteNote(selectedNote.id),
                          },
                        ]
                      : []),
                  ]
              : sortedPanelActions
          }
          onClose={() => setRootActionsOpen(false)}
        />
      </ErrorBoundary>
    </div>
  );
}
