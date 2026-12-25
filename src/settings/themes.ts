import type { MessageKey } from "../locales";

export const LIGHT_THEME_SETTING = "appearance.light_theme";
export const DARK_THEME_SETTING = "appearance.dark_theme";

export type LightThemePreset = "default" | "sage" | "dawn" | "mist" | "sand";
export type DarkThemePreset = "default" | "midnight" | "forest" | "ocean" | "ember";

export const LIGHT_THEME_PRESETS: readonly LightThemePreset[] = [
  "default",
  "sage",
  "dawn",
  "mist",
  "sand",
];

export const DARK_THEME_PRESETS: readonly DarkThemePreset[] = [
  "default",
  "midnight",
  "forest",
  "ocean",
  "ember",
];

export const THEME_COLOR_TOKENS = [
  "--c-bg",
  "--c-elevated",
  "--c-sunken",
  "--c-border",
  "--c-border-strong",
  "--c-text",
  "--c-text-dim",
  "--c-text-faint",
  "--c-accent",
  "--c-on-accent",
  "--c-selected",
  "--c-danger",
  "--c-success",
  "--c-warning",
  "--c-shadow",
] as const;

export type ThemeColorToken = (typeof THEME_COLOR_TOKENS)[number];

export interface ThemePresetDefinition<Id extends string = string> {
  id: Id;
  labelKey: MessageKey;
  swatch: string;
  bg: string;
  tokens: Partial<Record<ThemeColorToken, string>>;
}

export const LIGHT_THEME_MAP: Record<LightThemePreset, ThemePresetDefinition<LightThemePreset>> = {
  default: {
    id: "default",
    labelKey: "settings.themePreset.light.default",
    swatch: "#f6f6f7",
    bg: "#f6f6f7",
    tokens: {},
  },
  sage: {
    id: "sage",
    labelKey: "settings.themePreset.light.sage",
    swatch: "#c7e0ce",
    bg: "#eef5ef",
    tokens: {
      "--c-bg": "#eef5ef",
      "--c-elevated": "#f7fbf7",
      "--c-sunken": "#e2ece3",
      "--c-border": "#b6c5b8",
      "--c-border-strong": "#687569",
      "--c-text": "#181e19",
      "--c-text-dim": "#37463b",
      "--c-text-faint": "#57675b",
      "--c-accent": "#0f6c43",
      "--c-on-accent": "#ffffff",
      "--c-selected": "#d4e8d8",
      "--c-danger": "#b82d2d",
      "--c-success": "#176940",
      "--c-warning": "#8f6215",
      "--c-shadow": "16, 36, 22",
    },
  },
  dawn: {
    id: "dawn",
    labelKey: "settings.themePreset.light.dawn",
    swatch: "#dfd3eb",
    bg: "#f5f1f8",
    tokens: {
      "--c-bg": "#f5f1f8",
      "--c-elevated": "#fbf9fd",
      "--c-sunken": "#ebe4f1",
      "--c-border": "#c5bccd",
      "--c-border-strong": "#756d7c",
      "--c-text": "#1d1a20",
      "--c-text-dim": "#453d4d",
      "--c-text-faint": "#635b6b",
      "--c-accent": "#6a3eb5",
      "--c-on-accent": "#ffffff",
      "--c-selected": "#e5daf2",
      "--c-danger": "#b3293f",
      "--c-success": "#1a6f47",
      "--c-warning": "#986416",
      "--c-shadow": "36, 20, 52",
    },
  },
  mist: {
    id: "mist",
    labelKey: "settings.themePreset.light.mist",
    swatch: "#cfe0ef",
    bg: "#eff4f9",
    tokens: {
      "--c-bg": "#eff4f9",
      "--c-elevated": "#f8fbfe",
      "--c-sunken": "#e1eaf3",
      "--c-border": "#b8c3ce",
      "--c-border-strong": "#677380",
      "--c-text": "#161b20",
      "--c-text-dim": "#394552",
      "--c-text-faint": "#576472",
      "--c-accent": "#0c56ad",
      "--c-on-accent": "#ffffff",
      "--c-selected": "#d5e4f5",
      "--c-danger": "#b82c2c",
      "--c-success": "#166f47",
      "--c-warning": "#966516",
      "--c-shadow": "16, 30, 48",
    },
  },
  sand: {
    id: "sand",
    labelKey: "settings.themePreset.light.sand",
    swatch: "#eadac2",
    bg: "#f7f3ec",
    tokens: {
      "--c-bg": "#f7f3ec",
      "--c-elevated": "#fdfbf7",
      "--c-sunken": "#ede6db",
      "--c-border": "#cac0b2",
      "--c-border-strong": "#7b6f62",
      "--c-text": "#211d17",
      "--c-text-dim": "#4d4335",
      "--c-text-faint": "#6b5f4f",
      "--c-accent": "#9a4e10",
      "--c-on-accent": "#ffffff",
      "--c-selected": "#ebdfc8",
      "--c-danger": "#b52b2b",
      "--c-success": "#1b6d41",
      "--c-warning": "#8f5f12",
      "--c-shadow": "46, 34, 18",
    },
  },
};

export const DARK_THEME_MAP: Record<DarkThemePreset, ThemePresetDefinition<DarkThemePreset>> = {
  default: {
    id: "default",
    labelKey: "settings.themePreset.dark.default",
    swatch: "#1c1e23",
    bg: "#15161a",
    tokens: {},
  },
  midnight: {
    id: "midnight",
    labelKey: "settings.themePreset.dark.midnight",
    swatch: "#433166",
    bg: "#1a1428",
    tokens: {
      "--c-bg": "#1a1428",
      "--c-elevated": "#241c36",
      "--c-sunken": "#130f1e",
      "--c-border": "#44414f",
      "--c-border-strong": "#7f7c8c",
      "--c-text": "#f3f0fa",
      "--c-text-dim": "#bfb9cc",
      "--c-text-faint": "#a09bae",
      "--c-accent": "#a78bfa",
      "--c-on-accent": "#171124",
      "--c-selected": "#342754",
      "--c-danger": "#ff8fa3",
      "--c-success": "#6ee7b7",
      "--c-warning": "#f0c16b",
      "--c-shadow": "6, 2, 16",
    },
  },
  forest: {
    id: "forest",
    labelKey: "settings.themePreset.dark.forest",
    swatch: "#2f5742",
    bg: "#121a15",
    tokens: {
      "--c-bg": "#121a15",
      "--c-elevated": "#19241e",
      "--c-sunken": "#0d130f",
      "--c-border": "#37463d",
      "--c-border-strong": "#728378",
      "--c-text": "#edf5f0",
      "--c-text-dim": "#b0c4b7",
      "--c-text-faint": "#94a79a",
      "--c-accent": "#5ec98f",
      "--c-on-accent": "#0f1c14",
      "--c-selected": "#223b2c",
      "--c-danger": "#ff8d8d",
      "--c-success": "#6ee7a8",
      "--c-warning": "#e6be62",
      "--c-shadow": "0, 8, 3",
    },
  },
  ocean: {
    id: "ocean",
    labelKey: "settings.themePreset.dark.ocean",
    swatch: "#25495c",
    bg: "#101820",
    tokens: {
      "--c-bg": "#101820",
      "--c-elevated": "#17222d",
      "--c-sunken": "#0b1117",
      "--c-border": "#3a4451",
      "--c-border-strong": "#74808d",
      "--c-text": "#edf4fb",
      "--c-text-dim": "#b0bfcf",
      "--c-text-faint": "#95a3b3",
      "--c-accent": "#52b6f5",
      "--c-on-accent": "#0c1824",
      "--c-selected": "#1e3750",
      "--c-danger": "#ff8c94",
      "--c-success": "#67e0ad",
      "--c-warning": "#e7bc62",
      "--c-shadow": "0, 6, 14",
    },
  },
  ember: {
    id: "ember",
    labelKey: "settings.themePreset.dark.ember",
    swatch: "#593f2b",
    bg: "#1b1613",
    tokens: {
      "--c-bg": "#1b1613",
      "--c-elevated": "#251e1a",
      "--c-sunken": "#130f0d",
      "--c-border": "#4b3f38",
      "--c-border-strong": "#89796f",
      "--c-text": "#f6f1ec",
      "--c-text-dim": "#c8bab0",
      "--c-text-faint": "#ab9b8f",
      "--c-accent": "#f0a058",
      "--c-on-accent": "#1f150c",
      "--c-selected": "#3d2d20",
      "--c-danger": "#ff8f85",
      "--c-success": "#78dda2",
      "--c-warning": "#f0c264",
      "--c-shadow": "12, 4, 0",
    },
  },
};

export function parseLightThemePreset(value: string | null | undefined): LightThemePreset {
  if (value && LIGHT_THEME_PRESETS.includes(value as LightThemePreset)) {
    return value as LightThemePreset;
  }
  return "default";
}

export function parseDarkThemePreset(value: string | null | undefined): DarkThemePreset {
  if (value && DARK_THEME_PRESETS.includes(value as DarkThemePreset)) {
    return value as DarkThemePreset;
  }
  return "default";
}

export function themeBackgroundColor(
  resolvedMode: "light" | "dark",
  lightPreset: LightThemePreset,
  darkPreset: DarkThemePreset,
): string {
  return resolvedMode === "dark"
    ? DARK_THEME_MAP[darkPreset].bg
    : LIGHT_THEME_MAP[lightPreset].bg;
}

/**
 * Writes the active preset's `--c-*` colour tokens onto `:root`.
 * The `"default"` presets remove inline overrides so `src/styles.css`
 * remains the single source of truth for the base palettes.
 */
export function applyThemePreset(
  resolvedMode: "light" | "dark",
  lightPreset: LightThemePreset,
  darkPreset: DarkThemePreset,
): void {
  if (typeof document === "undefined") return;
  const root = document.documentElement;
  const tokens =
    resolvedMode === "dark"
      ? DARK_THEME_MAP[darkPreset].tokens
      : LIGHT_THEME_MAP[lightPreset].tokens;
  for (const name of THEME_COLOR_TOKENS) {
    const value = tokens[name];
    if (value) {
      root.style.setProperty(name, value);
    } else {
      root.style.removeProperty(name);
    }
  }
}
