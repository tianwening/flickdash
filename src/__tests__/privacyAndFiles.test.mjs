import assert from "node:assert/strict";
import test from "node:test";

import {
  USER_EXCLUSION_RULE,
  addAuthorizedRoot,
  addExcludedApp,
  clampRetention,
  configFromSnapshot,
  excludedAppsOf,
  isStoredOutcome,
  normalizeAuthorizedRoot,
  normalizeExcludedApp,
  policyFromConfig,
  privacyWriteQueue,
} from "../settings/privacyPolicy.ts";

test("excluded app normalization trims, lowercases, and deduplicates", () => {
  assert.equal(normalizeExcludedApp("  1Password  "), "1password");
  assert.equal(normalizeExcludedApp("   "), null);
  assert.equal(normalizeExcludedApp("a".repeat(129)), null);

  const base = ["1password"];
  assert.deepEqual(addExcludedApp(base, "1PASSWORD"), base);
  assert.deepEqual(addExcludedApp(base, " Bitwarden "), ["1password", "bitwarden"]);
});

test("authorized root rejects empty and parent traversal paths", () => {
  assert.equal(normalizeAuthorizedRoot(""), null);
  assert.equal(normalizeAuthorizedRoot("/safe/../escape"), null);
  assert.equal(normalizeAuthorizedRoot(" /virtual/docs "), "/virtual/docs");

  const base = ["/virtual/docs"];
  assert.deepEqual(addAuthorizedRoot(base, "/virtual/docs"), base);
  assert.deepEqual(addAuthorizedRoot(base, "/virtual/notes"), [
    "/virtual/docs",
    "/virtual/notes",
  ]);
});

test("retention clamps negative and oversized values", () => {
  assert.deepEqual(clampRetention(-5, 0), { maxAgeSeconds: 0, maxItems: 1 });
  assert.deepEqual(clampRetention(3600.9, 9999), { maxAgeSeconds: 3600, maxItems: 200 });
  assert.deepEqual(clampRetention(Number.NaN, Number.POSITIVE_INFINITY), {
    maxAgeSeconds: 0,
    maxItems: 200,
  });
});

const basePolicy = {
  enabled: false,
  rules: [
    {
      id: "default-secret-managers",
      action: "exclude",
      priority: 100,
      patterns: [{ Contains: "1password" }],
    },
  ],
  retention: { max_items: 200, max_age_seconds: 0 },
};

test("the excluded applications are read out of the policy", () => {
  assert.deepEqual(excludedAppsOf(basePolicy), ["1password"]);
  assert.deepEqual(
    excludedAppsOf({
      ...basePolicy,
      rules: [
        ...basePolicy.rules,
        {
          id: USER_EXCLUSION_RULE,
          action: "exclude",
          priority: 100,
          patterns: [{ Contains: "Bitwarden" }, { Contains: "bitwarden" }],
        },
      ],
    }),
    ["1password", "bitwarden"],
  );
});

test("the page model is built from what the backend reports", () => {
  const config = configFromSnapshot(
    { policy: basePolicy, paused: true },
    ["/virtual/docs"],
  );
  assert.equal(config.enabled, false);
  assert.equal(config.paused, true);
  assert.deepEqual(config.excludedApps, ["1password"]);
  assert.deepEqual(config.authorizedRoots, ["/virtual/docs"]);
  assert.equal(config.maxItems, 200);
  assert.equal(config.maxAgeSeconds, 0);
});

test("a missing snapshot falls back to the safe defaults", () => {
  const config = configFromSnapshot(null, ["/virtual/docs"]);
  assert.equal(config.enabled, false);
  assert.equal(config.paused, false);
  assert.deepEqual(config.authorizedRoots, ["/virtual/docs"]);
  assert.ok(config.excludedApps.includes("1password"));
});

test("default exclusions cannot become removable user rules after saving", () => {
  const config = configFromSnapshot({ policy: basePolicy, paused: false });
  assert.deepEqual(config.protectedApps, ["1password"]);
  assert.deepEqual(policyFromConfig(config, basePolicy).rules, basePolicy.rules);
});

test("privacy writes wait for previous saves and recover from a rejected change", async () => {
  const enqueue = privacyWriteQueue();
  const writes = [];
  let resume;
  const slow = new Promise((resolve) => { resume = resolve; });
  const first = enqueue(async () => { await slow; writes.push("enable"); });
  const second = enqueue(async () => { throw new Error("failed"); });
  const final = enqueue(async () => { writes.push("disable"); });
  await Promise.resolve();
  assert.deepEqual(writes, []);
  resume();
  await first;
  await assert.rejects(second);
  await final;
  assert.deepEqual(writes, ["enable", "disable"]);
});

test("the policy keeps the rules of the application and replaces only the user's own", () => {
  const config = configFromSnapshot({ policy: basePolicy, paused: false }, []);
  config.excludedApps = ["bitwarden"];
  config.enabled = true;
  config.maxAgeSeconds = 3600;
  config.maxItems = 50;

  const policy = policyFromConfig(config, basePolicy);
  assert.equal(policy.enabled, true);
  assert.equal(policy.retention.max_age_seconds, 3600);
  assert.equal(policy.retention.max_items, 50);
  assert.equal(policy.rules.length, 2);
  assert.equal(policy.rules[0].id, "default-secret-managers");
  assert.equal(policy.rules[1].id, USER_EXCLUSION_RULE);
  assert.deepEqual(policy.rules[1].patterns, [{ Contains: "bitwarden" }]);
});

test("an empty exclusion list removes the user's rule instead of leaving it empty", () => {
  const config = configFromSnapshot({ policy: basePolicy, paused: false }, []);
  config.excludedApps = [];
  const policy = policyFromConfig(config, basePolicy);
  assert.equal(policy.rules.length, 1);
  assert.equal(policy.rules[0].id, "default-secret-managers");
});

test("the answer of a capture says whether the content was kept", () => {
  assert.equal(isStoredOutcome({ Stored: { stored: true } }), true);
  assert.equal(isStoredOutcome({ Skipped: { decision: "Paused" } }), false);
  assert.equal(isStoredOutcome(null), false);
  assert.equal(isStoredOutcome("Stored"), false);
});
