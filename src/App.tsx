import { Suspense, lazy, useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  ArrowLeftRight,
  Clock,
  Flag,
  Gamepad2,
  Hexagon,
  LayoutGrid,
  Lightbulb,
  PawPrint,
  Pin,
  Plane,
  Shapes,
  Sigma,
  Smile,
  Sparkles,
  Terminal,
  Type,
  Users,
  Utensils,
} from "lucide-react";

import {
  aliasList,
  appControl,
  bookmarkOpen,
  clipWrite,
  commandDetails,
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
import type { ClipboardTypeFilter } from "./lib/clipboardLogic";
import type { FileKindFilter } from "./lib/fileSearchLogic";
import type { NoteFilter } from "./lib/notes";
import type { LayoutGroupFilter } from "./lib/windowLayout";
import {
  EMOJI_FILTER_OPTIONS,
  applySkinTone,
  displayEmojiName,
  displayEmojiSecondary,
  type EmojiFilterId,
} from "./lib/emojiLogic";
import { ConfirmDialog } from "./components/ConfirmDialog";
import type { QuicklinkFormMode } from "./components/QuicklinkFormDialog";
import { ErrorBoundary } from "./components/ErrorBoundary";
import { FilterDropdown, type FilterOption } from "./components/FilterDropdown";
import { Footer } from "./components/Footer";
import { isOnboardingCompleted } from "./components/settings/importHistory";
import type { StoreEmbeddedState } from "./components/ExtensionStoreView";
import { looksLikeMathExpression } from "./lib/calculatorDisplay";
import { isFallbackResult } from "./lib/fallbackCommands";
import { providerLabel } from "./lib/packagesLabels";
import { STORE_CATEGORY_OPTIONS, type StoreCategoryValue } from "./lib/storeCategories";
import { isSubview } from "./launcher/subviews";
import { ResultList } from "./components/ResultList";
import { EmptyState } from "./components/ui/EmptyState";
import { LoadingState } from "./components/ui/LoadingState";
import { SearchBar } from "./components/SearchBar";
import { ToastStack } from "./components/ToastStack";
import type { MessageKey } from "./locales";
import { useLauncher } from "./hooks/useLauncher";
import { useI18n } from "./i18n/i18n";
import {
  isActionShortcut,
  isFilterShortcut,
  isPreviewShortcut,
  nextOverlayState,
  platformModifier,
  type OverlayState,
} from "./interaction/contract";
import type { ConfirmRequest } from "./types";
import { getQuickLinkPlaceholderLabel, isParameterizedQuickLink } from "./lib/quicklink";

import { errorMessage, translateText } from "./i18n/i18n";

const BookmarksView = lazy(() =>
  import("./components/BookmarksView").then((mod) => ({ default: mod.BookmarksView })),
);
const BrowserTabsView = lazy(() =>
  import("./components/BrowserTabsView").then((mod) => ({ default: mod.BrowserTabsView })),
);
const ClipboardHistory = lazy(() =>
  import("./components/ClipboardHistory").then((mod) => ({ default: mod.ClipboardHistory })),
);
const EmojiPickerView = lazy(() =>
  import("./components/EmojiPickerView").then((mod) => ({ default: mod.EmojiPickerView })),
);
import { BuiltinIcon, builtinIconName } from "./components/icons/BuiltinIcons";
const AppleShortcutsView = lazy(() =>
  import("./components/AppleShortcutsView").then((mod) => ({ default: mod.AppleShortcutsView })),
);
const PowerToysView = lazy(() =>
  import("./components/PowerToysView").then((mod) => ({ default: mod.PowerToysView })),
);
const ExtensionStoreView = lazy(() =>
  import("./components/ExtensionStoreView").then((mod) => ({ default: mod.ExtensionStoreView })),
);
const FileSearch = lazy(() =>
  import("./components/FileSearch").then((mod) => ({ default: mod.FileSearch })),
);
const KillProcessView = lazy(() =>
  import("./components/KillProcessView").then((mod) => ({ default: mod.KillProcessView })),
);
const NotesView = lazy(() =>
  import("./components/NotesView").then((mod) => ({ default: mod.NotesView })),
);
const OnboardingView = lazy(() =>
  import("./components/OnboardingView").then((mod) => ({ default: mod.OnboardingView })),
);
const PackagesView = lazy(() =>
  import("./components/PackagesView").then((mod) => ({ default: mod.PackagesView })),
);
const PluginView = lazy(() =>
  import("./components/PluginView").then((mod) => ({ default: mod.PluginView })),
);
const QuicklinkFormDialog = lazy(() =>
  import("./components/QuicklinkFormDialog").then((mod) => ({ default: mod.QuicklinkFormDialog })),
);
const SettingsView = lazy(() => import("./components/SettingsView"));
const SnippetsView = lazy(() =>
  import("./components/SnippetsView").then((mod) => ({ default: mod.SnippetsView })),
);
const SystemMonitorView = lazy(() =>
  import("./components/SystemMonitorView").then((mod) => ({ default: mod.SystemMonitorView })),
);
const UninstallView = lazy(() =>
  import("./components/UninstallView").then((mod) => ({ default: mod.UninstallView })),
);
const WindowLayoutView = lazy(() =>
  import("./components/WindowLayoutView").then((mod) => ({ default: mod.WindowLayoutView })),
);

const CLIP_FILTER_KEYS: Readonly<Record<ClipboardTypeFilter, MessageKey>> = {
  all: "clipboard.filter.all",
  text: "clipboard.filter.text",
  link: "clipboard.filter.link",
  email: "clipboard.filter.email",
  code: "clipboard.filter.code",
  color: "clipboard.filter.color",
  file: "clipboard.filter.file",
  image: "clipboard.filter.image",
};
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
  const { locale, t } = useI18n();
  const launcher = useLauncher();
  const [showOnboarding, setShowOnboarding] = useState(() => !isOnboardingCompleted());
  const [storeCategory, setStoreCategory] = useState<StoreCategoryValue>("");
  const [storePanelState, setStorePanelState] = useState<{
    title?: string;
    primaryLabel?: string;
    actions: ActionItem[];
  }>({
    title: undefined,
    primaryLabel: undefined,
    actions: [],
  });
  const [overlay, setOverlay] = useState<OverlayState>("none");
  const overlaySwitchRef = useRef(false);
  const rootActionsOpen = overlay === "actions";
  const rootMenuOpen = overlay === "menu";
  const filterOpen = overlay === "filter";
  const closeOverlay = useCallback(() => {
    overlaySwitchRef.current = false;
    setOverlay("none");
  }, []);
  const toggleOverlay = useCallback(
    (intent:
      | { type: "toggle-actions"; available?: boolean }
      | { type: "toggle-filter"; available?: boolean }
      | { type: "toggle-menu"; available?: boolean }) => {
      setOverlay((current) => {
        const next = nextOverlayState(current, intent);
        overlaySwitchRef.current = current !== "none" && next !== "none" && current !== next;
        return next;
      });
    },
    [],
  );
  const switchOverlay = useCallback((target: "actions" | "filter") => {
    overlaySwitchRef.current = true;
    setOverlay(target);
  }, []);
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
  const { registerStoreBridge, openSettings } = launcher;
  const hasBlockingDialog =
    localConfirm !== null || launcher.confirmRequest !== null || quicklinkDialog !== null;
  useEffect(() => {
    if (hasBlockingDialog && overlay !== "none") {
      closeOverlay();
    }
  }, [closeOverlay, hasBlockingDialog, overlay]);
  const handleStoreEmbeddedState = useCallback(
    (state: StoreEmbeddedState) => {
      registerStoreBridge(state.count, state.runPrimary);
      setStorePanelState({
        title: state.title,
        primaryLabel: state.primaryLabel,
        actions: state.actions,
      });
    },
    [registerStoreBridge],
  );
  const handleOpenStoreSettings = useCallback(() => {
    openSettings("store");
  }, [openSettings]);
  const clipFilterOptions = useMemo<FilterOption<ClipboardTypeFilter>[]>(
    () =>
      (["all", "text", "link", "email", "code", "color", "image"] as ClipboardTypeFilter[]).map(
        (value) => ({
          value,
          label: t(CLIP_FILTER_KEYS[value]),
        }),
      ),
    [t],
  );
  const fileFilterOptions = useMemo<FilterOption<FileKindFilter>[]>(
    () => [
      { value: "all", label: t("files.filter.all") },
      { value: "dir", label: t("files.kind.dir") },
      { value: "code", label: t("files.kind.code") },
      { value: "text", label: t("files.kind.text") },
      { value: "document", label: t("files.kind.document") },
      { value: "image", label: t("files.kind.image") },
      { value: "video", label: t("files.kind.video") },
      { value: "audio", label: t("files.kind.audio") },
      { value: "archive", label: t("files.kind.archive") },
      { value: "file", label: t("files.kind.file") },
    ],
    [t],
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
    if (mode === "emoji") return;
    const row = list.querySelector(`[data-index="${selected}"]`);
    row?.scrollIntoView({ block: "nearest" });
  }, [
    mode,
    selected,
    results,
    items,
    launcher.clipEntries,
    launcher.fileEntries,
    launcher.emojiEntries,
    launcher.processEntries,
    launcher.uninstallEntries,
    launcher.packageEntries,
    launcher.storeRowCount,
    listRef,
  ]);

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
  const emojiFilterOptions = useMemo<FilterOption<EmojiFilterId>[]>(
    () =>
      EMOJI_FILTER_OPTIONS.map((option) => ({
        value: option.value,
        label: t(option.labelKey),
        iconNode: (() => {
          switch (option.value) {
            case "all":
              return <LayoutGrid size={13} />;
            case "frequent":
              return <Clock size={13} />;
            case "pinned":
              return <Pin size={13} />;
            case "smileys":
              return <Smile size={13} />;
            case "people":
              return <Users size={13} />;
            case "animals":
              return <PawPrint size={13} />;
            case "food":
              return <Utensils size={13} />;
            case "travel":
              return <Plane size={13} />;
            case "activities":
              return <Gamepad2 size={13} />;
            case "objects":
              return <Lightbulb size={13} />;
            case "symbols":
              return <Shapes size={13} />;
            case "flags":
              return <Flag size={13} />;
            case "arrows":
              return <ArrowLeftRight size={13} />;
            case "technical":
              return <Terminal size={13} />;
            case "math":
              return <Sigma size={13} />;
            case "punctuation":
              return <Type size={13} />;
            case "geometric":
              return <Hexagon size={13} />;
            case "greek":
              return <Sparkles size={13} />;
          }
        })(),
      })),
    [t],
  );
  const storeFilterOptions = useMemo<FilterOption<StoreCategoryValue>[]>(
    () =>
      STORE_CATEGORY_OPTIONS.map((option) => ({
        value: option.value,
        label: t(option.labelKey),
      })),
    [t],
  );
  const noteFilterOptions = useMemo<FilterOption<NoteFilter>[]>(
    () => [
      { value: "all", label: t("notes.filter.all") },
      { value: "pinned", label: t("notes.filter.pinned") },
      { value: "daily", label: t("notes.filter.daily") },
      { value: "regular", label: t("notes.filter.regular") },
    ],
    [t],
  );
  const layoutFilterOptions = useMemo<FilterOption<LayoutGroupFilter>[]>(
    () => [
      { value: "all", label: t("window.filter.all") },
      { value: "half", label: t("window.filter.half") },
      { value: "quarter", label: t("window.filter.quarter") },
      { value: "third", label: t("window.filter.third") },
      { value: "general", label: t("window.filter.general") },
      { value: "screen", label: t("window.filter.screen") },
    ],
    [t],
  );
  const bookmarkFilterOptions = useMemo<FilterOption<string>[]>(
    () => [
      { value: "all", label: t("bookmarks.filter.all") },
      ...launcher.bookmarkBrowserOptions.map((browser) => ({
        value: browser,
        label: browser,
      })),
    ],
    [launcher.bookmarkBrowserOptions, t],
  );
  const settingsHint = platformLabel === "macos" ? "⌘," : "Ctrl+,";
  const subview = isSubview(mode);
  const hasViewFilter =
    mode === "clipboard" ||
    mode === "files" ||
    mode === "notes" ||
    mode === "window-layout" ||
    (mode === "bookmarks" && launcher.bookmarkBrowserOptions.length > 0) ||
    mode === "packages" ||
    mode === "emoji" ||
    mode === "apple-shortcuts" ||
    mode === "store";
  const isSplitSubview =
    mode === "clipboard" ||
    mode === "files" ||
    mode === "notes" ||
    mode === "snippets";
  const activeEmoji = mode === "emoji" ? (launcher.emojiEntries[selected] ?? null) : null;
  const activeAppleShortcut =
    mode === "apple-shortcuts" ? (launcher.appleShortcutEntries[selected] ?? null) : null;
  const appleShortcutFilterOptions = useMemo<FilterOption<string>[]>(() => {
    const opts: FilterOption<string>[] = [
      { value: "all", label: t("appleShortcuts.filterAll") },
    ];
    for (const folder of launcher.appleShortcutFolderOptions) {
      opts.push({ value: folder, label: folder });
    }
    if (launcher.appleShortcutFolderOptions.length > 0) {
      opts.push({ value: "__unfiled__", label: t("appleShortcuts.filterUnfiled") });
    }
    return opts;
  }, [launcher.appleShortcutFolderOptions, t]);
  const activeEmojiRendered = activeEmoji
    ? applySkinTone(activeEmoji.char, launcher.emojiSkinTone, activeEmoji.supportsSkinTone)
    : "";
  const activeEmojiPinned = activeEmoji ? launcher.emojiPinned.includes(activeEmoji.char) : false;
  const activeEmojiSecondary = activeEmoji ? displayEmojiSecondary(activeEmoji, locale) : "";
  const footerLeftContent = activeEmoji ? (
    <>
      <span
        className={
          activeEmoji.isSymbol
            ? "shrink-0 font-sans text-[14px] leading-none text-foreground"
            : "shrink-0 text-[15px] leading-none"
        }
        aria-hidden="true"
      >
        {activeEmojiRendered}
      </span>
      <span className="max-w-[180px] shrink-0 truncate font-medium text-foreground">
        {displayEmojiName(activeEmoji, locale)}
      </span>
      {activeEmojiPinned ? (
        <span className="shrink-0 rounded-[4px] bg-foreground/[0.07] px-1.5 py-0.5 text-[10.5px] font-medium leading-none text-muted-foreground dark:bg-white/[0.10]">
          {t("emoji.pinnedBadge")}
        </span>
      ) : null}
      {activeEmojiSecondary ? (
        <span className="min-w-0 truncate text-faint-foreground">
          {activeEmojiSecondary}
        </span>
      ) : null}
    </>
  ) : null;
  // The keys of the panel are handled on the window, not on the panel
  // element. A key press only bubbles through the element that holds the
  // focus, so a handler on the panel stayed silent whenever the focus sat
  // outside of it — after a click on a heading, for example. Escape then
  // did nothing, and the settings could not be left.
  useEffect(() => {
    let active = true;
    let unlisten: (() => void) | null = null;
    void onEvent("launcher://create-quicklink", () => {
      closeOverlay();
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
  }, [closeOverlay]);

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (
        overlay !== "none" ||
        hasBlockingDialog
      ) {
        return;
      }
      launcherOnKeyDown(event);
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [hasBlockingDialog, launcherOnKeyDown, overlay]);

  useEffect(() => {
    const onWindowFocus = () => {
      if (
        mode === "settings" ||
        overlay !== "none" ||
        hasBlockingDialog
      ) {
        return;
      }
      if (launcher.quickLinkTarget) {
        launcher.quickLinkInputRef.current?.focus();
        return;
      }
      inputRef.current?.focus();
    };
    window.addEventListener("focus", onWindowFocus);
    return () => window.removeEventListener("focus", onWindowFocus);
  }, [
    hasBlockingDialog,
    inputRef,
    launcher.quickLinkInputRef,
    launcher.quickLinkTarget,
    mode,
    overlay,
  ]);

  useEffect(() => {
    if (mode !== "store") {
      setStoreCategory("");
      setStorePanelState({ title: undefined, primaryLabel: undefined, actions: [] });
    }
    closeOverlay();
  }, [closeOverlay, mode]);

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (hasBlockingDialog || mode === "plugin" || mode === "settings") return;
      if (hasViewFilter && isFilterShortcut(event)) {
        event.preventDefault();
        event.stopPropagation();
        toggleOverlay({ type: "toggle-filter", available: hasViewFilter });
        return;
      }
      if (isActionShortcut(event)) {
        event.preventDefault();
        event.stopPropagation();
        toggleOverlay({ type: "toggle-actions", available: true });
      }
    };
    window.addEventListener("keydown", onKeyDown, true);
    return () => window.removeEventListener("keydown", onKeyDown, true);
  }, [hasBlockingDialog, hasViewFilter, mode, toggleOverlay]);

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
    if (mode === "emoji") {
      if (launcher.emojiPrimaryAction === "copy") {
        return t("footer.copy");
      }
      if (launcher.previousAppName) {
        return t("footer.pasteToApp", { name: launcher.previousAppName });
      }
      return t("emoji.action.paste");
    }
    if (mode === "store") {
      return storePanelState.primaryLabel;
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
  }, [
    isCalculatorSelected,
    launcher.emojiPrimaryAction,
    launcher.hasFocusedInput,
    launcher.previousAppName,
    mode,
    selectedRootResult,
    storePanelState.primaryLabel,
    t,
  ]);
  const accessoryCount = useMemo<number | null>(() => {
    if (mode === "root") {
      const hasRealResults = results.some((item) => !isFallbackResult(item));
      return hasRealResults ? results.length : null;
    }
    return null;
  }, [mode, results]);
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
      if (hasBlockingDialog || overlay !== "none" || mode === "settings" || mode === "plugin") {
        return;
      }
      if (!isPreviewShortcut(event)) return;
      if (!activePreviewFile) return;
      event.preventDefault();
      event.stopPropagation();
      closeOverlay();
      void previewOpen(activePreviewFile.path, activePreviewFile.name).catch((error) =>
        launcher.notify(errorMessage(error), "error"),
      );
    };
    window.addEventListener("keydown", onPreviewKeyDown, true);
    return () => window.removeEventListener("keydown", onPreviewKeyDown, true);
  }, [activePreviewFile, closeOverlay, hasBlockingDialog, launcher, mode, overlay]);
  const selectedSnippet = mode === "snippets" ? launcher.snippetEntries[selected] ?? null : null;
  const selectedNote = mode === "notes" ? launcher.noteVisible[selected] ?? null : null;
  const selectedLayoutPreset =
    mode === "window-layout" ? launcher.layoutVisiblePresets[selected] ?? null : null;
  const selectedBookmark = mode === "bookmarks" ? launcher.bookmarkEntries[selected] ?? null : null;
  const selectedBrowserTab = mode === "browser" ? launcher.browserTabEntries[selected] ?? null : null;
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
        : mode === "notes"
          ? { type: "notes", note: selectedNote }
        : mode === "window-layout"
          ? {
              type: "window-layout",
              preset: selectedLayoutPreset,
              enabled: launcher.layoutPreviewEnabled,
            }
        : mode === "uninstall" && selectedUninstall
          ? { type: "uninstall", entry: selectedUninstall }
          : (mode === "processes" || mode === "monitor") && selectedProcess
            ? { type: "processes", process: selectedProcess }
            : mode === "bookmarks" && selectedBookmark
              ? { type: "bookmarks", bookmark: selectedBookmark }
            : mode === "browser" && selectedBrowserTab
              ? { type: "browser", tab: selectedBrowserTab }
              : mode === "packages" && selectedPackage
                ? { type: "packages", pkg: selectedPackage }
                : mode === "emoji" && activeEmoji
                  ? {
                      type: "emoji",
                      entry: activeEmoji,
                      renderedChar: activeEmojiRendered,
                      isPinned: activeEmojiPinned,
                      primaryAction: launcher.emojiPrimaryAction,
                      previousAppName: launcher.previousAppName,
                    }
                : mode === "apple-shortcuts" && activeAppleShortcut
                  ? { type: "apple-shortcuts", shortcut: activeAppleShortcut }
                : mode === "powertoys"
                  ? { type: "powertoys" }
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
        launcher.openFileAt(index);
        void file;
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
      activateBrowserTab: (tab) => {
        const match = launcher.browserTabEntries.find(
          (item) => item.hostId === tab.hostId && item.id === tab.id,
        );
        if (match) launcher.activateBrowserTab(match);
      },
      closeBrowserTab: (tab) => {
        const match = launcher.browserTabEntries.find(
          (item) => item.hostId === tab.hostId && item.id === tab.id,
        );
        if (match) launcher.closeBrowserTab(match);
      },
      upgradePackage: launcher.upgradePackageAt,
      upgradePackageInTerminal: launcher.upgradePackageInTerminal,
      upgradeAllPackages: launcher.upgradeAllPackages,
      diagnosePackages: launcher.diagnosePackages,
      openPackagesView: launcher.openPackagesView,
      pasteEmoji: launcher.pasteEmojiAt,
      copyEmoji: launcher.copyEmojiAt,
      togglePinEmoji: launcher.togglePinEmoji,
      runAppleShortcut: launcher.runAppleShortcut,
      viewAppleShortcut: launcher.viewAppleShortcut,
      refreshPowerToys: launcher.refreshPowerToys,
      previewLayout: launcher.previewLayoutCommand,
      applyLayoutReal: launcher.applyLayoutRealCommand,
      openNote: (id) => launcher.openNoteAt(id),
      createNote: () => launcher.createNote(),
      createDailyNote: () => launcher.createDailyNote(),
      togglePinNote: (id, pinned) => launcher.togglePinNote(id, pinned),
      deleteNote: (id) => launcher.deleteNote(id),
      locale,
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
    function builtinView(key: MessageKey) {
      return { title: t(key), icon: <BuiltinIcon name={builtinIconName(key)} size={20} /> };
    }
    switch (mode) {
      case "clipboard":
        return builtinView("builtin.clipboard-history.title");
      case "files":
        return builtinView("builtin.file-search.title");
      case "snippets":
        return builtinView("builtin.snippets.title");
      case "notes":
        return builtinView("builtin.search-notes.title");
      case "window-layout":
        return builtinView("builtin.window-layout.title");
      case "bookmarks":
        return builtinView("builtin.bookmarks.title");
      case "browser":
        return builtinView("builtin.browser.title");
      case "emoji":
        return builtinView("builtin.emoji.title");
      case "apple-shortcuts":
        return builtinView("builtin.apple-shortcuts.title");
      case "powertoys":
        return builtinView("builtin.powertoys.title");
      case "processes":
        return builtinView("builtin.kill-process.title");
      case "monitor":
        return builtinView("builtin.system-monitor.title");
      case "uninstall":
        return builtinView("builtin.uninstall-app.title");
      case "packages":
        return builtinView("builtin.packages.title");
      case "store":
        return builtinView("builtin.store.title");
      case "plugin": {
        if (!launcher.tree) return null;
        const navTitle = launcher.tree.children[0]?.props?.navigationTitle;
        return {
          title: typeof navTitle === "string" && navTitle.trim() ? navTitle : null,
          icon: <BuiltinIcon name="plugins" size={20} />,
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
        icon: "about",
        section: "app",
        onSelect: () => launcher.openSettings("about"),
      },
      {
        id: "menu.settings",
        title: t("footer.menu.settings"),
        icon: "settings",
        shortcut: [mod, ","],
        hotkey: { key: ",", mod: true },
        section: "app",
        onSelect: () => launcher.openSettings(),
      },
      {
        id: "menu.shortcuts",
        title: t("footer.menu.shortcuts"),
        icon: "shortcuts",
        section: "more",
        onSelect: () => launcher.openSettings("hotkey"),
      },
      {
        id: "menu.extensions",
        title: t("footer.menu.extensions"),
        icon: "store",
        section: "more",
        onSelect: () => launcher.openSettings("import"),
      },
      {
        id: "menu.advanced",
        title: t("footer.menu.advanced"),
        icon: "advanced",
        section: "more",
        onSelect: () => launcher.openSettings("advanced"),
      },
    ];
  }, [launcher, platformLabel, t]);

  const noopSelect = useCallback(() => {}, []);
  const handleRunResult = useCallback(
    (result: Parameters<typeof launcher.runResult>[0]) => {
      void launcher.runResult(result);
    },
    [launcher],
  );
  const handleCopyCalcInsight = useCallback(
    (value: string) => copyTextValue(value, t("action.resultCopied")),
    [copyTextValue, t],
  );

  if (showOnboarding) {
    return (
      <Suspense fallback={<LoadingState />}>
        <OnboardingView
          onDone={() => setShowOnboarding(false)}
          onImported={() => undefined}
          notify={(message, style) => launcher.pushToast({ title: message, message, style: style ?? "info" })}
        />
      </Suspense>
    );
  }

  return (
    <div
      onMouseDown={startPanelDrag}
      className={`relative flex h-full flex-col overflow-hidden rounded-[28px] border border-border bg-background shadow-[inset_0_0.5px_0_rgba(255,255,255,0.45)] dark:shadow-[inset_0_0.5px_0_rgba(255,255,255,0.16)] mode-${mode}`}
    >
      {mode === "settings" ? (
        <ErrorBoundary
          scope="settings"
          resetKey={launcher.settingsSection}
          onReset={launcher.closeSettings}
        >
          <Suspense fallback={<LoadingState />}>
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
          </Suspense>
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
                  open={filterOpen}
                  value={launcher.clipTypeFilter}
                  options={clipFilterOptions}
                  disabled={launcher.subviewBusy}
                  ariaLabel={t("clipboard.filterAria")}
                  platform={platformLabel}
                  skipRestoreFocus={overlaySwitchRef.current}
                  onSwitchToActions={() => switchOverlay("actions")}
                  onToggle={() => toggleOverlay({ type: "toggle-filter", available: true })}
                  onClose={closeOverlay}
                  onChange={(next) => {
                    launcher.setClipTypeFilter(next);
                    launcher.setSelected(0);
                  }}
                />
              ) : mode === "files" ? (
                <FilterDropdown
                  open={filterOpen}
                  value={launcher.fileKindFilter}
                  options={fileFilterOptions}
                  disabled={launcher.subviewBusy}
                  ariaLabel={t("files.filter.aria")}
                  platform={platformLabel}
                  skipRestoreFocus={overlaySwitchRef.current}
                  onSwitchToActions={() => switchOverlay("actions")}
                  onToggle={() => toggleOverlay({ type: "toggle-filter", available: true })}
                  onClose={closeOverlay}
                  onChange={(next) => {
                    launcher.setFileKindFilter(next);
                    launcher.setSelected(0);
                  }}
                />
              ) : mode === "notes" ? (
                <FilterDropdown
                  open={filterOpen}
                  value={launcher.noteFilter}
                  options={noteFilterOptions}
                  disabled={launcher.subviewBusy}
                  ariaLabel={t("notes.filter.aria")}
                  platform={platformLabel}
                  skipRestoreFocus={overlaySwitchRef.current}
                  onSwitchToActions={() => switchOverlay("actions")}
                  onToggle={() => toggleOverlay({ type: "toggle-filter", available: true })}
                  onClose={closeOverlay}
                  onChange={(next) => {
                    launcher.setNoteFilter(next);
                    launcher.setSelected(0);
                  }}
                />
              ) : mode === "window-layout" ? (
                <FilterDropdown
                  open={filterOpen}
                  value={launcher.layoutGroupFilter}
                  options={layoutFilterOptions}
                  disabled={!launcher.layoutPreviewEnabled}
                  ariaLabel={t("window.filter.aria")}
                  platform={platformLabel}
                  skipRestoreFocus={overlaySwitchRef.current}
                  onSwitchToActions={() => switchOverlay("actions")}
                  onToggle={() => toggleOverlay({ type: "toggle-filter", available: true })}
                  onClose={closeOverlay}
                  onChange={(next) => {
                    launcher.setLayoutGroupFilter(next);
                    launcher.setSelected(0);
                  }}
                />
              ) : mode === "bookmarks" && launcher.bookmarkBrowserOptions.length > 0 ? (
                <FilterDropdown
                  open={filterOpen}
                  value={launcher.bookmarkBrowserFilter}
                  options={bookmarkFilterOptions}
                  disabled={launcher.subviewBusy}
                  ariaLabel={t("bookmarks.filter.aria")}
                  platform={platformLabel}
                  skipRestoreFocus={overlaySwitchRef.current}
                  onSwitchToActions={() => switchOverlay("actions")}
                  onToggle={() => toggleOverlay({ type: "toggle-filter", available: true })}
                  onClose={closeOverlay}
                  onChange={(next) => {
                    launcher.setBookmarkBrowserFilter(next);
                    launcher.setSelected(0);
                  }}
                />
              ) : mode === "packages" ? (
                <FilterDropdown
                  open={filterOpen}
                  value={launcher.packageFilter}
                  options={packageFilterOptions}
                  disabled={launcher.subviewBusy}
                  ariaLabel={t("packages.filter.aria")}
                  platform={platformLabel}
                  skipRestoreFocus={overlaySwitchRef.current}
                  onSwitchToActions={() => switchOverlay("actions")}
                  onToggle={() => toggleOverlay({ type: "toggle-filter", available: true })}
                  onClose={closeOverlay}
                  onChange={(next) => {
                    launcher.setPackageFilter(next);
                    launcher.setSelected(0);
                  }}
                />
              ) : mode === "emoji" ? (
                <FilterDropdown
                  open={filterOpen}
                  value={launcher.emojiFilter}
                  options={emojiFilterOptions}
                  disabled={launcher.emojiLoading}
                  ariaLabel={t("emoji.filterAria")}
                  searchable
                  searchPlaceholder={t("emoji.category.searchPlaceholder")}
                  platform={platformLabel}
                  skipRestoreFocus={overlaySwitchRef.current}
                  onSwitchToActions={() => switchOverlay("actions")}
                  onToggle={() => toggleOverlay({ type: "toggle-filter", available: true })}
                  onClose={closeOverlay}
                  onChange={(next) => {
                    launcher.setEmojiFilter(next);
                    launcher.setSelected(0);
                  }}
                />
              ) : mode === "apple-shortcuts" ? (
                <FilterDropdown
                  open={filterOpen}
                  value={launcher.appleShortcutFilter}
                  options={appleShortcutFilterOptions}
                  disabled={launcher.subviewBusy}
                  ariaLabel={t("appleShortcuts.filterAria")}
                  platform={platformLabel}
                  skipRestoreFocus={overlaySwitchRef.current}
                  onSwitchToActions={() => switchOverlay("actions")}
                  onToggle={() => toggleOverlay({ type: "toggle-filter", available: true })}
                  onClose={closeOverlay}
                  onChange={(next) => {
                    launcher.setAppleShortcutFilter(next);
                    launcher.setSelected(0);
                  }}
                />
              ) : mode === "store" ? (
                <FilterDropdown
                  open={filterOpen}
                  value={storeCategory}
                  options={storeFilterOptions}
                  ariaLabel={t("store.categoryAria")}
                  platform={platformLabel}
                  skipRestoreFocus={overlaySwitchRef.current}
                  onSwitchToActions={() => switchOverlay("actions")}
                  onToggle={() => toggleOverlay({ type: "toggle-filter", available: true })}
                  onClose={closeOverlay}
                  onChange={(next) => {
                    setStoreCategory(next);
                    launcher.setSelected(0);
                  }}
                />
              ) : accessoryCount !== null ? (
                <span className="inline-flex h-[22px] shrink-0 items-center px-1.5 text-[11.5px] font-medium tabular-nums text-muted-foreground">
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
            onCrumb={() => void launcher.navigateBack()}
          />

          <div
            className={
              isSplitSubview
                ? "relative flex min-h-0 flex-1 flex-col"
                : "relative flex min-h-0 flex-1 flex-col [mask-image:linear-gradient(to_bottom,black_0%,black_calc(100%-28px),transparent_100%)]"
            }
          >
            <div
              data-scrollbar-inset-bottom={
                isSplitSubview ? undefined : "52"
              }
              className={
                isSplitSubview
                  ? "body flex min-h-0 flex-1 flex-col overflow-hidden px-2 pt-1 pb-0"
                  : "body flex min-h-0 flex-1 flex-col overflow-y-auto pl-2 pr-3.5 pt-1 pb-[50px] scroll-pb-[56px]"
              }
              ref={listRef}
            >
            <ErrorBoundary scope="view" resetKey={mode}>
            <Suspense fallback={<LoadingState />}>
            {mode === "clipboard" ? (
              <ClipboardHistory
                clips={launcher.clipEntries}
                query={query}
                selected={selected}
                memoryOnly={launcher.subviewMemory}
                busy={launcher.subviewBusy}
                error={launcher.subviewError}
                typeFilter={launcher.clipTypeFilter}
                onTypeFilterChange={launcher.setClipTypeFilter}
                onSelect={launcher.setSelected}
                onRun={(_clip, index) => void launcher.restoreClipAt(index)}
                onTogglePin={launcher.pinClip}
                onRemove={launcher.removeClip}
                onClearUnpinned={launcher.clearUnpinnedClips}
                externalActions
                onActionStateChange={handleClipboardActionState}
                platform={platformLabel}
              />
            ) : mode === "files" ? (
              <FileSearch
                rows={launcher.fileEntries}
                query={query}
                selected={selected}
                indexed={launcher.subviewIndexed}
                authorizedRoots={launcher.fileAuthorizedRoots}
                loading={launcher.subviewBusy}
                requestId={launcher.fileRequestId}
                error={launcher.subviewError}
                onSelect={launcher.setSelected}
                onRun={(_row, index) => {
                  launcher.openFileAt(index);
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
                filter={launcher.noteFilter}
                onSelect={launcher.setSelected}
                onOpen={(note) => launcher.openNoteAt(note.id)}
              />
            ) : mode === "window-layout" ? (
              <WindowLayoutView
                enabled={launcher.layoutPreviewEnabled}
                query={query}
                groupFilter={launcher.layoutGroupFilter}
                screens={launcher.layoutScreens}
                selectedIndex={selected}
                shortcutDrafts={launcher.layoutDrafts}
                onSelectIndex={launcher.setSelected}
                onShortcutDraftChange={launcher.setLayoutDraft}
                onPreviewCommand={(result) => launcher.previewLayoutCommand(result.commandId)}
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
            ) : mode === "browser" ? (
              <BrowserTabsView
                items={launcher.browserTabEntries}
                selectedIndex={selected}
                loading={launcher.subviewBusy}
                error={launcher.subviewError}
                onSelect={launcher.setSelected}
                onActivate={(item) => launcher.activateBrowserTab(item)}
                onOpenSettings={() => launcher.openSettings("general")}
              />
            ) : mode === "emoji" ? (
              <EmojiPickerView
                sections={launcher.emojiSections}
                selectedIndex={selected}
                skinTone={launcher.emojiSkinTone}
                pinnedChars={launcher.emojiPinned}
                loading={launcher.emojiLoading}
                onSelect={launcher.setSelected}
                onActivate={launcher.activateEmojiAt}
              />
            ) : mode === "apple-shortcuts" ? (
              <AppleShortcutsView
                items={launcher.appleShortcutEntries}
                selected={selected}
                loading={launcher.subviewBusy}
                error={launcher.subviewError}
                onSelect={launcher.setSelected}
                onRun={(item) => launcher.runAppleShortcut(item.name)}
              />
            ) : mode === "powertoys" ? (
              <PowerToysView
                status={launcher.powerToysStatus}
                lightSwitch={launcher.powerToysLightSwitch}
                modules={launcher.powerToysModules}
                loading={launcher.subviewBusy}
                busyId={launcher.powerToysBusyId}
                onRefresh={launcher.refreshPowerToys}
                onOpenDownload={launcher.openPowerToysDownload}
                onToggleLightSwitch={launcher.togglePowerToysLightSwitch}
                onSetLightSwitchMode={launcher.setPowerToysLightSwitchMode}
                onToggleModule={launcher.togglePowerToysModule}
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
                category={storeCategory}
                selectedIndex={selected}
                onSelect={launcher.setSelected}
                onBack={() => void launcher.navigateBack()}
                onOpenSettings={handleOpenStoreSettings}
                onCopyText={copyTextValue}
                onEmbeddedStateChange={handleStoreEmbeddedState}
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
                  onSelect={launcher.quickLinkTarget ? noopSelect : launcher.setSelected}
                  onRun={handleRunResult}
                  onVisible={launcher.requestIcon}
                  onReorderFavorites={launcher.reorderFavorites}
                  onCopyCalcInsight={handleCopyCalcInsight}
                  onFillCalcExpression={launcher.setQueryValue}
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
            </Suspense>
            </ErrorBoundary>
            </div>
          </div>

          <ErrorBoundary scope="view" resetKey={mode} fallback={null}>
            <Footer
              mode={mode}
              settingsHint={settingsHint}
              status={status}
              primaryLabelOverride={footerPrimaryLabel}
              leftContent={footerLeftContent}
              modifier={platformModifier(platformLabel)}
              menuOpen={rootMenuOpen}
              onOpenMenu={
                mode === "root"
                  ? () => {
                      toggleOverlay({ type: "toggle-menu", available: true });
                    }
                  : undefined
              }
              onRunPrimary={() => {
                void launcher.runPrimary();
              }}
              onOpenActions={
                mode !== "plugin"
                  ? () => {
                      toggleOverlay({ type: "toggle-actions", available: true });
                    }
                  : undefined
              }
            />
          </ErrorBoundary>
        </>
      )}

      <ErrorBoundary scope="view" resetKey={mode} fallback={null}>
        {quicklinkDialog !== null ? (
          <Suspense fallback={null}>
            <QuicklinkFormDialog
              open
              mode={quicklinkDialog.mode}
              initialTitle={quicklinkDialog.title}
              initialTarget={quicklinkDialog.target}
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
          </Suspense>
        ) : null}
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
          skipRestoreFocus={overlaySwitchRef.current}
          onClose={closeOverlay}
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
                : mode === "window-layout"
                  ? selectedLayoutPreset?.title ?? t("builtin.window-layout.title")
                : mode === "bookmarks"
                  ? selectedBookmark?.bookmark.title
                : mode === "browser"
                  ? selectedBrowserTab?.title || selectedBrowserTab?.url
                    : mode === "uninstall"
                      ? selectedUninstall?.name
                      : mode === "processes" || mode === "monitor"
                        ? selectedProcess?.name
                        : mode === "packages"
                          ? selectedPackage?.name
                        : mode === "apple-shortcuts"
                          ? activeAppleShortcut?.name
                        : mode === "powertoys"
                          ? t("builtin.powertoys.title")
                        : mode === "store"
                          ? storePanelState.title ?? t("store.aria")
              : selectedRootResult
                ? translateText(selectedRootResult.title)
                : undefined
          }
          actions={
            mode === "clipboard"
              ? clipboardActionStateRef.current.actions
              : mode === "store"
                ? storePanelState.actions
              : sortedPanelActions
          }
          skipRestoreFocus={overlaySwitchRef.current}
          onSwitchToFilter={hasViewFilter ? () => switchOverlay("filter") : undefined}
          onClose={closeOverlay}
        />
      </ErrorBoundary>
    </div>
  );
}
