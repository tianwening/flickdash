import { useCallback, useEffect, useMemo, useRef, useState } from "react";

import { errorMessage, useI18n } from "../i18n/i18n";
import type { ToastStyle } from "../launcher/toasts";
import { Artwork } from "./icons/Artwork";
import { EmptyState } from "./ui/EmptyState";
import { LoadingState } from "./ui/LoadingState";
import {
  storeGetConfig,
  storeInstallRemote,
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
  /** Optional external query controlled by the main launcher search bar. */
  query?: string;
  onBack?: () => void;
  onChanged?: () => void;
  notify?: (message: string, style?: ToastStyle) => void;
}

const PAGE_SIZE = 20;

const CATEGORIES = ["", "Utilities", "Productivity", "Developer Tools", "Communication"];

export function ExtensionStoreView({
  initialRegistryJson = "",
  embedded = false,
  query: externalQuery,
  onBack,
  onChanged,
  notify,
}: Props) {
  const { t } = useI18n();
  const statusLabel: Record<StoreExtensionView["status"], string> = {
    not_installed: t("store.status.notInstalled"),
    installed: t("store.status.installed"),
    update_available: t("store.status.updateAvailable"),
  };
  const [config, setConfig] = useState<StoreConfig | null>(null);
  const [registryUrl, setRegistryUrl] = useState("");
  const [registryJson, setRegistryJson] = useState(initialRegistryJson);
  const [localQuery, setLocalQuery] = useState("");
  const query = externalQuery ?? localQuery;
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
      .catch((err) => setError(errorMessage(err)));
  }, []);

  const fetchRemote = useCallback(
    async (targetUrl: string) => {
      const trimmed = targetUrl.trim();
      if (!trimmed.startsWith("https://")) {
        setError(t("store.error.httpsOnly"));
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
        notify?.(t("store.toast.fetched"), "success");
      } catch (err) {
        setError(t("store.error.fetchFailed", { error: errorMessage(err) }));
      } finally {
        setBusy(false);
      }
    },
    [notify, t],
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
      setError(errorMessage(err));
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
        notify?.(t("store.toast.uninstalled", { id }), "success");
        onChanged?.();
        await refresh();
      } catch (err) {
        setError(errorMessage(err));
      } finally {
        setBusy(false);
      }
    },
    [notify, onChanged, refresh, t],
  );

  const handleInstall = useCallback(
    async (entry: StoreExtensionView) => {
      setBusy(true);
      setError(null);
      try {
        const id = await storeInstallRemote(
          entry.extension.archiveUrl,
          entry.extension.sha256,
          entry.extension.sizeBytes,
        );
        notify?.(
          t("store.toast.installed", {
            id,
            version: entry.extension.version,
          }),
          "success",
        );
        onChanged?.();
        await refresh();
      } catch (err) {
        setError(errorMessage(err));
      } finally {
        setBusy(false);
      }
    },
    [notify, onChanged, refresh, t],
  );

  const handlePrimaryAction = useCallback(
    (entry: StoreExtensionView) => {
      if (entry.status === "installed") {
        void handleUninstall(entry.extension.id);
      } else {
        void handleInstall(entry);
      }
    },
    [handleInstall, handleUninstall],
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
      className={embedded ? "store-shell store-embedded" : "rounded-panel border border-border bg-elevated/60 p-3.5 shadow-sm"}
      aria-label={t("store.aria")}
      onKeyDown={handleKeyDown}
    >
      <header className="store-header">
        {!embedded && (
          <input
            className="store-search"
            aria-label={t("store.searchAria")}
            value={localQuery}
            onChange={(event) => setLocalQuery(event.target.value)}
            placeholder={t("store.searchPlaceholder")}
          />
        )}
        <select
          className="store-category"
          aria-label={t("store.categoryAria")}
          value={category}
          onChange={(event) => setCategory(event.target.value)}
        >
          {CATEGORIES.map((cat) => (
            <option key={cat || "all"} value={cat}>
              {cat || t("store.allCategories")}
            </option>
          ))}
        </select>
      </header>

      {!embedded && (
        <div className="flex items-center gap-2 rounded-[10px] border border-border bg-elevated/60 p-2">
          <input
            className="min-w-0 flex-1 rounded-md border border-border bg-background px-2.5 py-1.5 text-[12px] text-foreground outline-none focus:border-primary/50"
            aria-label={t("store.indexUrlAria")}
            value={registryUrl}
            onChange={(event) => setRegistryUrl(event.target.value)}
            placeholder="https://raw.githubusercontent.com/tianwening/flickdash-extensions/main/registry.json"
          />
          <button
            type="button"
            className="inline-flex h-[26px] shrink-0 cursor-pointer items-center justify-center gap-1.5 whitespace-nowrap rounded-[6px] border-0 bg-sunken px-3 text-[12.5px] text-foreground hover:not-disabled:bg-border disabled:cursor-default disabled:opacity-50"
            onClick={() => void fetchRemote(registryUrl)}
            disabled={busy}
          >
            {t("store.fetchRemote")}
          </button>
          <select
            className="rounded-md border border-border bg-background px-2 py-1.5 text-[12px] text-foreground outline-none"
            aria-label={t("store.platformAria")}
            value={platform}
            onChange={(event) => setPlatform(event.target.value)}
          >
            <option value="">{t("store.allPlatforms")}</option>
            <option value="macos">macOS</option>
            <option value="windows">Windows</option>
          </select>
        </div>
      )}

      {!embedded && config && (
        <p className="text-[12px] text-muted-foreground">
          {t("store.allowlist", { hosts: config.allowedHosts.join(" / ") })}
        </p>
      )}

      {!embedded && (
        <div className="flex items-center gap-2 rounded-[10px] border border-border bg-elevated/60 p-2">
          <textarea
            className="min-w-0 flex-1 rounded-md border border-border bg-background px-2.5 py-1.5 font-mono text-[11px] text-foreground outline-none focus:border-primary/50"
            aria-label={t("store.indexJsonAria")}
            rows={2}
            value={registryJson}
            onChange={(event) => setRegistryJson(event.target.value)}
            placeholder={t("store.indexJsonPlaceholder")}
          />
        </div>
      )}

      {error && (
        <p className="rounded-control border border-destructive/30 bg-destructive/10 px-3 py-2 text-[12px] text-destructive" role="alert">
          {error}
        </p>
      )}

      <div className="store-list" onScroll={handleScroll} role="listbox" aria-label={t("store.listAria")}>
        {busy && visibleItems.length === 0 && <LoadingState label={t("store.loading")} />}

        {!busy && visibleItems.length === 0 && (
          <EmptyState artwork="store" title={t("store.empty")} />
        )}

        {visibleItems.map((entry, idx) => {
          const { extension, status, installedVersion } = entry;
          const active = idx === selectedIndex;
          return (
            <article
              key={extension.id}
              role="option"
              aria-selected={active}
              className={`flex cursor-pointer items-center gap-3 rounded-[10px] border border-transparent px-2.5 py-2 transition-colors ${
                active ? "bg-accent shadow-[inset_0_0_0_1px_var(--border)]" : "hover:bg-sunken/60"
              }`}
              onMouseEnter={() => setSelectedIndex(idx)}
              onClick={() => handlePrimaryAction(entry)}
            >
              <span className="flex size-9 shrink-0 items-center justify-center" aria-hidden="true">
                <Artwork name="plugins" size={30} />
              </span>
              <div className="min-w-0 flex-1">
                <div className="flex items-baseline gap-2">
                  <strong className="truncate text-[13px] font-medium text-foreground">
                    {extension.name}
                  </strong>
                  <span className="shrink-0 text-[11px] text-faint-foreground">
                    v{extension.version}
                  </span>
                </div>
                <p className="truncate text-[12px] text-muted-foreground">
                  {extension.description}
                </p>
              </div>
              <div className="flex shrink-0 flex-col items-end gap-1">
                <span className="rounded-full bg-sunken px-2 py-0.5 text-[11px] text-muted-foreground">
                  {statusLabel[status]}
                </span>
                <span className="text-[11px] text-faint-foreground">
                  {installedVersion
                    ? t("store.localVersion", { version: installedVersion })
                    : extension.author}
                </span>
              </div>
            </article>
          );
        })}

        {visibleCount < items.length && (
          <p className="store-more text-[12px] text-muted-foreground">
            {t("store.loadMore", { visible: visibleCount, total: items.length })}
          </p>
        )}
      </div>

      <footer className="store-footer">
        <span className="store-footer-brand">{t("store.aria")}</span>
        <div className="store-footer-actions">
          {selectedItem && (
            <button
              type="button"
              onClick={() => handlePrimaryAction(selectedItem)}
              disabled={busy}
            >
              {selectedItem.status === "installed"
                ? t("plugins.uninstall")
                : selectedItem.status === "update_available"
                  ? t("store.update")
                  : t("store.showDetails")}
            </button>
          )}
        </div>
      </footer>
    </section>
  );
}
