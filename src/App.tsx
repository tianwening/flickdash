import { useEffect } from "react";

import { BookmarksView } from "./components/BookmarksView";
import { ExtensionStoreView } from "./components/ExtensionStoreView";
import { bookmarkOpen } from "./ipc";
import { ClipboardHistory } from "./components/ClipboardHistory";
import { ConfirmDialog } from "./components/ConfirmDialog";
import { ErrorBoundary } from "./components/ErrorBoundary";
import { FileSearch } from "./components/FileSearch";
import { Footer } from "./components/Footer";
import { PluginView } from "./components/PluginView";
import { ResultList } from "./components/ResultList";
import { SearchBar } from "./components/SearchBar";
import { SnippetsView } from "./components/SnippetsView";
import { ToastStack } from "./components/ToastStack";
import { WindowLayoutView } from "./components/WindowLayoutView";
import SettingsView from "./components/SettingsView";
import { useLauncher } from "./hooks/useLauncher";
import { useI18n } from "./i18n";

import { errorMessage } from "./i18n";
/**
 * The panel.
 *
 * The view only wires the controller to the components. Everything that
 * decides something lives in the controller or in the backend.
 */
export default function App() {
  const { t } = useI18n();
  const launcher = useLauncher();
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
    history,
    historyEnabled,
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
  const showHistory =
    mode === "root" && query.trim().length === 0 && historyEnabled && history.length > 0;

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

  return (
    <div className={`panel mode-${mode}`}>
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
            crumb={subview || (mode === "plugin" && launcher.tree) ? t("app.backCrumb") : null}
            onChange={launcher.setQueryValue}
            onCompositionStart={launcher.onCompositionStart}
            onCompositionEnd={launcher.onCompositionEnd}
            onCrumb={() => void launcher.escape()}
          />

          <div className="body" ref={listRef}>
            <ErrorBoundary scope="view" resetKey={mode}>
            {mode === "clipboard" ? (
              <ClipboardHistory
                clips={launcher.clipEntries}
                query={query}
                selected={selected}
                memoryOnly={launcher.subviewMemory}
                busy={launcher.subviewBusy}
                error={launcher.subviewError}
                onSelect={launcher.setSelected}
                onRun={(_clip, index) => void launcher.restoreClipAt(index)}
                onTogglePin={launcher.pinClip}
                onRemove={launcher.removeClip}
                onClearUnpinned={launcher.clearUnpinnedClips}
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
                onRun={(_row, index) => launcher.previewFileAt(index)}
              />
            ) : mode === "snippets" ? (
              <SnippetsView
                snippets={launcher.snippetEntries}
                query={query}
                selected={selected}
                clipboardEnabled={false}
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

          {showHistory ? (
            <div className="history">
              <div className="history-title">{t("app.history.title")}</div>
              <div className="history-items">
                {history.map((entry) => (
                  <button
                    key={entry.query}
                    type="button"
                    className="history-chip"
                    onClick={() => {
                      launcher.setQueryValue(entry.query);
                      launcher.setSelected(0);
                      launcher.focusInput();
                    }}
                  >
                    {entry.query}
                  </button>
                ))}
              </div>
            </div>
          ) : null}

          <Footer
            mode={mode}
            settingsHint={settingsHint}
            status={status}
            modifier={platformLabel === "macos" ? "⌘" : "Ctrl+"}
          />
        </>
      )}

      <ConfirmDialog request={confirmRequest} onReply={replyConfirm} />
      <ToastStack toasts={toasts} />
    </div>
  );
}
