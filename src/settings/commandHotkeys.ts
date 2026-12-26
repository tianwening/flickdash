import { t, translateText } from "../i18n/i18n.ts";
import type { AliasView, CommandKind, LinkView, SearchResult } from "../types.ts";
export interface CommandHotkeyBinding {
  command_id: string;
  shortcut: string;
  enabled: boolean;
  updated_at: number;
}

export type HotkeyGroupId = "commands" | "applications" | "quicklinks";

export interface UnifiedCommandItem {
  commandId: string;
  title: string;
  subtitle: string | null;
  group: HotkeyGroupId;
  alias: string | null;
  shortcut: string | null;
}

export function classifyCommandGroup(kind: CommandKind | string, commandId: string): HotkeyGroupId {
  if (kind === "app" || commandId.startsWith("app:")) return "applications";
  if (kind === "link" || commandId.startsWith("link:")) return "quicklinks";
  return "commands";
}

export function buildUnifiedCommandGroups(
  items: SearchResult[],
  links: LinkView[],
  aliases: AliasView[],
  bindings: CommandHotkeyBinding[],
): Record<HotkeyGroupId, UnifiedCommandItem[]> {
  const aliasByCommand = new Map<string, string>();
  for (const entry of aliases) {
    if (!entry.missing && !aliasByCommand.has(entry.commandId)) {
      aliasByCommand.set(entry.commandId, entry.alias);
    }
  }

  const shortcutByCommand = new Map<string, string>();
  for (const binding of bindings) {
    if (binding.enabled) {
      shortcutByCommand.set(binding.command_id, binding.shortcut);
    }
  }

  const byId = new Map<string, UnifiedCommandItem>();

  for (const item of items) {
    if (item.kind === "calculator") continue;
    if (byId.has(item.id)) continue;
    byId.set(item.id, {
      commandId: item.id,
      title: item.title,
      subtitle: item.subtitle,
      group: classifyCommandGroup(item.kind, item.id),
      alias: aliasByCommand.get(item.id) ?? null,
      shortcut: shortcutByCommand.get(item.id) ?? null,
    });
  }

  for (const link of links) {
    const commandId = link.id.startsWith("link:") ? link.id : `link:${link.id}`;
    if (byId.has(commandId)) continue;
    byId.set(commandId, {
      commandId,
      title: link.title,
      subtitle: link.target,
      group: "quicklinks",
      alias: aliasByCommand.get(commandId) ?? null,
      shortcut: shortcutByCommand.get(commandId) ?? null,
    });
  }

  for (const binding of bindings) {
    if (byId.has(binding.command_id)) continue;
    byId.set(binding.command_id, {
      commandId: binding.command_id,
      title: binding.command_id,
      subtitle: null,
      group: classifyCommandGroup("", binding.command_id),
      alias: aliasByCommand.get(binding.command_id) ?? null,
      shortcut: binding.enabled ? binding.shortcut : null,
    });
  }

  const groups: Record<HotkeyGroupId, UnifiedCommandItem[]> = {
    commands: [],
    applications: [],
    quicklinks: [],
  };
  for (const item of byId.values()) {
    groups[item.group].push(item);
  }
  return groups;
}

export function filterUnifiedCommands(
  items: UnifiedCommandItem[],
  query: string,
): UnifiedCommandItem[] {
  const trimmed = query.trim().toLowerCase();
  if (!trimmed) return items;
  return items.filter((item) => {
    const haystack = [
      item.title,
      translateText(item.title),
      item.subtitle ?? "",
      item.subtitle ? translateText(item.subtitle) : "",
      item.commandId,
      item.alias ?? "",
    ]
      .join(" ")
      .toLowerCase();
    return haystack.includes(trimmed);
  });
}

const MODIFIER_MAP: Record<string, "cmd" | "ctrl" | "alt" | "shift"> = {
  cmd: "cmd",
  command: "cmd",
  super: "cmd",
  meta: "cmd",
  win: "cmd",
  ctrl: "ctrl",
  control: "ctrl",
  alt: "alt",
  option: "alt",
  opt: "alt",
  shift: "shift",
};

export function normalizeShortcut(spec: string): string | null {
  const trimmed = spec.trim();
  if (!trimmed) return null;
  const mods = { cmd: false, ctrl: false, alt: false, shift: false };
  let key: string | null = null;

  for (const raw of trimmed.split(/[+-]/)) {
    const part = raw.trim().toLowerCase();
    if (!part) continue;
    const mod = MODIFIER_MAP[part];
    if (mod) {
      mods[mod] = true;
      continue;
    }
    if (key !== null) return null;
    if (["space", "enter", "return", "tab", "escape", "esc", "backspace"].includes(part)) {
      key = part === "return" ? "enter" : part === "esc" ? "escape" : part;
    } else if (/^f([1-9]|1[0-2])$/.test(part)) {
      key = part;
    } else if (/^digit[0-9]$/.test(part)) {
      key = part.slice(5);
    } else if (/^[a-z0-9]$/.test(part)) {
      key = part;
    } else {
      return null;
    }
  }

  if (!key || (!mods.cmd && !mods.ctrl && !mods.alt && !mods.shift)) return null;
  const parts: string[] = [];
  if (mods.cmd) parts.push("cmd");
  if (mods.ctrl) parts.push("ctrl");
  if (mods.alt) parts.push("alt");
  if (mods.shift) parts.push("shift");
  parts.push(key);
  return parts.join("+");
}

export function detectHotkeyConflict(
  commandId: string,
  requested: string,
  launcherHotkey: string,
  bindings: CommandHotkeyBinding[],
): string | null {
  const norm = normalizeShortcut(requested);
  if (!norm) return t("hotkey.invalidFormat");
  const mainNorm = normalizeShortcut(launcherHotkey);
  if (mainNorm && mainNorm === norm) {
    return t("hotkey.conflictsWithLauncher", { shortcut: mainNorm });
  }
  for (const binding of bindings) {
    if (!binding.enabled || binding.command_id === commandId) continue;
    if (normalizeShortcut(binding.shortcut) === norm) {
      return t("hotkey.conflictsWithCommand", {
        command: binding.command_id,
        shortcut: norm,
      });
    }
  }
  return null;
}

function keyFromCode(code: string | undefined): string | null {
  if (!code) return null;
  const letter = /^Key([A-Z])$/.exec(code);
  if (letter) return letter[1].toLowerCase();
  const digit = /^Digit([0-9])$/.exec(code);
  if (digit) return digit[1];
  const fnKey = /^F([1-9]|1[0-2])$/.exec(code);
  if (fnKey) return `f${fnKey[1]}`;
  if (code === "Space") return "space";
  if (code === "Enter" || code === "NumpadEnter") return "enter";
  if (code === "Tab") return "tab";
  if (code === "Escape") return "escape";
  if (code === "Backspace") return "backspace";
  return null;
}

export function shortcutFromKeyEvent(event: {
  key: string;
  code?: string;
  metaKey?: boolean;
  ctrlKey?: boolean;
  altKey?: boolean;
  shiftKey?: boolean;
}): string | null {
  const key = event.key.toLowerCase();
  if (["meta", "control", "alt", "shift", "os", "capslock"].includes(key)) return null;
  const fromCode = keyFromCode(event.code);
  const normalizedKey = fromCode ?? (key === " " || key === "\u00a0" ? "space" : key);
  const parts: string[] = [];
  if (event.metaKey) parts.push("cmd");
  if (event.ctrlKey) parts.push("ctrl");
  if (event.altKey) parts.push("alt");
  if (event.shiftKey) parts.push("shift");
  parts.push(normalizedKey);
  return normalizeShortcut(parts.join("+"));
}
