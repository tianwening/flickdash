import {
  DARK_THEME_MAP,
  LIGHT_THEME_MAP,
  type DarkThemePreset,
  type LightThemePreset,
} from "./themes.ts";

export interface ThemePreviewColors {
  bg: string;
  elevated: string;
  border: string;
  text: string;
  accent: string;
}

const LIGHT_DEFAULTS: ThemePreviewColors = {
  bg: "#f6f6f7",
  elevated: "#ffffff",
  border: "#c0c3c9",
  text: "#17181c",
  accent: "#0055cc",
};

const DARK_DEFAULTS: ThemePreviewColors = {
  bg: "#15161a",
  elevated: "#1c1e23",
  border: "#3e4249",
  text: "#fafbfc",
  accent: "#4aa3ff",
};

/** Resolves the colours a theme preview needs, falling back to the CSS defaults. */
export function themePreviewColors(
  mode: "light",
  presetId: LightThemePreset,
): ThemePreviewColors;
export function themePreviewColors(
  mode: "dark",
  presetId: DarkThemePreset,
): ThemePreviewColors;
export function themePreviewColors(
  mode: "light" | "dark",
  presetId: LightThemePreset | DarkThemePreset,
): ThemePreviewColors {
  if (mode === "light") {
    const preset = LIGHT_THEME_MAP[presetId as LightThemePreset] ?? LIGHT_THEME_MAP.default;
    return {
      bg: preset.tokens["--c-bg"] ?? preset.bg ?? LIGHT_DEFAULTS.bg,
      elevated: preset.tokens["--c-elevated"] ?? LIGHT_DEFAULTS.elevated,
      border: preset.tokens["--c-border"] ?? LIGHT_DEFAULTS.border,
      text: preset.tokens["--c-text"] ?? LIGHT_DEFAULTS.text,
      accent: preset.tokens["--c-accent"] ?? preset.accent ?? LIGHT_DEFAULTS.accent,
    };
  }
  const preset = DARK_THEME_MAP[presetId as DarkThemePreset] ?? DARK_THEME_MAP.default;
  return {
    bg: preset.tokens["--c-bg"] ?? preset.bg ?? DARK_DEFAULTS.bg,
    elevated: preset.tokens["--c-elevated"] ?? DARK_DEFAULTS.elevated,
    border: preset.tokens["--c-border"] ?? DARK_DEFAULTS.border,
    text: preset.tokens["--c-text"] ?? DARK_DEFAULTS.text,
    accent: preset.tokens["--c-accent"] ?? preset.accent ?? DARK_DEFAULTS.accent,
  };
}
