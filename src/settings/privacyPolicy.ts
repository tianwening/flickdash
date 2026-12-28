import type { ClipboardPolicy, ClipboardPrivacySnapshot } from "../types";

/** What the privacy page shows. */
export interface PrivacyPolicyConfig {
  enabled: boolean;
  paused: boolean;
  excludedApps: string[];
  protectedApps?: string[];
  maxAgeSeconds: number;
  maxItems: number;
  authorizedRoots: string[];
}

export const DEFAULT_PRIVACY_POLICY_CONFIG: PrivacyPolicyConfig = {
  enabled: false,
  paused: false,
  excludedApps: ["1password", "bitwarden", "lastpass", "keepass", "dashlane", "keychain"],
  maxAgeSeconds: 24 * 60 * 60,
  maxItems: 200,
  authorizedRoots: [],
};

export function normalizeExcludedApp(raw: string): string | null {
  const trimmed = raw.trim().toLowerCase();
  if (!trimmed || trimmed.length > 128) return null;
  return trimmed;
}

export function addExcludedApp(list: string[], raw: string): string[] {
  const next = normalizeExcludedApp(raw);
  if (!next || list.includes(next)) return list;
  return [...list, next];
}

export function normalizeAuthorizedRoot(raw: string): string | null {
  const trimmed = raw.trim();
  if (!trimmed || trimmed.includes("..")) return null;
  return trimmed;
}

export function addAuthorizedRoot(list: string[], raw: string): string[] {
  const next = normalizeAuthorizedRoot(raw);
  if (!next || list.includes(next)) return list;
  return [...list, next];
}

export function clampRetention(maxAgeSeconds: number, maxItems: number): {
  maxAgeSeconds: number;
  maxItems: number;
} {
  const age = Number.isFinite(maxAgeSeconds) ? Math.max(0, Math.floor(maxAgeSeconds)) : 0;
  const items = Number.isFinite(maxItems) ? Math.min(200, Math.max(1, Math.floor(maxItems))) : 200;
  return { maxAgeSeconds: age, maxItems: items };
}

/**
 * The id of the rule that holds the applications the user excluded.
 *
 * Every other rule comes from the application itself and is kept as it is.
 */
export const USER_EXCLUSION_RULE = "user-exclusions";

/**
 * Whether the privacy engine kept the content.
 *
 * The outcome is tagged: a stored one carries `Stored`, a dropped one
 * carries `Skipped` together with the reason.
 */
export function isStoredOutcome(outcome: unknown): boolean {
  return typeof outcome === "object" && outcome !== null && "Stored" in outcome;
}

/** The applications the user excluded, read out of the policy. */
export function excludedAppsOf(policy: ClipboardPolicy): string[] {
  const names: string[] = [];
  for (const rule of policy.rules ?? []) {
    if (rule.action !== "exclude") continue;
    for (const pattern of rule.patterns ?? []) {
      if (typeof pattern === "object" && pattern !== null && "Contains" in pattern) {
        const value = String(pattern.Contains).trim().toLowerCase();
        if (value && !names.includes(value)) names.push(value);
      }
    }
  }
  return names;
}

/**
 * Builds the page model from what the backend reports.
 *
 * The authorized directories are kept apart: they live in their own
 * whitelist and not in the clipboard policy.
 */
export function configFromSnapshot(
  snapshot: ClipboardPrivacySnapshot | null,
  authorizedRoots: string[] = [],
): PrivacyPolicyConfig {
  if (!snapshot) {
    return { ...DEFAULT_PRIVACY_POLICY_CONFIG, authorizedRoots: [...authorizedRoots] };
  }
  const policy = snapshot.policy;
  const retention = clampRetention(
    Number(policy?.retention?.max_age_seconds ?? 0),
    Number(policy?.retention?.max_items ?? DEFAULT_PRIVACY_POLICY_CONFIG.maxItems),
  );
  return {
    enabled: policy?.enabled === true,
    paused: snapshot.paused === true,
    excludedApps: excludedAppsOf(policy),
    protectedApps: excludedAppsOf({ ...policy, rules: policy.rules.filter((rule) => rule.id !== USER_EXCLUSION_RULE) }),
    maxAgeSeconds: retention.maxAgeSeconds,
    maxItems: retention.maxItems,
    authorizedRoots: [...authorizedRoots],
  };
}

/**
 * Builds the policy the backend stores from the page model.
 *
 * The rules that ship with the application are kept untouched; only the
 * rule that holds the user's own exclusions is replaced. An allow rule is
 * never written: a policy with one turns into an allow list, and that is
 * not something a list of exclusions may cause by accident.
 */
export function policyFromConfig(
  config: PrivacyPolicyConfig,
  base: ClipboardPolicy | null,
): ClipboardPolicy {
  const retention = clampRetention(config.maxAgeSeconds, config.maxItems);
  const kept = (base?.rules ?? []).filter((rule) => rule.id !== USER_EXCLUSION_RULE);
  const rules = [...kept];
  const protectedApps = base ? excludedAppsOf({ ...base, rules: kept }) : [];
  const userApps = config.excludedApps.filter((name) => !protectedApps.includes(name));
  if (userApps.length > 0) {
    rules.push({
      id: USER_EXCLUSION_RULE,
      action: "exclude",
      priority: 100,
      patterns: userApps.map((name) => ({ Contains: name })),
    });
  }
  return {
    enabled: config.enabled,
    rules,
    retention: {
      max_items: retention.maxItems,
      max_age_seconds: retention.maxAgeSeconds,
    },
  };
}

/** Keep rapid changes in input order even when a previous save failed. */
export function privacyWriteQueue() {
  let tail = Promise.resolve();
  return <T>(write: () => Promise<T>) => {
    const result = tail.then(write);
    tail = result.then(() => undefined, () => undefined);
    return result;
  };
}
