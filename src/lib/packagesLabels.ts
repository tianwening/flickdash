import { t } from "../i18n/i18n";
import type { MessageKey } from "../locales/index.ts";

/** The name of every package manager, in the dictionary. */
const PROVIDER_LABEL: Record<string, MessageKey> = {
  brew: "packages.provider.brew",
  winget: "packages.provider.winget",
  scoop: "packages.provider.scoop",
  choco: "packages.provider.choco",
};

/** The kind of a package, in the dictionary. */
const KIND_LABEL: Record<string, MessageKey> = {
  formula: "packages.kind.formula",
  cask: "packages.kind.cask",
  program: "packages.kind.program",
};

/** The name of a package manager, or the id when it has no name yet. */
export function providerLabel(provider: string): string {
  const key = PROVIDER_LABEL[provider];
  return key ? t(key) : provider;
}

/** The kind of a package, or the id when it has no name yet. */
export function kindLabel(kind: string): string {
  const key = KIND_LABEL[kind];
  return key ? t(key) : kind;
}

/** A size in bytes, the way a person reads it. */
export function formatBytes(bytes: number): string {
  if (bytes <= 0) return "0 MB";
  if (bytes >= 1024 * 1024 * 1024) {
    return `${(bytes / (1024 * 1024 * 1024)).toFixed(1)} GB`;
  }
  return `${Math.max(1, Math.round(bytes / (1024 * 1024)))} MB`;
}
