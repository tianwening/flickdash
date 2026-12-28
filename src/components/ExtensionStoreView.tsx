import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  AlertCircle,
  ChevronDown,
  RefreshCw,
  Search,
  Settings,
} from "lucide-react";

import { errorMessage, useI18n } from "../i18n/i18n";
import type { ToastStyle } from "../launcher/toasts";
import { STORE_CATEGORY_OPTIONS, type StoreCategoryValue } from "../lib/storeCategories";
import { sortActionsBySection } from "../interaction/contract";
import {
  extensionUpdateConfirmation,
  formatPermissionSummary,
} from "../lib/pluginPermissions";
import type { ActionItem } from "./ActionPanel";
import { ConfirmDialog } from "./ConfirmDialog";
import { Artwork } from "./icons/Artwork";
import { EmptyState } from "./ui/EmptyState";
import { InlineError } from "./ui/InlineError";
import { LoadingState } from "./ui/LoadingState";
import {
  pluginSetPermission,
  storeFetchRegistry,
  storeGetConfig,
  storeInstallRemote,
  storeSearchExtensions,
  storeUninstallExtension,
  type StoreConfig,
  type StoreExtensionView,
} from "../ipc";

export interface StoreEmbeddedState {
  count: number;
  title?: string;
  primaryLabel?: string;
  actions: ActionItem[];
  runPrimary: (() => void) | null;
}

export function storeActionPlan({
  busy, embedded, handlePrimaryAction, handleRetry, onCopyText, onOpenSettings,
  primaryActionLabel, registryUrl, requestUninstall, selectedItem, t,
}: Pick<Props, "onCopyText" | "onOpenSettings"> & {
  busy: boolean;
  embedded: boolean;
  handlePrimaryAction: (entry: StoreExtensionView) => void;
  handleRetry: () => void;
  primaryActionLabel: (status: StoreExtensionView["status"]) => string;
  registryUrl: string;
  /** Shows the confirmation; nothing is removed before it is answered. */
  requestUninstall?: (entry: StoreExtensionView) => void;
  selectedItem: StoreExtensionView | null | undefined;
  t: ReturnType<typeof useI18n>["t"];
}): ActionItem[] {
  if (!embedded) return [];
  const list: ActionItem[] = [];
  if (selectedItem) {
    const isInstalled = selectedItem.status === "installed";
    list.push({
      id: isInstalled ? "store.manage" : "store.primary",
      title: isInstalled ? t("store.action.manage") : primaryActionLabel(selectedItem.status),
      icon: isInstalled ? "settings" : selectedItem.status === "update_available" ? "upgrade" : "install",
      section: "primary",
      shortcut: ["↵"],
      destructive: false,
      disabled: busy,
      onSelect: () => handlePrimaryAction(selectedItem),
    });
    if (onCopyText) {
      list.push({
        id: "store.copyId",
        title: t("store.action.copyId"),
        icon: "copy",
        section: "copy",
        onSelect: () => onCopyText(selectedItem.extension.id, t("store.toast.copiedId")),
      });
      list.push({
        id: "store.copyUrl",
        title: t("store.action.copyUrl"),
        icon: "link",
        section: "copy",
        onSelect: () =>
          onCopyText(selectedItem.extension.archiveUrl, t("store.toast.copiedUrl")),
      });
    }
    if (isInstalled) {
      // Removing an extension sits in the last group only: it is never the
      // default item, carries no shortcut and always asks first.
      list.push({
        id: "store.uninstall",
        title: t("plugins.uninstall"),
        icon: "remove",
        section: "destructive",
        destructive: true,
        disabled: busy || !requestUninstall,
        onSelect: () => requestUninstall?.(selectedItem),
      });
    }
  }
  list.push({
    id: "store.refresh",
    title: t("store.fetchRemote"),
    icon: "refresh",
    section: "page",
    disabled: busy || !registryUrl,
    onSelect: handleRetry,
  });
  if (onOpenSettings) {
    list.push({
      id: "store.settings",
      title: t("store.openSettings"),
      icon: "settings",
      section: "app",
      onSelect: onOpenSettings,
    });
  }
  return sortActionsBySection(list);
}

/**
 * The extension that may still be removed right now.
 *
 * The confirmation may be answered seconds after it was shown, and the list
 * behind it may have changed in between: the extension has to be in the
 * current rows, still installed and still the same id. Anything else means
 * nothing is removed.
 */
export function storeUninstallTarget(
  items: readonly StoreExtensionView[],
  extensionId: string,
): StoreExtensionView | null {
  if (!extensionId) return null;
  return items.find(
    (entry) => entry.extension.id === extensionId && entry.status === "installed",
  ) ?? null;
}

interface Props {
  /** Optional preloaded registry JSON for offline/test use. */
  initialRegistryJson?: string;
  /** Optional initial error message for offline/test verification. */
  initialError?: string | null;
  /** True when rendered directly inside the main launcher panel. */
  embedded?: boolean;
  /** Optional external query controlled by the main launcher search bar. */
  query?: string;
  /** Optional external category filter controlled by the launcher `⌘P` menu. */
  category?: StoreCategoryValue;
  /** Controlled selection index when embedded in the main launcher panel. */
  selectedIndex?: number;
  onSelect?: (index: number) => void;
  onBack?: () => void;
  onChanged?: () => void;
  onOpenSettings?: () => void;
  /** Takes the shared confirmation dialog (the panel provides one). */
  onRequestConfirm?: (options: {
    title: string;
    message: string;
    primaryTitle?: string;
    destructive?: boolean;
    onConfirm: () => void;
  }) => void;
  /** Opens the management page of an installed extension. */
  onManageInstalled?: (extensionId: string) => void;
  onCopyText?: (text: string, message: string) => void;
  onEmbeddedStateChange?: (state: StoreEmbeddedState) => void;
  notify?: (message: string, style?: ToastStyle) => void;
}

const PAGE_SIZE = 20;

export function ExtensionStoreView({
  initialRegistryJson = "",
  initialError = null,
  embedded = false,
  query: externalQuery,
  category: externalCategory,
  selectedIndex: externalSelectedIndex,
  onSelect,
  onBack,
  onChanged,
  onOpenSettings,
  onRequestConfirm,
  onManageInstalled,
  onCopyText,
  onEmbeddedStateChange,
  notify,
}: Props) {
  const { t } = useI18n();
  const statusLabel = useMemo<Record<StoreExtensionView["status"], string>>(
    () => ({
      not_installed: t("store.status.notInstalled"),
      installed: t("store.status.installed"),
      update_available: t("store.status.updateAvailable"),
    }),
    [t],
  );
  const [config, setConfig] = useState<StoreConfig | null>(null);
  const [registryUrl, setRegistryUrl] = useState("");
  const [registryJson, setRegistryJson] = useState(initialRegistryJson);
  const [localQuery, setLocalQuery] = useState("");
  const query = externalQuery ?? localQuery;
  const [localCategory, setLocalCategory] = useState<StoreCategoryValue>("");
  const category = externalCategory ?? localCategory;
  const [platform, setPlatform] = useState("");
  const [items, setItems] = useState<StoreExtensionView[]>([]);
  const [visibleCount, setVisibleCount] = useState(PAGE_SIZE);
  const [localSelectedIndex, setLocalSelectedIndex] = useState(0);
  const selectedIndex = externalSelectedIndex ?? localSelectedIndex;
  const selectIndex = useCallback(
    (idx: number) => {
      if (onSelect) {
        onSelect(idx);
      } else {
        setLocalSelectedIndex(idx);
      }
    },
    [onSelect],
  );
  const [error, setError] = useState<string | null>(initialError);
  const [busy, setBusy] = useState(false);
  const autoFetched = useRef(false);
  // The confirmation is answered later than it is asked, so it reads the
  // list of that moment from a ref instead of a closure over old rows.
  const itemsRef = useRef(items);
  itemsRef.current = items;
  const uninstallInFlight = useRef<Set<string>>(new Set());
  const [localConfirm, setLocalConfirm] = useState<{
    title: string;
    message: string;
    primaryTitle?: string;
    destructive?: boolean;
    onConfirm: () => void;
  } | null>(null);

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
        const text = await storeFetchRegistry(trimmed);
        setRegistryJson(text);
        notify?.(t("store.toast.fetched"), "success");
      } catch (err) {
        setError(errorMessage(err));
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
      selectIndex(0);
    } catch (err) {
      setItems([]);
      setError(errorMessage(err));
    } finally {
      setBusy(false);
    }
  }, [category, platform, query, registryJson, selectIndex]);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  const visibleItems = useMemo(() => items.slice(0, visibleCount), [items, visibleCount]);
  const clampedIndex =
    visibleItems.length > 0 ? Math.min(Math.max(selectedIndex, 0), visibleItems.length - 1) : 0;
  const selectedItem = visibleItems[clampedIndex] ?? null;

  const loadMore = useCallback(() => {
    setVisibleCount((current) =>
      current < items.length ? Math.min(current + PAGE_SIZE, items.length) : current,
    );
  }, [items.length]);

  /**
   * Removes an extension that was confirmed by the user.
   *
   * Runs at most once per id while a removal is on its way (holding Enter or
   * clicking twice must not send a second request), and checks the current
   * rows first: if the extension vanished or is no longer installed, nothing
   * is called.
   */
  const runUninstall = useCallback(
    async (id: string) => {
      if (uninstallInFlight.current.has(id)) return;
      if (!storeUninstallTarget(itemsRef.current, id)) {
        notify?.(t("store.toast.uninstallStale"), "error");
        return;
      }
      uninstallInFlight.current.add(id);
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
        uninstallInFlight.current.delete(id);
        setBusy(false);
      }
    },
    [notify, onChanged, refresh, t],
  );

  const requestUninstall = useCallback(
    (entry: StoreExtensionView) => {
      if (busy) return;
      const id = entry.extension.id;
      const name = entry.extension.name;
      const options = {
        title: t("store.uninstallConfirmTitle"),
        message: t("store.uninstallConfirm", { name }),
        primaryTitle: t("plugins.uninstall"),
        destructive: true,
        onConfirm: () => {
          void runUninstall(id);
        },
      };
      if (onRequestConfirm) {
        onRequestConfirm(options);
      } else {
        setLocalConfirm({
          title: options.title,
          message: options.message,
          primaryTitle: options.primaryTitle,
          destructive: options.destructive,
          onConfirm: options.onConfirm,
        });
      }
    },
    [busy, onRequestConfirm, runUninstall, t],
  );

  const handleInstall = useCallback(
    async (entry: StoreExtensionView, grantPermissions: string[] = []) => {
      setBusy(true);
      setError(null);
      try {
        const id = await storeInstallRemote(
          entry.extension.archiveUrl,
          entry.extension.sha256,
          entry.extension.sizeBytes,
        );
        // Newly declared permissions were shown in the update confirmation.
        // Only those are granted here; permissions revoked earlier stay denied.
        for (const permission of grantPermissions) {
          await pluginSetPermission(id, permission, true);
        }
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

  const requestInstall = useCallback(
    (entry: StoreExtensionView) => {
      if (busy) return;
      const isUpdate = entry.status === "update_available";
      const permissions = formatPermissionSummary(t, entry.extension);
      const update = isUpdate
        ? extensionUpdateConfirmation(
            t,
            entry.extension.name,
            {
              permissions: entry.installedPermissions ?? undefined,
              network: entry.installedNetwork ?? undefined,
            },
            entry.extension,
          )
        : null;
      const options = {
        title:
          update?.title ?? t("store.installConfirmTitle", { name: entry.extension.name }),
        message:
          update?.message ?? t("store.installConfirmBody", { permissions }),
        primaryTitle: update?.primaryTitle ?? t("store.install"),
        destructive: false,
        onConfirm: () => {
          void handleInstall(entry, update?.grantPermissions ?? []);
        },
      };
      if (onRequestConfirm) {
        onRequestConfirm(options);
      } else {
        setLocalConfirm({
          title: options.title,
          message: options.message,
          primaryTitle: options.primaryTitle,
          destructive: options.destructive,
          onConfirm: options.onConfirm,
        });
      }
    },
    [busy, handleInstall, onRequestConfirm, t],
  );

  const handlePrimaryAction = useCallback(
    (entry: StoreExtensionView) => {
      if (busy) return;
      if (entry.status === "installed") {
        // Installed extensions lead to their management page, never to a
        // removal: uninstalling is an explicit, confirmed choice.
        onManageInstalled?.(entry.extension.id);
      } else {
        requestInstall(entry);
      }
    },
    [busy, onManageInstalled, requestInstall],
  );

  const primaryActionLabel = useCallback(
    (status: StoreExtensionView["status"]) => {
      if (status === "installed") return t("plugins.uninstall");
      if (status === "update_available") return t("store.update");
      return t("store.install");
    },
    [t],
  );

  const handleRetry = useCallback(() => {
    if (busy || !registryUrl) return;
    void fetchRemote(registryUrl);
  }, [busy, fetchRemote, registryUrl]);

  const embeddedActions = useMemo<ActionItem[]>(() => {
    return storeActionPlan({
      busy, embedded, handlePrimaryAction, handleRetry, onCopyText, onOpenSettings,
      primaryActionLabel, registryUrl, requestUninstall, selectedItem, t,
    });
  }, [
    busy,
    embedded,
    handlePrimaryAction,
    handleRetry,
    onCopyText,
    onOpenSettings,
    primaryActionLabel,
    registryUrl,
    requestUninstall,
    selectedItem,
    t,
  ]);

  useEffect(() => {
    if (!embedded || !onEmbeddedStateChange) return;
    const runPrimary =
      selectedItem && !busy
        ? () => handlePrimaryAction(selectedItem)
        : error && !busy && registryUrl
          ? handleRetry
          : null;
    const primaryLabel = selectedItem
      ? selectedItem.status === "installed"
        ? t("store.action.manage")
        : primaryActionLabel(selectedItem.status)
      : error
        ? t("store.retry")
        : undefined;
    onEmbeddedStateChange({
      count: visibleItems.length,
      title: selectedItem?.extension.name ?? t("store.aria"),
      primaryLabel,
      actions: embeddedActions,
      runPrimary,
    });
  }, [
    busy,
    embedded,
    embeddedActions,
    error,
    handlePrimaryAction,
    handleRetry,
    onEmbeddedStateChange,
    primaryActionLabel,
    registryUrl,
    selectedItem,
    t,
    visibleItems.length,
  ]);

  const handleKeyDown = useCallback(
    (event: React.KeyboardEvent) => {
      if (embedded) return;
      if (event.key === "Escape" && onBack) {
        event.preventDefault();
        event.stopPropagation?.();
        onBack();
        return;
      }
      if (event.key === "ArrowDown") {
        event.preventDefault();
        selectIndex(Math.min(clampedIndex + 1, Math.max(visibleItems.length - 1, 0)));
      } else if (event.key === "ArrowUp") {
        event.preventDefault();
        selectIndex(Math.max(clampedIndex - 1, 0));
      } else if (event.key === "Enter" && selectedItem) {
        event.preventDefault();
        handlePrimaryAction(selectedItem);
      }
    },
    [
      clampedIndex,
      embedded,
      handlePrimaryAction,
      onBack,
      selectIndex,
      selectedItem,
      visibleItems.length,
    ],
  );

  const statusChipClass = (status: StoreExtensionView["status"]) => {
    if (status === "installed") {
      return "rounded-full bg-success/15 px-2 py-0.5 text-[11px] font-medium text-success";
    }
    if (status === "update_available") {
      return "rounded-full bg-primary/15 px-2 py-0.5 text-[11px] font-medium text-primary";
    }
    return "rounded-full bg-foreground/[0.07] px-2 py-0.5 text-[11px] text-muted-foreground dark:bg-white/[0.10]";
  };

  const errorBanner = error ? (
    <InlineError
      className={embedded ? "mb-2" : undefined}
      message={error}
      action={
        <button
          type="button"
          className="inline-flex shrink-0 cursor-pointer items-center gap-1 rounded-[6px] bg-destructive/15 px-2 py-1 text-[11.5px] font-medium text-destructive transition-colors hover:bg-destructive/20 disabled:opacity-50"
          onClick={handleRetry}
          disabled={busy || !registryUrl}
        >
          <RefreshCw size={12} aria-hidden="true" />
          {t("store.retry")}
        </button>
      }
    />
  ) : null;

  const fallbackConfirm = localConfirm ? (
    <ConfirmDialog
      request={{
        sessionId: "store",
        callId: 1,
        title: localConfirm.title,
        message: localConfirm.message,
        primaryTitle: localConfirm.primaryTitle ?? t("common.confirm"),
        primaryStyle: localConfirm.destructive ? "destructive" : "default",
        dismissTitle: t("common.cancel"),
      }}
      onReply={(confirmed) => {
        const current = localConfirm;
        setLocalConfirm(null);
        if (confirmed && current) current.onConfirm();
      }}
    />
  ) : null;

  if (embedded) {
    return (
      <>
      <section className="flex flex-1 flex-col" aria-label={t("store.aria")}>
        {visibleItems.length > 0 ? errorBanner : null}

        <div
          className="flex flex-1 flex-col gap-px"
          role="listbox"
          aria-label={t("store.listAria")}
        >
          {busy && visibleItems.length === 0 ? (
            <LoadingState label={t("store.loading")} />
          ) : error && visibleItems.length === 0 ? (
            <div className="flex min-h-[260px] flex-1 flex-col items-center justify-center gap-2.5 px-6 py-10 text-center">
              <span
                className="inline-flex size-10 items-center justify-center rounded-full bg-destructive/12 text-destructive"
                aria-hidden="true"
              >
                <AlertCircle size={20} strokeWidth={1.8} />
              </span>
              <div className="text-[14px] font-medium text-foreground" role="alert">
                {error}
              </div>
              <p className="max-w-[360px] text-[12px] leading-relaxed text-faint-foreground">
                {t("store.error.hint")}
              </p>
              <div className="mt-1 flex items-center gap-2">
                <button
                  type="button"
                  className="inline-flex h-[30px] cursor-pointer items-center gap-1.5 rounded-[7px] bg-primary px-3 text-[12.5px] font-medium text-primary-foreground transition-opacity hover:opacity-90 disabled:cursor-default disabled:opacity-50"
                  onClick={handleRetry}
                  disabled={busy || !registryUrl}
                >
                  <RefreshCw size={13} aria-hidden="true" />
                  {t("store.retry")}
                </button>
                {onOpenSettings ? (
                  <button
                    type="button"
                    className="inline-flex h-[30px] cursor-pointer items-center gap-1.5 rounded-[7px] bg-foreground/[0.07] px-3 text-[12.5px] font-medium text-foreground transition-colors hover:bg-foreground/[0.11] dark:bg-white/[0.10] dark:hover:bg-white/[0.15]"
                    onClick={onOpenSettings}
                  >
                    <Settings size={13} aria-hidden="true" />
                    {t("store.openSettings")}
                  </button>
                ) : null}
              </div>
            </div>
          ) : visibleItems.length === 0 ? (
            <EmptyState artwork="store" title={t("store.empty")} />
          ) : (
            <>
              {visibleItems.map((entry, idx) => {
                const { extension, status, installedVersion } = entry;
                const active = idx === clampedIndex;
                return (
                  <div
                    key={extension.id}
                    role="option"
                    aria-selected={active}
                    data-index={idx}
                    className={
                      active
                        ? "flex cursor-pointer items-center gap-3 rounded-[9px] bg-accent px-2.5 py-2 transition-colors"
                        : "flex cursor-pointer items-center gap-3 rounded-[9px] px-2.5 py-2 transition-colors hover:bg-elevated/60"
                    }
                    onMouseEnter={() => selectIndex(idx)}
                    onClick={() => handlePrimaryAction(entry)}
                  >
                    <span
                      className="flex size-8 shrink-0 items-center justify-center"
                      aria-hidden="true"
                    >
                      <Artwork name="plugins" size={26} />
                    </span>
                    <div className="min-w-0 flex-1">
                      <div className="flex items-baseline gap-2">
                        <span className="truncate text-[13px] font-medium text-foreground">
                          {extension.name}
                        </span>
                        <span className="shrink-0 text-[11px] tabular-nums text-faint-foreground">
                          v{extension.version}
                        </span>
                      </div>
                      <p className="m-0 truncate text-[12px] text-muted-foreground">
                        {extension.description}
                      </p>
                    </div>
                    <div className="flex shrink-0 flex-col items-end gap-0.5">
                      <span className={statusChipClass(status)}>{statusLabel[status]}</span>
                      <span className="text-[11px] text-faint-foreground">
                        {installedVersion
                          ? t("store.localVersion", { version: installedVersion })
                          : extension.author}
                      </span>
                    </div>
                  </div>
                );
              })}

              {visibleCount < items.length ? (
                <button
                  type="button"
                  className="mt-1.5 self-center rounded-[7px] px-3 py-1.5 text-[12px] text-muted-foreground transition-colors hover:bg-elevated/70 hover:text-foreground"
                  onClick={loadMore}
                >
                  {t("store.loadMore", { visible: visibleCount, total: items.length })}
                </button>
              ) : null}
            </>
          )}
        </div>
      </section>
      {fallbackConfirm}
      </>
    );
  }

  return (
    <>
    <section
      className="flex flex-col gap-3"
      aria-label={t("store.aria")}
      onKeyDown={handleKeyDown}
    >
      <div className="flex flex-wrap items-center gap-2">
        <div className="flex h-[32px] min-w-[180px] flex-1 items-center gap-2 rounded-[8px] bg-sunken px-2.5 text-faint-foreground focus-within:ring-2 focus-within:ring-primary/40">
          <Search size={14} className="shrink-0" aria-hidden="true" />
          <input
            className="min-w-0 flex-1 border-0 bg-transparent text-[13px] text-foreground caret-primary outline-none placeholder:text-faint-foreground"
            aria-label={t("store.searchAria")}
            value={localQuery}
            onChange={(event) => setLocalQuery(event.target.value)}
            placeholder={t("store.searchPlaceholder")}
          />
        </div>
        <span className="relative inline-flex items-center">
          <select
            className="h-[32px] cursor-pointer appearance-none rounded-[8px] border-0 bg-sunken px-2.5 pr-7 text-[12.5px] text-foreground outline-none hover:bg-border/60 focus-visible:ring-2 focus-visible:ring-primary/40"
            aria-label={t("store.categoryAria")}
            value={category}
            onChange={(event) => setLocalCategory(event.target.value as StoreCategoryValue)}
          >
            {STORE_CATEGORY_OPTIONS.map((option) => (
              <option key={option.value || "all"} value={option.value}>
                {t(option.labelKey)}
              </option>
            ))}
          </select>
          <ChevronDown
            size={13}
            className="pointer-events-none absolute right-2 text-faint-foreground"
            aria-hidden="true"
          />
        </span>
        <span className="relative inline-flex items-center">
          <select
            className="h-[32px] cursor-pointer appearance-none rounded-[8px] border-0 bg-sunken px-2.5 pr-7 text-[12.5px] text-foreground outline-none hover:bg-border/60 focus-visible:ring-2 focus-visible:ring-primary/40"
            aria-label={t("store.platformAria")}
            value={platform}
            onChange={(event) => setPlatform(event.target.value)}
          >
            <option value="">{t("store.allPlatforms")}</option>
            <option value="macos">macOS</option>
            <option value="windows">Windows</option>
          </select>
          <ChevronDown
            size={13}
            className="pointer-events-none absolute right-2 text-faint-foreground"
            aria-hidden="true"
          />
        </span>
      </div>

      <div className="flex flex-col gap-2 rounded-[10px] border border-border/80 bg-elevated p-3">
        <div className="flex items-center gap-2">
          <input
            className="min-w-0 flex-1 rounded-md border border-border bg-background px-2.5 py-1.5 text-[12px] text-foreground outline-none focus:border-primary/50"
            aria-label={t("store.indexUrlAria")}
            value={registryUrl}
            onChange={(event) => setRegistryUrl(event.target.value)}
            placeholder="https://raw.githubusercontent.com/tianwening/flickdash-extensions/main/dist/registry.json"
          />
          <button
            type="button"
            className="inline-flex h-[30px] shrink-0 cursor-pointer items-center justify-center gap-1.5 whitespace-nowrap rounded-[6px] border-0 bg-sunken px-3 text-[12.5px] text-foreground transition-colors hover:not-disabled:bg-border disabled:cursor-default disabled:opacity-50"
            onClick={() => void fetchRemote(registryUrl)}
            disabled={busy}
          >
            <RefreshCw size={12} aria-hidden="true" />
            {t("store.fetchRemote")}
          </button>
        </div>
        {config ? (
          <p className="m-0 text-[11.5px] text-faint-foreground">
            {t("store.allowlist", { hosts: config.allowedHosts.join(" / ") })}
          </p>
        ) : null}
        <textarea
          className="min-w-0 rounded-md border border-border bg-background px-2.5 py-1.5 font-mono text-[11px] text-foreground outline-none focus:border-primary/50"
          aria-label={t("store.indexJsonAria")}
          rows={2}
          value={registryJson}
          onChange={(event) => setRegistryJson(event.target.value)}
          placeholder={t("store.indexJsonPlaceholder")}
        />
      </div>

      {errorBanner}

      <div
        className="flex flex-col gap-px rounded-[10px] border border-border/80 bg-elevated p-1.5"
        role="listbox"
        aria-label={t("store.listAria")}
      >
        {busy && visibleItems.length === 0 ? (
          <LoadingState label={t("store.loading")} />
        ) : visibleItems.length === 0 ? (
          <EmptyState artwork="store" title={t("store.empty")} />
        ) : (
          <>
            {visibleItems.map((entry, idx) => {
              const { extension, status, installedVersion } = entry;
              const active = idx === clampedIndex;
              return (
                <div
                  key={extension.id}
                  role="option"
                  aria-selected={active}
                  data-index={idx}
                  className={
                    active
                      ? "flex cursor-pointer items-center gap-3 rounded-[8px] bg-accent px-2.5 py-2 transition-colors"
                      : "flex cursor-pointer items-center gap-3 rounded-[8px] px-2.5 py-2 transition-colors hover:bg-sunken/60"
                  }
                  onMouseEnter={() => selectIndex(idx)}
                  onClick={() => handlePrimaryAction(entry)}
                >
                  <span
                    className="flex size-8 shrink-0 items-center justify-center"
                    aria-hidden="true"
                  >
                    <Artwork name="plugins" size={26} />
                  </span>
                  <div className="min-w-0 flex-1">
                    <div className="flex items-baseline gap-2">
                      <strong className="truncate text-[13px] font-medium text-foreground">
                        {extension.name}
                      </strong>
                      <span className="shrink-0 text-[11px] tabular-nums text-faint-foreground">
                        v{extension.version}
                      </span>
                    </div>
                    <p className="m-0 truncate text-[12px] text-muted-foreground">
                      {extension.description}
                    </p>
                  </div>
                  <div className="flex shrink-0 items-center gap-2">
                    <div className="flex flex-col items-end gap-0.5">
                      <span className={statusChipClass(status)}>{statusLabel[status]}</span>
                      <span className="text-[11px] text-faint-foreground">
                        {installedVersion
                          ? t("store.localVersion", { version: installedVersion })
                          : extension.author}
                      </span>
                    </div>
                    <button
                      type="button"
                      className={
                        status === "installed"
                          ? "inline-flex h-[26px] shrink-0 cursor-pointer items-center rounded-[6px] bg-sunken px-2.5 text-[12px] text-destructive transition-colors hover:not-disabled:bg-border disabled:opacity-50"
                          : "inline-flex h-[26px] shrink-0 cursor-pointer items-center rounded-[6px] bg-primary px-2.5 text-[12px] font-medium text-primary-foreground transition-opacity hover:not-disabled:opacity-90 disabled:opacity-50"
                      }
                      disabled={busy}
                      onClick={(event) => {
                        event.stopPropagation();
                        handlePrimaryAction(entry);
                      }}
                    >
                      {status === "installed"
                        ? t("store.action.manage")
                        : primaryActionLabel(status)}
                    </button>
                  </div>
                </div>
              );
            })}

            {visibleCount < items.length ? (
              <button
                type="button"
                className="mt-1 self-center rounded-[6px] px-3 py-1.5 text-[12px] text-muted-foreground transition-colors hover:bg-sunken hover:text-foreground"
                onClick={loadMore}
              >
                {t("store.loadMore", { visible: visibleCount, total: items.length })}
              </button>
            ) : null}
          </>
        )}
      </div>
    </section>
    {fallbackConfirm}
    </>
  );
}
