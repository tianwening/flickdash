import assert from "node:assert/strict";
import test from "node:test";

import { loadLocale, t } from "../i18n/i18n.ts";
import {
  PERMISSION_ORDER,
  addedNetworkHosts,
  addedPermissions,
  extensionUpdateConfirmation,
  formatPermissionSummary,
  permissionLabel,
  permissionUpgradeNotice,
} from "../lib/pluginPermissions.ts";

await loadLocale("zh-CN");
await loadLocale("en-US");

test("every declared permission has a localized label", () => {
  for (const permission of PERMISSION_ORDER) {
    const label = permissionLabel(t, permission);
    assert.notEqual(label, permission, permission);
    assert.ok(label.trim().length > 0);
  }
  assert.equal(permissionLabel(t, "custom.permission"), "custom.permission");
});

test("permission summary distinguishes undeclared, empty and populated manifests", () => {
  assert.equal(formatPermissionSummary(t, {}), t("store.permissionUndeclared"));
  assert.equal(
    formatPermissionSummary(t, { permissions: [], network: [] }),
    t("store.permissionNone"),
  );
  const summary = formatPermissionSummary(t, {
    permissions: ["clipboard.write", "network"],
    network: ["api.example.com", "*.github.com"],
  });
  assert.match(summary, /clipboard\.write/);
  assert.match(summary, /api\.example\.com/);
  assert.match(summary, /\*\.github\.com/);
  assert.ok(summary.includes("\n"));
});

test("update diffs only surface newly requested permissions and hosts", () => {
  assert.equal(addedPermissions(["storage"], undefined), null);
  assert.deepEqual(addedPermissions(["storage"], ["storage", "network"]), ["network"]);
  assert.deepEqual(addedPermissions(null, ["clipboard.write"]), ["clipboard.write"]);
  assert.deepEqual(
    addedNetworkHosts(["api.example.com"], ["api.example.com", "*.github.com"]),
    ["*.github.com"],
  );
  assert.deepEqual(addedNetworkHosts(undefined, ["api.example.com"]), ["api.example.com"]);
  assert.deepEqual(addedNetworkHosts(["api.example.com"], undefined), []);
});

test("upgrade notice explains newly added permissions and hosts", () => {
  const notice = permissionUpgradeNotice(
    t,
    { permissions: ["storage"], network: ["api.example.com"] },
    {
      permissions: ["storage", "network", "clipboard.write"],
      network: ["api.example.com", "*.github.com"],
    },
  );
  assert.deepEqual(notice.addedPermissions, ["network", "clipboard.write"]);
  assert.deepEqual(notice.addedHosts, ["*.github.com"]);
  assert.match(notice.message, /clipboard\.write/);
  assert.match(notice.message, /\*\.github\.com/);

  const unchanged = permissionUpgradeNotice(
    t,
    { permissions: ["storage"], network: [] },
    { permissions: ["storage"], network: [] },
  );
  assert.deepEqual(unchanged.addedPermissions, []);
  assert.deepEqual(unchanged.addedHosts, []);
  assert.ok(unchanged.message.includes(t("store.updateNoNewPermissions", { permissions: "" }).split("\n")[0]));

  const undeclared = permissionUpgradeNotice(
    t,
    { permissions: ["storage"], network: [] },
    { permissions: undefined, network: undefined },
  );
  assert.equal(undeclared.addedPermissions, null);
  assert.equal(undeclared.message, t("store.permissionUndeclared"));
});

test("update confirmation grants only newly declared permissions and hosts", () => {
  const plan = extensionUpdateConfirmation(
    t,
    "Demo Tools",
    { permissions: ["storage", "network"], network: ["api.example.com"] },
    {
      permissions: ["storage", "network", "clipboard.write"],
      network: ["api.example.com", "*.github.com"],
    },
  );
  assert.equal(plan.title, t("store.updateConfirmTitle", { name: "Demo Tools" }));
  assert.equal(plan.primaryTitle, t("store.update"));
  assert.equal(plan.destructive, false);
  assert.deepEqual(plan.grantPermissions, ["clipboard.write"]);
  assert.deepEqual(plan.upgrade.addedHosts, ["*.github.com"]);
  assert.match(plan.message, /clipboard\.write/);
  assert.match(plan.message, /\*\.github\.com/);

  const unchanged = extensionUpdateConfirmation(
    t,
    "Demo Tools",
    { permissions: ["storage", "network"], network: [] },
    { permissions: ["storage", "network"], network: [] },
  );
  assert.deepEqual(unchanged.grantPermissions, []);
  assert.ok(unchanged.message.includes(t("store.updateNoNewPermissions", { permissions: "" }).split("\n")[0]));

  const undeclared = extensionUpdateConfirmation(
    t,
    "Demo Tools",
    { permissions: ["storage"], network: [] },
    { permissions: undefined, network: undefined },
  );
  assert.deepEqual(undeclared.grantPermissions, []);
  assert.equal(undeclared.upgrade.addedPermissions, null);
  assert.equal(undeclared.message, t("store.updateConfirmBody", { permissions: t("store.permissionUndeclared") }));
});
