import { useEffect } from "react";

import { Footer } from "./components/Footer";
import { PluginView } from "./components/PluginView";
import { ResultList } from "./components/ResultList";
import { SearchBar } from "./components/SearchBar";
import { ToastStack } from "./components/ToastStack";
import SettingsView from "./components/SettingsView";
import { useLauncher } from "./hooks/useLauncher";

/**
 * The panel.
 *
 * The view only wires the controller to the components. Everything that
 * decides something lives in the controller or in the backend.
 */
export default function App() {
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
  }, [selected, results, items, listRef]);

  const platformLabel = platform === "windows" ? "windows" : "macos";
  const settingsHint = platformLabel === "macos" ? "⌘," : "Ctrl+,";
  const showHistory =
    mode === "root" && query.trim().length === 0 && historyEnabled && history.length > 0;

  return (
    <div className={`panel mode-${mode}`} onKeyDown={launcher.onKeyDown}>
      {mode === "settings" ? (
        <SettingsView
          platform={platform}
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
            crumb={mode === "plugin" && launcher.tree ? "← 返回" : null}
            onChange={launcher.setQueryValue}
            onCompositionStart={launcher.onCompositionStart}
            onCompositionEnd={launcher.onCompositionEnd}
            onCrumb={() => void launcher.escape()}
          />

          <div className="body" ref={listRef}>
            {mode === "root" ? (
              results.length === 0 ? (
                <div className="empty">
                  <div className="empty-title">
                    {searching || stale
                      ? "搜索中…"
                      : query
                        ? "没有匹配结果"
                        : "输入名称开始搜索"}
                  </div>
                  {!searching && !stale && query ? (
                    <div className="empty-hint">试试应用英文名、中文名或别名</div>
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
                emptyText="没有条目"
                sessionId={sessionId}
                generation={treeGeneration}
                platform={platformLabel}
                onNotice={(message) => launcher.notify(message, "warning")}
              />
            )}
          </div>

          {showHistory ? (
            <div className="history">
              <div className="history-title">最近搜索</div>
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

          <Footer mode={mode} settingsHint={settingsHint} status={status} />
        </>
      )}

      <ToastStack toasts={toasts} />
    </div>
  );
}
