import { useCallback, useEffect, useMemo, useRef, useState } from "react";

import { BookmarksView } from "./components/BookmarksView";
import { ExtensionStoreView } from "./components/ExtensionStoreView";
import { bookmarkOpen, fileOpen, fileReveal } from "./ipc";
import { ActionPanel, type ActionItem } from "./components/ActionPanel";
import {
  ClipboardHistory,
  CONTENT_TYPE_LABELS,
  type ClipboardTypeFilter,
} from "./components/ClipboardHistory";
import { ConfirmDialog } from "./components/ConfirmDialog";
import { ErrorBoundary } from "./components/ErrorBoundary";
import { FileSearch } from "./components/FileSearch";
import { FilterDropdown, type FilterOption } from "./components/FilterDropdown";
import { Footer } from "./components/Footer";
import { OnboardingView } from "./components/OnboardingView";
import { isOnboardingCompleted } from "./components/settings/importHistory";
import { PluginView } from "./components/PluginView";
import { ResultList } from "./components/ResultList";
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
  platformModifierKeys,
  sortActionsBySection,
} from "./interaction/contract";
import { getQuickLinkPlaceholderLabel } from "./lib/quicklink";

import { errorMessage, translateText } from "./i18n/i18n";
/**
 * The panel.
 *
 * The view only wires the controller to the components. Everything that
 * decides something lives in the controller or in the backend.
 */
export default function App() {
  const { t } = useI18n();
  const launcher = useLauncher();
  const [showOnboarding, setShowOnboarding] = useState(() => !isOnboardingCompleted());
  const [clipTypeFilter, setClipTypeFilter] = useState<ClipboardTypeFilter>("all");
  const [clipFilterOpen, setClipFilterOpen] = useState(false);
  const [rootActionsOpen, setRootActionsOpen] = useState(false);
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
  } = launcher;

  // Keep the selected row visible when the keyboard walks past the fold.
  useEffect(() => {
    const list = listRef.current;
    const row = list?.querySelector(`[data-index="${selected}"]`);
    row?.scrollIntoView({ block: "nearest" });
  }, [selected, results, items, launcher.clipEntries, launcher.fileEntries, listRef]);

  const platformLabel = platform === "windows" ? "windows" : "macos";
  const settingsHint = platformLabel === "macos" ? "⌘," : "Ctrl+,";
  const subview =
    mode === "clipboard" ||
    mode === "files" ||
    mode === "snippets" ||
    mode === "window-layout" ||
    mode === "bookmarks" ||
    mode === "store";
  // The keys of the panel are handled on the window, not on the panel
  // element. A key press only bubbles through the element that holds the
  // focus, so a handler on the panel stayed silent whenever the focus sat
  // outside of it — after a click on a heading, for example. Escape then
  // did nothing, and the settings could not be left.
  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      launcher.onKeyDown(event);
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [launcher.onKeyDown]);

  useEffect(() => {
    const onWindowFocus = () => {
      if (mode === "settings" || rootActionsOpen || clipFilterOpen) return;
      if (launcher.quickLinkTarget) {
        launcher.quickLinkInputRef.current?.focus();
        return;
      }
      inputRef.current?.focus();
    };
    window.addEventListener("focus", onWindowFocus);
    return () => window.removeEventListener("focus", onWindowFocus);
  }, [clipFilterOpen, inputRef, launcher.quickLinkInputRef, launcher.quickLinkTarget, mode, rootActionsOpen]);

  useEffect(() => {
    if (mode !== "clipboard") {
      setClipFilterOpen(false);
    }
    if (mode === "clipboard" || mode === "plugin" || mode === "settings") {
      setRootActionsOpen(false);
    }
    const onKeyDown = (event: KeyboardEvent) => {
      if (mode === "clipboard" && isFilterShortcut(event)) {
        event.preventDefault();
        event.stopPropagation();
        setClipFilterOpen((prev) => !prev);
        return;
      }
      if (
        mode !== "plugin" &&
        mode !== "settings" &&
        isActionShortcut(event)
      ) {
        event.preventDefault();
        event.stopPropagation();
        setRootActionsOpen((prev) => !prev);
      }
    };
    window.addEventListener("keydown", onKeyDown, true);
    return () => window.removeEventListener("keydown", onKeyDown, true);
  }, [mode]);

  const selectedRootResult = mode === "root" ? results[selected] ?? null : null;
  const selectedFile = mode === "files" ? launcher.fileEntries[selected] ?? null : null;
  const selectedSnippet = mode === "snippets" ? launcher.snippetEntries[selected] ?? null : null;
  const selectedBookmark = mode === "bookmarks" ? launcher.bookmarkEntries[selected] ?? null : null;
  const rootPanelActions: ActionItem[] = [];
  if (mode === "files") {
    if (selectedFile) {
      rootPanelActions.push(
        {
          id: "file-open",
          title: t("files.action.open"),
          icon: "↩",
          shortcut: ["↩"],
          section: "primary",
          onSelect: () => {
            launcher.previewFileAt(selected);
            void fileOpen(selectedFile.path).catch((error) =>
              launcher.notify(errorMessage(error), "error"),
            );
          },
        },
        {
          id: "file-reveal",
          title: t("files.action.reveal"),
          icon: "⌖",
          shortcut: platformLabel === "macos" ? ["⌘", "↵"] : ["Ctrl", "Enter"],
          section: "primary",
          onSelect: () => {
            void fileReveal(selectedFile.path).catch((error) =>
              launcher.notify(errorMessage(error), "error"),
            );
          },
        },
        {
          id: "file-copy-path",
          title: translateText("files.action.copyPath"),
          icon: "⧉",
          shortcut: platformLabel === "macos" ? ["⌘", "⇧", "C"] : ["Ctrl", "Shift", "C"],
          section: "primary",
          onSelect: () => {
            if (!navigator.clipboard?.writeText) return;
            void navigator.clipboard
              .writeText(selectedFile.path)
              .then(() => {
                launcher.notify(translateText("files.action.pathCopied"), "info");
              })
              .catch((error) => launcher.notify(errorMessage(error), "error"));
          },
        },
      );
    }
  } else if (mode === "snippets" && selectedSnippet) {
    rootPanelActions.push({
      id: "snippet-expand",
      title: t("snippets.expand"),
      icon: "↩",
      shortcut: ["↩"],
      section: "primary",
      onSelect: () => {
        void launcher.expandSnippetAt(selected);
      },
    });
  } else if (mode === "bookmarks" && selectedBookmark) {
    rootPanelActions.push({
      id: "bookmark-open",
      title: t("footer.open"),
      icon: "↩",
      shortcut: ["↩"],
      section: "primary",
      onSelect: () => {
        void bookmarkOpen(selectedBookmark.bookmark.url).catch((error) =>
          launcher.notify(errorMessage(error), "error"),
        );
      },
    });
  } else if (selectedRootResult) {
    rootPanelActions.push({
      id: "open",
      // A snippet is not opened, it is expanded: the panel says what the row
      // does, so the action is not called the wrong thing.
      title: selectedRootResult.kind === "snippet" ? t("snippets.expand") : t("footer.open"),
      icon: "↩",
      shortcut: ["↩"],
      section: "primary",
      onSelect: () => {
        void launcher.runResult(selectedRootResult, "keyboard");
      },
    });
  }
  rootPanelActions.push({
    id: "settings",
    title: t("footer.settings"),
    icon: "⚙",
    shortcut: [...platformModifierKeys(platformLabel), ","],
    section: "app",
    onSelect: () => {
      launcher.openSettings();
    },
  });
  const sortedPanelActions = sortActionsBySection(rootPanelActions);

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
    <div className={`relative flex h-full flex-col overflow-hidden rounded-panel border border-border bg-background shadow-[var(--shadow)] mode-${mode}`}>
      {mode === "settings" ? (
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
      ) : (
        <>
          <SearchBar
            value={query}
            placeholder={placeholder}
            inputRef={inputRef}
            crumb={
              launcher.quickLinkTarget ||
              (subview && mode !== "clipboard") ||
              (mode === "plugin" && launcher.tree)
                ? t("app.backCrumb")
                : null
            }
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
              ) : null
            }
            quickLinkParam={
              launcher.quickLinkTarget
                ? {
                    label: launcher.quickLinkTarget.title,
                    url: launcher.quickLinkTarget.subtitle ?? undefined,
                    value: launcher.quickLinkArg,
                    placeholder:
                      getQuickLinkPlaceholderLabel(launcher.quickLinkTarget.subtitle ?? "") ??
                      t("quicklink.paramPlaceholder"),
                    inputRef: launcher.quickLinkInputRef,
                    onChange: launcher.setQuickLinkArg,
                  }
                : null
            }
            onChange={launcher.setQueryValue}
            onCompositionStart={launcher.onCompositionStart}
            onCompositionEnd={launcher.onCompositionEnd}
            onCrumb={() => void launcher.escape()}
          />

          <div className="body flex-1 overflow-y-auto scroll-smooth p-2" ref={listRef}>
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
            ) : mode === "window-layout" ? (
              <WindowLayoutView
                enabled={launcher.layoutPreviewEnabled}
                selectedIndex={selected}
                shortcutDrafts={launcher.layoutDrafts}
                onSelectIndex={launcher.setSelected}
                onShortcutDraftChange={launcher.setLayoutDraft}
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
            ) : mode === "store" ? (
              <ExtensionStoreView
                embedded
                onBack={() => void launcher.escape()}
                notify={launcher.notify}
              />
            ) : mode === "root" ? (
              results.length === 0 ? (
                <div className="empty">
                  <div className="empty-title">
                    {searching || stale
                      ? t("app.empty.searching")
                      : query
                        ? t("app.empty.noResults")
                        : t("app.empty.startTyping")}
                  </div>
                  {!searching && !stale && query ? (
                    <div className="empty-hint">{t("app.empty.hint")}</div>
                  ) : null}
                </div>
              ) : (
                <ResultList
                  results={results}
                  selected={selected}
                  icons={icons}
                  stale={stale}
                  onSelect={launcher.setSelected}
                  onRun={(result) => void launcher.runResult(result)}
                  onVisible={launcher.requestIcon}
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

          <Footer
            mode={mode}
            settingsHint={settingsHint}
            status={status}
            modifier={platformModifier(platformLabel)}
            onOpenActions={
              mode !== "plugin"
                ? () => setRootActionsOpen((prev) => !prev)
                : undefined
            }
          />
        </>
      )}

      <ConfirmDialog request={confirmRequest} onReply={replyConfirm} />
      <ToastStack toasts={toasts} />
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
              : mode === "bookmarks"
                ? selectedBookmark?.bookmark.title
            : selectedRootResult
              ? translateText(selectedRootResult.title)
              : undefined
        }
        actions={
          mode === "clipboard"
            ? clipboardActionStateRef.current.actions
            : sortedPanelActions
        }
        onClose={() => setRootActionsOpen(false)}
      />
    </div>
  );
}
