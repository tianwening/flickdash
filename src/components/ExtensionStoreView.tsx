import { useCallback, useEffect, useMemo, useRef, useState } from "react";

import {
  storeGetConfig,
  storeSearchExtensions,
  storeUninstallExtension,
  type StoreConfig,
  type StoreExtensionView,
} from "../ipc";

interface Props {
  /** Optional preloaded registry JSON for offline/test use. */
  initialRegistryJson?: string;
  /** True when rendered directly inside the main launcher panel. */
  embedded?: boolean;
  onBack?: () => void;
  onChanged?: () => void;
  notify?: (message: string, style?: "info" | "error" | "warning") => void;
}

const PAGE_SIZE = 20;

const STATUS_LABEL: Record<StoreExtensionView["status"], string> = {
  not_installed: "未安装",
  installed: "已安装",
  update_available: "可更新",
};

const CATEGORIES = ["", "Utilities", "Productivity", "Developer Tools", "Communication"];

export function ExtensionStoreView({
  initialRegistryJson = "",
  embedded = false,
  onBack,
  onChanged,
  notify,
}: Props) {
  const [config, setConfig] = useState<StoreConfig | null>(null);
  const [registryUrl, setRegistryUrl] = useState("");
  const [registryJson, setRegistryJson] = useState(initialRegistryJson);
  const [query, setQuery] = useState("");
  const [category, setCategory] = useState("");
  const [platform, setPlatform] = useState("");
  const [items, setItems] = useState<StoreExtensionView[]>([]);
  const [visibleCount, setVisibleCount] = useState(PAGE_SIZE);
  const [selectedIndex, setSelectedIndex] = useState(0);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const autoFetched = useRef(false);

  useEffect(() => {
    void storeGetConfig()
      .then((cfg) => {
        setConfig(cfg);
        setRegistryUrl(cfg.defaultRegistryUrl);
      })
      .catch((err) => setError(String(err)));
  }, []);

  const fetchRemote = useCallback(
    async (targetUrl: string) => {
      const trimmed = targetUrl.trim();
      if (!trimmed.startsWith("https://")) {
        setError("仅允许使用 https:// 索引 URL");
        return;
      }
      setBusy(true);
      setError(null);
      try {
        const response = await fetch(trimmed);
        if (!response.ok) {
          throw new Error(`HTTP ${response.status} ${response.statusText}`);
        }
        const text = await response.text();
        setRegistryJson(text);
        notify?.("已拉取远程索引", "info");
      } catch (err) {
        setError(`拉取失败：${String(err)}`);
      } finally {
        setBusy(false);
      }
    },
    [notify],
  );

  // Auto-pull the online registry once when opening Store directly.
  useEffect(() => {
    if (autoFetched.current || initialRegistryJson || !registryUrl) return;
    autoFetched.current = true;
    void fetchRemote(registryUrl);
  }, [fetchRemote, initialRegistryJson, registryUrl]);

  const refresh = useCallback(async () => {
    if (!registryJson.trim()) {
      setItems([]);
      return;
    }
    setBusy(true);
    setError(null);
    try {
      const results = await storeSearchExtensions(
        registryJson,
        query || undefined,
        category || undefined,
        platform || undefined,
      );
      setItems(results);
      setVisibleCount(PAGE_SIZE);
      setSelectedIndex(0);
    } catch (err) {
      setItems([]);
      setError(String(err));
    } finally {
      setBusy(false);
    }
  }, [category, platform, query, registryJson]);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  const visibleItems = useMemo(() => items.slice(0, visibleCount), [items, visibleCount]);
  const selectedItem = visibleItems[selectedIndex] ?? null;

  const handleScroll = useCallback(
    (event: React.UIEvent<HTMLDivElement>) => {
      const el = event.currentTarget;
      if (el.scrollTop + el.clientHeight >= el.scrollHeight - 48) {
        setVisibleCount((current) =>
          current < items.length ? Math.min(current + PAGE_SIZE, items.length) : current,
        );
      }
    },
    [items.length],
  );

  const handleUninstall = useCallback(
    async (id: string) => {
      setBusy(true);
      setError(null);
      try {
        await storeUninstallExtension(id);
        notify?.(`已卸载 ${id}`, "info");
        onChanged?.();
        await refresh();
      } catch (err) {
        setError(String(err));
      } finally {
        setBusy(false);
      }
    },
    [notify, onChanged, refresh],
  );

  const handlePrimaryAction = useCallback(
    (entry: StoreExtensionView) => {
      if (entry.status === "installed") {
        void handleUninstall(entry.extension.id);
      } else {
        notify?.(
          `${entry.extension.name} v${entry.extension.version} · 请通过 SHA-256 校验后本地安装`,
          "info",
        );
      }
    },
    [handleUninstall, notify],
  );

  const handleKeyDown = useCallback(
    (event: React.KeyboardEvent) => {
      if (event.key === "Escape" && onBack) {
        event.preventDefault();
        onBack();
        return;
      }
      if (event.key === "ArrowDown") {
        event.preventDefault();
        setSelectedIndex((idx) => Math.min(idx + 1, Math.max(visibleItems.length - 1, 0)));
      } else if (event.key === "ArrowUp") {
        event.preventDefault();
        setSelectedIndex((idx) => Math.max(idx - 1, 0));
      } else if (event.key === "Enter" && selectedItem) {
        event.preventDefault();
        handlePrimaryAction(selectedItem);
      }
    },
    [handlePrimaryAction, onBack, selectedItem, visibleItems.length],
  );

  return (
    <section
      className={embedded ? "store-shell store-embedded" : "settings-section"}
      aria-label="扩展商店"
      onKeyDown={handleKeyDown}
    >
      <header className="store-header">
        {embedded && onBack && (
          <button type="button" className="store-back" onClick={onBack} aria-label="返回">
            ‹
          </button>
        )}
        <input
          className="store-search"
          aria-label="搜索扩展"
          value={query}
          onChange={(event) => setQuery(event.target.value)}
          placeholder="Search Store for Extensions..."
          autoFocus={embedded}
        />
        <select
          className="store-category"
          aria-label="筛选分类"
          value={category}
          onChange={(event) => setCategory(event.target.value)}
        >
          {CATEGORIES.map((cat) => (
            <option key={cat || "all"} value={cat}>
              {cat || "All Categories"}
            </option>
          ))}
        </select>
      </header>

      {!embedded && (
        <div className="settings-row">
          <input
            aria-label="索引 URL"
            value={registryUrl}
            onChange={(event) => setRegistryUrl(event.target.value)}
            placeholder="https://raw.githubusercontent.com/tianwening/flickdash-extensions/main/registry.json"
          />
          <button type="button" onClick={() => void fetchRemote(registryUrl)} disabled={busy}>
            拉取远程索引
          </button>
          <select
            aria-label="筛选平台"
            value={platform}
            onChange={(event) => setPlatform(event.target.value)}
          >
            <option value="">全部平台</option>
            <option value="macos">macOS</option>
            <option value="windows">Windows</option>
          </select>
        </div>
      )}

      {!embedded && config && (
        <p className="settings-hint">HTTPS 白名单：{config.allowedHosts.join(" / ")}</p>
      )}

      {!embedded && (
        <div className="settings-row">
          <textarea
            aria-label="索引 JSON"
            rows={2}
            value={registryJson}
            onChange={(event) => setRegistryJson(event.target.value)}
            placeholder="粘贴本地或已下载的 registry.json 内容以离线预览和校验"
          />
        </div>
      )}

      {error && (
        <p className="settings-error" role="alert">
          {error}
        </p>
      )}

      <div className="store-list" onScroll={handleScroll} role="listbox" aria-label="扩展列表">
        {busy && visibleItems.length === 0 && <p className="settings-hint">正在拉取并校验索引…</p>}

        {!busy && visibleItems.length === 0 && (
          <p className="settings-hint">暂无匹配的扩展。</p>
        )}

        {visibleItems.map((entry, idx) => {
          const { extension, status, installedVersion } = entry;
          const active = idx === selectedIndex;
          return (
            <article
              key={extension.id}
              role="option"
              aria-selected={active}
              className={active ? "store-card is-selected" : "store-card"}
              onMouseEnter={() => setSelectedIndex(idx)}
              onClick={() => handlePrimaryAction(entry)}
            >
              <div className="store-icon" aria-hidden="true">
                {extension.name.slice(0, 1).toUpperCase()}
              </div>
              <div className="store-meta">
                <div className="store-title-row">
                  <strong>{extension.name}</strong>
                  <span className="store-version">v{extension.version}</span>
                </div>
                <p className="store-desc">{extension.description}</p>
              </div>
              <div className="store-right">
                <span className="store-badge">{STATUS_LABEL[status]}</span>
                <span className="store-author">
                  {installedVersion ? `本地 v${installedVersion}` : extension.author}
                </span>
              </div>
            </article>
          );
        })}

        {visibleCount < items.length && (
          <p className="settings-hint store-more">向下滚动加载更多（{visibleCount}/{items.length}）…</p>
        )}
      </div>

      <footer className="store-footer">
        <span className="store-footer-brand">Store</span>
        <div className="store-footer-actions">
          {selectedItem && (
            <button
              type="button"
              onClick={() => handlePrimaryAction(selectedItem)}
              disabled={busy}
            >
              {selectedItem.status === "installed"
                ? "卸载"
                : selectedItem.status === "update_available"
                  ? "更新"
                  : "Show Details ↵"}
            </button>
          )}
        </div>
      </footer>
    </section>
  );
}
