import { t } from "./i18n.ts";
export interface CommandHotkeyBinding {
  command_id: string;
  shortcut: string;
  enabled: boolean;
  updated_at: number;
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

export function shortcutFromKeyEvent(event: {
  key: string;
  metaKey?: boolean;
  ctrlKey?: boolean;
  altKey?: boolean;
  shiftKey?: boolean;
}): string | null {
  const key = event.key.toLowerCase();
  if (["meta", "control", "alt", "shift", "os"].includes(key)) return null;
  const normalizedKey = key === " " ? "space" : key;
  const parts: string[] = [];
  if (event.metaKey) parts.push("cmd");
  if (event.ctrlKey) parts.push("ctrl");
  if (event.altKey) parts.push("alt");
  if (event.shiftKey) parts.push("shift");
  parts.push(normalizedKey);
  return normalizeShortcut(parts.join("+"));
}
