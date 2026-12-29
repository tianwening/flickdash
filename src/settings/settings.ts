import { t } from "../i18n/i18n.ts";
import type { Sensitivity } from "../types";

export const SENSITIVITY_SETTING = "search.sensitivity";
export const ESCAPE_BEHAVIOR_SETTING = "search.escape_behavior";
export const HOTKEY_SETTING = "hotkey";
export const THEME_SETTING = "appearance";
export const HISTORY_SETTING = "history.enabled";
/** The package manager the packages page is locked to, `auto` or an id. */
export const PACKAGES_PROVIDER_SETTING = "packages.provider";
export const MATERIAL_SETTING = "appearance.material";
export const HIGH_REFRESH_SETTING = "appearance.high_refresh";
export const DEFAULT_HIGH_REFRESH = false;
export const LOCALE_SETTING = "appearance.locale";
/** The directories the file index is allowed to look at. */
export const AUTHORIZED_ROOTS_SETTING = "files.authorized_roots";
export const WINDOW_GAP_SETTING = "window.gap";
export const EMOJI_SKIN_TONE_SETTING = "emoji.skin_tone";
export const EMOJI_PRIMARY_ACTION_SETTING = "emoji.primary_action";
export const EMOJI_PINNED_SETTING = "emoji.pinned";
export const EMOJI_RECENT_SETTING = "emoji.recent";

export type Theme = "auto" | "light" | "dark";

export type EscapeBehavior = "clear-or-back" | "navigate-back" | "close-window";

export const DEFAULT_ESCAPE_BEHAVIOR: EscapeBehavior = "clear-or-back";

export function parseEscapeBehavior(value: string | null | undefined): EscapeBehavior {
  if (value === "navigate-back" || value === "close-window" || value === "clear-or-back") {
    return value;
  }
  return DEFAULT_ESCAPE_BEHAVIOR;
}

export type WindowGap = "0" | "4" | "8" | "12" | "16";

export const WINDOW_GAP_OPTIONS: readonly WindowGap[] = ["0", "4", "8", "12", "16"];

export const DEFAULT_WINDOW_GAP: WindowGap = "0";

export function parseWindowGap(value: string | null | undefined): WindowGap {
  if (value === "4" || value === "8" || value === "12" || value === "16" || value === "0") {
    return value;
  }
  return DEFAULT_WINDOW_GAP;
}

export type EmojiSkinToneSetting =
  | "default"
  | "light"
  | "medium-light"
  | "medium"
  | "medium-dark"
  | "dark";

export const DEFAULT_EMOJI_SKIN_TONE: EmojiSkinToneSetting = "default";

export function parseEmojiSkinTone(value: string | null | undefined): EmojiSkinToneSetting {
  if (
    value === "light" ||
    value === "medium-light" ||
    value === "medium" ||
    value === "medium-dark" ||
    value === "dark" ||
    value === "default"
  ) {
    return value;
  }
  return DEFAULT_EMOJI_SKIN_TONE;
}

export type EmojiPrimaryActionSetting = "paste" | "copy";

export const DEFAULT_EMOJI_PRIMARY_ACTION: EmojiPrimaryActionSetting = "paste";

export function parseEmojiPrimaryAction(
  value: string | null | undefined,
): EmojiPrimaryActionSetting {
  if (value === "copy" || value === "paste") return value;
  return DEFAULT_EMOJI_PRIMARY_ACTION;
}

export function parseEmojiList(value: string | null | undefined, maxItems = 64): string[] {
  if (!value) return [];
  try {
    const parsed: unknown = JSON.parse(value);
    if (!Array.isArray(parsed)) return [];
    const out: string[] = [];
    for (const item of parsed) {
      if (typeof item === "string" && item.length > 0 && item.length <= 48 && !out.includes(item)) {
        out.push(item);
        if (out.length >= maxItems) break;
      }
    }
    return out;
  } catch {
    return [];
  }
}

/**
 * The material of the panel. It is independent of the light and dark theme:
 * the panel can be frosted glass in both.
 */
export type Material = "glass" | "solid";

/**
 * The background colour of the panel per theme. It is handed to the backend
 * so a solid panel fills the window and the rounded corners do not show the
 * desktop.
 */
export const PANEL_BACKGROUND: Record<"light" | "dark", string> = {
  light: "#fbfbfd",
  dark: "#1b1d23",
};

export interface ValidationResult {
  ok: boolean;
  message: string;
}

export function validateAlias(alias: string, target: string): ValidationResult {
  if (!alias.trim()) return { ok: false, message: t("validation.alias.empty") };
  if (!target.trim()) return { ok: false, message: t("validation.alias.targetEmpty") };
  if (/\s/.test(alias.trim())) return { ok: false, message: t("validation.alias.noSpaces") };
  if (alias.trim().length > 40) return { ok: false, message: t("validation.alias.maxLength") };
  return { ok: true, message: "" };
}

export function validateLink(title: string, target: string): ValidationResult {
  if (!title.trim()) return { ok: false, message: t("validation.link.titleEmpty") };
  if (title.trim().length > 80) return { ok: false, message: t("validation.link.titleMaxLength") };
  return validateLinkTarget(target);
}

/**
 * Quick links are opened by the operating system, so only web links are
 * accepted. The check mirrors the Rust side in `flickdash-core`, so the
 * interface and the backend accept exactly the same targets.
 */
export function validateLinkTarget(target: string): ValidationResult {
  const value = target.trim();
  if (!value) return { ok: false, message: t("validation.link.urlEmpty") };
  if (value.length > 2048) return { ok: false, message: t("validation.link.urlTooLong") };
  // eslint-disable-next-line no-control-regex
  if (/[\s\u0000-\u001f\u007f]/.test(value)) {
    return { ok: false, message: t("validation.link.urlNoSpaces") };
  }
  const scheme = /^([a-zA-Z][a-zA-Z0-9+.-]*):\/\//.exec(value);
  if (!scheme) return { ok: false, message: t("validation.link.urlScheme") };
  const name = scheme[1].toLowerCase();
  if (name !== "http" && name !== "https") {
    return { ok: false, message: t("validation.link.urlSchemeOnly") };
  }
  const rest = value.slice(scheme[0].length);
  const authority = rest.split(/[/?#]/)[0] ?? "";
  if (!authority) return { ok: false, message: t("validation.link.urlMissingHost") };
  if (authority.includes("@")) {
    return { ok: false, message: t("validation.link.urlNoCredentials") };
  }
  let host = authority;
  let port: string | null = null;
  if (authority.startsWith("[")) {
    const end = authority.indexOf("]");
    if (end < 0) return { ok: false, message: t("validation.link.urlInvalidHost") };
    host = authority.slice(1, end);
    const remainder = authority.slice(end + 1);
    if (remainder) {
      if (!remainder.startsWith(":")) {
        return { ok: false, message: t("validation.link.urlInvalidHost") };
      }
      port = remainder.slice(1);
    }
    if (!/^[0-9a-fA-F:]+$/.test(host)) {
      return { ok: false, message: t("validation.link.urlInvalidHost") };
    }
  } else {
    const colon = authority.lastIndexOf(":");
    if (colon >= 0) {
      host = authority.slice(0, colon);
      port = authority.slice(colon + 1);
    }
    if (!host) return { ok: false, message: t("validation.link.urlMissingHost") };
    if (!/^[A-Za-z0-9._-]+$/.test(host) || host.startsWith(".") || host.endsWith(".") || host.includes("..")) {
      return { ok: false, message: t("validation.link.urlInvalidHost") };
    }
  }
  if (port !== null) {
    if (!/^\d+$/.test(port)) return { ok: false, message: t("validation.link.urlInvalidPort") };
    const number = Number(port);
    if (number === 0 || number > 65535) {
      return { ok: false, message: t("validation.link.urlInvalidPort") };
    }
  }
  return { ok: true, message: "" };
}

const MODIFIERS = ["alt", "option", "opt", "ctrl", "control", "cmd", "command", "super", "meta", "win", "shift"];
const NAMED_KEYS = ["space", "enter", "return", "tab", "escape", "esc", "backspace"];

/**
 * True for keys the Rust parser accepts. The two sides must agree, otherwise
 * the settings view would accept a shortcut that later fails to register.
 */
export function isKnownKey(part: string): boolean {
  const value = part.trim().toLowerCase();
  if (value.length === 1 && /[a-z0-9]/.test(value)) return true;
  if (NAMED_KEYS.includes(value)) return true;
  if (/^f([1-9]|1[0-2])$/.test(value)) return true;
  if (/^digit[0-9]$/.test(value)) return true;
  return false;
}

export function validateHotkey(spec: string): ValidationResult {
  const value = spec.trim().toLowerCase();
  if (!value) return { ok: false, message: t("validation.hotkey.empty") };
  const parts = value.split(/[+-]/).filter((part) => part.trim().length > 0);
  if (parts.length < 2) {
    return { ok: false, message: t("validation.hotkey.needsBoth", { example: "ctrl+alt+space" }) };
  }
  const modifiers = MODIFIERS;
  const isModifier = (part: string) => modifiers.includes(part.trim());
  const hasModifier = parts.some(isModifier);
  if (!hasModifier) return { ok: false, message: t("validation.hotkey.needsModifier") };
  const keys = parts.filter((part) => !isModifier(part));
  if (keys.length !== 1) return { ok: false, message: t("validation.hotkey.singleKey") };
  if (!isKnownKey(keys[0])) {
    return { ok: false, message: t("validation.hotkey.unsupportedKey", { key: keys[0].trim() }) };
  }
  return { ok: true, message: "" };
}

export interface HotkeyDraftState {
  /** The draft differs from the shortcut that is currently registered. */
  dirty: boolean;
  /** The draft passes local validation. */
  valid: boolean;
  /** Short hint for the settings row. */
  hint: string;
}

/**
 * Compares the shortcut draft with the one in effect. Blur must never write
 * the draft to SQLite nor discard it: the user may be on the way to the
 * "Apply" button when the field loses focus.
 */
// Windows reserves `Win+Space` (what `cmd+space` becomes there) for switching
// the input language, so the default shortcut is platform specific.
export function defaultHotkey(platform: string): string {
  return platform === "windows" ? "ctrl+space" : "cmd+space";
}

export function hotkeyDraftState(draft: string, applied: string): HotkeyDraftState {
  const validation = validateHotkey(draft);
  const dirty = draft.trim().toLowerCase() !== applied.trim().toLowerCase();
  if (!dirty) return { dirty: false, valid: true, hint: "" };
  return {
    dirty: true,
    valid: validation.ok,
    hint: validation.ok ? t("validation.hotkey.unappliedHint") : validation.message,
  };
}

export function resolveTheme(theme: Theme, systemPrefersDark: boolean): "light" | "dark" {
  if (theme === "light") return "light";
  if (theme === "dark") return "dark";
  return systemPrefersDark ? "dark" : "light";
}

/**
 * The material that is really in effect.
 *
 * The backend reports the material it could apply. When the system does not
 * support the glass, the panel stays solid.
 */
export function resolveMaterial(requested: Material, effective: Material): Material {
  return requested === "glass" && effective === "glass" ? "glass" : "solid";
}

export function sensitivityLabel(sensitivity: Sensitivity): string {
  switch (sensitivity) {
    case "low":
      return t("settings.sensitivity.low");
    case "high":
      return t("settings.sensitivity.high");
    default:
      return t("settings.sensitivity.medium");
  }
}

const KEY_LABELS: Record<string, string> = {
  space: "Space",
  enter: "↩",
  return: "↩",
  tab: "⇥",
  escape: "Esc",
  esc: "Esc",
  backspace: "⌫",
};

/** Renders `ctrl+alt+space` the way each platform writes shortcuts. */
export function formatShortcutParts(spec: string, platform: string): string[] {
  const mac = platform !== "windows";
  const parts = spec
    .toLowerCase()
    .split(/[+-]/)
    .map((part) => part.trim())
    .filter(Boolean);
  const rendered: string[] = [];
  for (const part of parts) {
    if (part === "cmd" || part === "command" || part === "super" || part === "meta" || part === "win") {
      rendered.push(mac ? "⌘" : "Win");
    } else if (part === "ctrl" || part === "control") {
      rendered.push(mac ? "⌃" : "Ctrl");
    } else if (part === "alt" || part === "option" || part === "opt") {
      rendered.push(mac ? "⌥" : "Alt");
    } else if (part === "shift") {
      rendered.push(mac ? "⇧" : "Shift");
    } else {
      const named = KEY_LABELS[part];
      if (named) rendered.push(named);
      else if (/^f([1-9]|1[0-2])$/.test(part)) rendered.push(part.toUpperCase());
      else if (part.length === 1) rendered.push(part.toUpperCase());
      else rendered.push(part);
    }
  }
  return rendered;
}

export function formatShortcut(spec: string, platform: string): string {
  const mac = platform !== "windows";
  const rendered = formatShortcutParts(spec, platform);
  return mac ? rendered.join("") : rendered.join(" + ");
}
