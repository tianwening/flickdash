import type { MessageKey } from "../locales";
import type { StoreExtensionInfo } from "../ipc";

export type Translate = (
  key: MessageKey,
  vars?: Record<string, string | number>,
) => string;

export const PERMISSION_ORDER = [
  "clipboard.read",
  "clipboard.write",
  "clipboard.paste",
  "selection.read",
  "storage",
  "open",
  "network",
  "secrets",
  "oauth",
  "commands.launch",
  "applications.read",
  "windows",
  "browser.tabs",
] as const;

const PERMISSION_LABELS: Record<string, MessageKey> = {
  "clipboard.read": "permission.clipboard.read",
  "clipboard.write": "permission.clipboard.write",
  "clipboard.paste": "permission.clipboard.paste",
  "selection.read": "permission.selection.read",
  storage: "permission.storage",
  open: "permission.open",
  network: "permission.network",
  secrets: "permission.secrets",
  oauth: "permission.oauth",
  "commands.launch": "permission.commands.launch",
  "applications.read": "permission.applications.read",
  windows: "permission.windows",
  "browser.tabs": "permission.browser.tabs",
};

export function permissionLabel(t: Translate, permission: string): string {
  const key = PERMISSION_LABELS[permission];
  return key ? t(key) : permission;
}

export function formatPermissionSummary(
  t: Translate,
  info: Pick<StoreExtensionInfo, "permissions" | "network">,
): string {
  const permissions = info.permissions;
  if (!Array.isArray(permissions)) return t("store.permissionUndeclared");
  const lines =
    permissions.length === 0
      ? [t("store.permissionNone")]
      : permissions.map((permission) => `${permissionLabel(t, permission)} (${permission})`);
  if (Array.isArray(info.network) && info.network.length > 0) {
    lines.push(t("store.permissionNetwork", { hosts: info.network.join(", ") }));
  }
  return lines.join("\n");
}

export function addedPermissions(
  current: readonly string[] | null | undefined,
  next: readonly string[] | null | undefined,
): string[] | null {
  if (!Array.isArray(next)) return null;
  const existing = new Set(current ?? []);
  return next.filter((permission) => !existing.has(permission));
}

export function addedNetworkHosts(
  current: readonly string[] | null | undefined,
  next: readonly string[] | null | undefined,
): string[] {
  if (!Array.isArray(next)) return [];
  const existing = new Set(current ?? []);
  return next.filter((host) => !existing.has(host));
}

export interface PermissionUpgrade {
  addedPermissions: string[] | null;
  addedHosts: string[];
  message: string;
}

/**
 * Describes how an update changes the permission surface.
 *
 * The store's own confirmation dialog and the extension detail page share
 * this wording, so the user sees the same diff regardless of the entry point.
 */
export function permissionUpgradeNotice(
  t: Translate,
  current: Pick<StoreExtensionInfo, "permissions" | "network">,
  next: Pick<StoreExtensionInfo, "permissions" | "network">,
): PermissionUpgrade {
  const added = addedPermissions(current.permissions, next.permissions);
  const addedHosts = addedNetworkHosts(current.network, next.network);
  const summary = formatPermissionSummary(t, next);
  if (added === null) {
    return { addedPermissions: null, addedHosts, message: t("store.permissionUndeclared") };
  }
  const items = [
    ...added.map((permission) => `${permissionLabel(t, permission)} (${permission})`),
    ...addedHosts,
  ];
  const message =
    items.length > 0
      ? `${t("store.updateNewPermissions", { permissions: items.join("\n") })}\n\n${summary}`
      : t("store.updateNoNewPermissions", { permissions: summary });
  return { addedPermissions: added, addedHosts, message };
}

export interface UpdateConfirmationPlan {
  title: string;
  message: string;
  primaryTitle: string;
  destructive: boolean;
  upgrade: PermissionUpgrade;
  /** Only newly declared permissions are granted; earlier revocations stay revoked. */
  grantPermissions: string[];
}

/**
 * Builds the update confirmation shared by the store list and the extension
 * detail page. Both entry points must show the same diff and grant set.
 */
export function extensionUpdateConfirmation(
  t: Translate,
  name: string,
  current: Pick<StoreExtensionInfo, "permissions" | "network">,
  next: Pick<StoreExtensionInfo, "permissions" | "network">,
): UpdateConfirmationPlan {
  const upgrade = permissionUpgradeNotice(t, current, next);
  return {
    title: t("store.updateConfirmTitle", { name }),
    message: t("store.updateConfirmBody", { permissions: upgrade.message }),
    primaryTitle: t("store.update"),
    destructive: false,
    upgrade,
    grantPermissions: upgrade.addedPermissions ?? [],
  };
}
