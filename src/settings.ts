import type { Sensitivity } from "./types";

export const SENSITIVITY_SETTING = "search.sensitivity";
export const HOTKEY_SETTING = "hotkey";
export const THEME_SETTING = "appearance";
export const HISTORY_SETTING = "history.enabled";
export const MATERIAL_SETTING = "appearance.material";
/** The directories the file index is allowed to look at. */
export const AUTHORIZED_ROOTS_SETTING = "files.authorized_roots";

export type Theme = "auto" | "light" | "dark";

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
  if (!alias.trim()) return { ok: false, message: "别名不能为空" };
  if (!target.trim()) return { ok: false, message: "请填写目标应用名" };
  if (/\s/.test(alias.trim())) return { ok: false, message: "别名不能包含空格" };
  if (alias.trim().length > 40) return { ok: false, message: "别名最多 40 个字符" };
  return { ok: true, message: "" };
}

export function validateLink(title: string, target: string): ValidationResult {
  if (!title.trim()) return { ok: false, message: "标题不能为空" };
  if (title.trim().length > 80) return { ok: false, message: "标题最多 80 个字符" };
  return validateLinkTarget(target);
}

/**
 * Quick links are opened by the operating system, so only web links are
 * accepted. The check mirrors the Rust side in `flickdash-core`, so the
 * interface and the backend accept exactly the same targets.
 */
export function validateLinkTarget(target: string): ValidationResult {
  const value = target.trim();
  if (!value) return { ok: false, message: "链接地址不能为空" };
  if (value.length > 2048) return { ok: false, message: "链接地址过长" };
  if (/[\s\u0000-\u001f\u007f]/.test(value)) {
    return { ok: false, message: "链接地址不能包含空格或控制字符" };
  }
  const scheme = /^([a-zA-Z][a-zA-Z0-9+.-]*):\/\//.exec(value);
  if (!scheme) return { ok: false, message: "链接地址必须以 http:// 或 https:// 开头" };
  const name = scheme[1].toLowerCase();
  if (name !== "http" && name !== "https") {
    return { ok: false, message: "只支持 http:// 和 https:// 链接" };
  }
  const rest = value.slice(scheme[0].length);
  const authority = rest.split(/[/?#]/)[0] ?? "";
  if (!authority) return { ok: false, message: "链接地址缺少主机名" };
  if (authority.includes("@")) {
    return { ok: false, message: "链接地址不能包含用户名或密码" };
  }
  let host = authority;
  let port: string | null = null;
  if (authority.startsWith("[")) {
    const end = authority.indexOf("]");
    if (end < 0) return { ok: false, message: "链接地址的主机名无效" };
    host = authority.slice(1, end);
    const remainder = authority.slice(end + 1);
    if (remainder) {
      if (!remainder.startsWith(":")) {
        return { ok: false, message: "链接地址的主机名无效" };
      }
      port = remainder.slice(1);
    }
    if (!/^[0-9a-fA-F:]+$/.test(host)) {
      return { ok: false, message: "链接地址的主机名无效" };
    }
  } else {
    const colon = authority.lastIndexOf(":");
    if (colon >= 0) {
      host = authority.slice(0, colon);
      port = authority.slice(colon + 1);
    }
    if (!host) return { ok: false, message: "链接地址缺少主机名" };
    if (!/^[A-Za-z0-9._-]+$/.test(host) || host.startsWith(".") || host.endsWith(".") || host.includes("..")) {
      return { ok: false, message: "链接地址的主机名无效" };
    }
  }
  if (port !== null) {
    if (!/^\d+$/.test(port)) return { ok: false, message: "链接地址的端口无效" };
    const number = Number(port);
    if (number === 0 || number > 65535) {
      return { ok: false, message: "链接地址的端口无效" };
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
  if (!value) return { ok: false, message: "快捷键不能为空" };
  const parts = value.split(/[+-]/).filter((part) => part.trim().length > 0);
  if (parts.length < 2) {
    return { ok: false, message: "快捷键需要修饰键和主键，例如 ctrl+alt+space" };
  }
  const modifiers = MODIFIERS;
  const isModifier = (part: string) => modifiers.includes(part.trim());
  const hasModifier = parts.some(isModifier);
  if (!hasModifier) return { ok: false, message: "全局快捷键至少需要一个修饰键" };
  const keys = parts.filter((part) => !isModifier(part));
  if (keys.length !== 1) return { ok: false, message: "快捷键只能有一个主键" };
  if (!isKnownKey(keys[0])) {
    return { ok: false, message: `不支持的按键：${keys[0].trim()}` };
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
export function hotkeyDraftState(draft: string, applied: string): HotkeyDraftState {
  const validation = validateHotkey(draft);
  const dirty = draft.trim().toLowerCase() !== applied.trim().toLowerCase();
  if (!dirty) return { dirty: false, valid: true, hint: "" };
  return {
    dirty: true,
    valid: validation.ok,
    hint: validation.ok ? "未应用，按 Enter 或点击应用" : validation.message,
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
      return "低";
    case "high":
      return "高";
    default:
      return "中";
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
export function formatShortcut(spec: string, platform: string): string {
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
  return mac ? rendered.join("") : rendered.join(" + ");
}
