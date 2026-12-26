import type { MessageKey } from "../locales";

export const LIGHT_THEME_SETTING = "appearance.light_theme";
export const DARK_THEME_SETTING = "appearance.dark_theme";

export type LightThemePreset =
  | "default"
  | "slate"
  | "teal"
  | "sage"
  | "sand"
  | "dawn"
  | "rose"
  ;
export type DarkThemePreset =
  | "default"
  | "obsidian"
  | "ocean"
  | "forest"
  | "midnight"
  | "ember"
  | "rosewood";

export const LIGHT_THEME_PRESETS: readonly LightThemePreset[] = [
  "default",
  "slate",
  "teal",
  "sage",
  "sand",
  "dawn",
  "rose",
];

export const DARK_THEME_PRESETS: readonly DarkThemePreset[] = [
  "default",
  "obsidian",
  "ocean",
  "forest",
  "midnight",
  "ember",
  "rosewood",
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
  accent: string;
  bg: string;
  tokens: Partial<Record<ThemeColorToken, string>>;
}

export const LIGHT_THEME_MAP: Record<LightThemePreset, ThemePresetDefinition<LightThemePreset>> = {
  default: {
    id: "default",
    labelKey: "settings.themePreset.light.default",
    swatch: "#f6f6f7",
    accent: "#0055cc",
    bg: "#f6f6f7",
    tokens: {},
  },
  slate: {
    id: "slate",
    labelKey: "settings.themePreset.light.slate",
    swatch: "#d0dde9",
    accent: "#1b5a91",
    bg: "#eaeff5",
    tokens: {
      "--c-bg": "#eaeff5",
      "--c-elevated": "#f6f9fc",
      "--c-sunken": "#dde4ed",
      "--c-border": "#aeb9c7",
      "--c-border-strong": "#5f6d7d",
      "--c-text": "#171b21",
      "--c-text-dim": "#37424f",
      "--c-text-faint": "#4f5d6c",
      "--c-accent": "#1b5a91",
      "--c-on-accent": "#ffffff",
      "--c-selected": "#d0dde9",
      "--c-danger": "#b42c2c",
      "--c-success": "#176840",
      "--c-warning": "#8c5f14",
      "--c-shadow": "16, 26, 38",
    },
  },
  teal: {
    id: "teal",
    labelKey: "settings.themePreset.light.teal",
    swatch: "#cde6e7",
    accent: "#00668f",
    bg: "#ebf5f5",
    tokens: {
      "--c-bg": "#ebf5f5",
      "--c-elevated": "#f6fbfb",
      "--c-sunken": "#dcedee",
      "--c-border": "#abc3c4",
      "--c-border-strong": "#587476",
      "--c-text": "#151d1e",
      "--c-text-dim": "#334647",
      "--c-text-faint": "#4c6567",
      "--c-accent": "#00668f",
      "--c-on-accent": "#ffffff",
      "--c-selected": "#cde6e7",
      "--c-danger": "#b52c31",
      "--c-success": "#166b43",
      "--c-warning": "#8e6014",
      "--c-shadow": "14, 38, 40",
    },
  },
  sage: {
    id: "sage",
    labelKey: "settings.themePreset.light.sage",
    swatch: "#c7e0ce",
    accent: "#0f6c43",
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
  sand: {
    id: "sand",
    labelKey: "settings.themePreset.light.sand",
    swatch: "#eadbc2",
    accent: "#9c4a12",
    bg: "#f7f2e9",
    tokens: {
      "--c-bg": "#f7f2e9",
      "--c-elevated": "#fdfbf6",
      "--c-sunken": "#ece4d6",
      "--c-border": "#c9beae",
      "--c-border-strong": "#786b5c",
      "--c-text": "#211d17",
      "--c-text-dim": "#4d4335",
      "--c-text-faint": "#645849",
      "--c-accent": "#9c4a12",
      "--c-on-accent": "#ffffff",
      "--c-selected": "#eadbc2",
      "--c-danger": "#b52b2b",
      "--c-success": "#1b6d41",
      "--c-warning": "#8f5f12",
      "--c-shadow": "46, 34, 18",
    },
  },
  dawn: {
    id: "dawn",
    labelKey: "settings.themePreset.light.dawn",
    swatch: "#e6dcf3",
    accent: "#6a3eb5",
    bg: "#f4eff9",
    tokens: {
      "--c-bg": "#f4eff9",
      "--c-elevated": "#fbf9fd",
      "--c-sunken": "#e9e1f2",
      "--c-border": "#c3b8cf",
      "--c-border-strong": "#736880",
      "--c-text": "#1d1a20",
      "--c-text-dim": "#453d4d",
      "--c-text-faint": "#625a69",
      "--c-accent": "#6a3eb5",
      "--c-on-accent": "#ffffff",
      "--c-selected": "#e6dcf3",
      "--c-danger": "#b3293f",
      "--c-success": "#1a6f47",
      "--c-warning": "#986416",
      "--c-shadow": "36, 20, 52",
    },
  },
  rose: {
    id: "rose",
    labelKey: "settings.themePreset.light.rose",
    swatch: "#edd6de",
    accent: "#a6325b",
    bg: "#f8eff2",
    tokens: {
      "--c-bg": "#f8eff2",
      "--c-elevated": "#fdf8fa",
      "--c-sunken": "#eee1e6",
      "--c-border": "#cfb6be",
      "--c-border-strong": "#7d626a",
      "--c-text": "#1e1a1b",
      "--c-text-dim": "#4b383e",
      "--c-text-faint": "#625157",
      "--c-accent": "#a6325b",
      "--c-on-accent": "#ffffff",
      "--c-selected": "#edd6de",
      "--c-danger": "#b52834",
      "--c-success": "#1a6a42",
      "--c-warning": "#8f5e14",
      "--c-shadow": "42, 18, 26",
    },
  },
};

export const DARK_THEME_MAP: Record<DarkThemePreset, ThemePresetDefinition<DarkThemePreset>> = {
  default: {
    id: "default",
    labelKey: "settings.themePreset.dark.default",
    swatch: "#1c1e23",
    accent: "#4aa3ff",
    bg: "#15161a",
    tokens: {},
  },
  obsidian: {
    id: "obsidian",
    labelKey: "settings.themePreset.dark.obsidian",
    swatch: "#0c0c0e",
    accent: "#dfc06f",
    bg: "#0c0c0e",
    tokens: {
      "--c-bg": "#0c0c0e",
      "--c-elevated": "#161619",
      "--c-sunken": "#060607",
      "--c-border": "#44444a",
      "--c-border-strong": "#7e7e86",
      "--c-text": "#f4f4f5",
      "--c-text-dim": "#b8b8be",
      "--c-text-faint": "#9898a0",
      "--c-accent": "#dfc06f",
      "--c-on-accent": "#0c0c0e",
      "--c-selected": "#26262a",
      "--c-danger": "#ff8b8b",
      "--c-success": "#72dfa5",
      "--c-warning": "#ecc165",
      "--c-shadow": "0, 0, 0",
    },
  },
  ocean: {
    id: "ocean",
    labelKey: "settings.themePreset.dark.ocean",
    swatch: "#173449",
    accent: "#3ec4e8",
    bg: "#0e1a24",
    tokens: {
      "--c-bg": "#0e1a24",
      "--c-elevated": "#152533",
      "--c-sunken": "#09121a",
      "--c-border": "#334759",
      "--c-border-strong": "#6b8399",
      "--c-text": "#eaf4fa",
      "--c-text-dim": "#b3c0cb",
      "--c-text-faint": "#96a5b2",
      "--c-accent": "#3ec4e8",
      "--c-on-accent": "#091822",
      "--c-selected": "#173449",
      "--c-danger": "#ff8c94",
      "--c-success": "#67e0ad",
      "--c-warning": "#e7bc62",
      "--c-shadow": "0, 6, 14",
    },
  },
  forest: {
    id: "forest",
    labelKey: "settings.themePreset.dark.forest",
    swatch: "#223b2c",
    accent: "#5ec98f",
    bg: "#111a15",
    tokens: {
      "--c-bg": "#111a15",
      "--c-elevated": "#18241d",
      "--c-sunken": "#0c130f",
      "--c-border": "#36463d",
      "--c-border-strong": "#718378",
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
  midnight: {
    id: "midnight",
    labelKey: "settings.themePreset.dark.midnight",
    swatch: "#34284f",
    accent: "#a78bfa",
    bg: "#181227",
    tokens: {
      "--c-bg": "#181227",
      "--c-elevated": "#221a36",
      "--c-sunken": "#110d1c",
      "--c-border": "#433f52",
      "--c-border-strong": "#7e7a90",
      "--c-text": "#f3f0fa",
      "--c-text-dim": "#bfb9cc",
      "--c-text-faint": "#a09bae",
      "--c-accent": "#a78bfa",
      "--c-on-accent": "#171124",
      "--c-selected": "#34284f",
      "--c-danger": "#ff8fa3",
      "--c-success": "#6ee7b7",
      "--c-warning": "#f0c16b",
      "--c-shadow": "6, 2, 16",
    },
  },
  ember: {
    id: "ember",
    labelKey: "settings.themePreset.dark.ember",
    swatch: "#3e2c1f",
    accent: "#f0a058",
    bg: "#1b1512",
    tokens: {
      "--c-bg": "#1b1512",
      "--c-elevated": "#251d19",
      "--c-sunken": "#130e0c",
      "--c-border": "#4b3f37",
      "--c-border-strong": "#89796f",
      "--c-text": "#f6f1ec",
      "--c-text-dim": "#c8bab0",
      "--c-text-faint": "#ab9b8f",
      "--c-accent": "#f0a058",
      "--c-on-accent": "#1f150c",
      "--c-selected": "#3e2c1f",
      "--c-danger": "#ff8f85",
      "--c-success": "#78dda2",
      "--c-warning": "#f0c264",
      "--c-shadow": "12, 4, 0",
    },
  },
  rosewood: {
    id: "rosewood",
    labelKey: "settings.themePreset.dark.rosewood",
    swatch: "#3d2832",
    accent: "#e88fb0",
    bg: "#1c1519",
    tokens: {
      "--c-bg": "#1c1519",
      "--c-elevated": "#251c21",
      "--c-sunken": "#140e12",
      "--c-border": "#4a3b42",
      "--c-border-strong": "#927c86",
      "--c-text": "#f6eff2",
      "--c-text-dim": "#cbbac2",
      "--c-text-faint": "#ad9ba4",
      "--c-accent": "#e88fb0",
      "--c-on-accent": "#211218",
      "--c-selected": "#3d2832",
      "--c-danger": "#ff8e96",
      "--c-success": "#7adca6",
      "--c-warning": "#ecc36d",
      "--c-shadow": "14, 2, 8",
    },
  },
};

const LEGACY_LIGHT_PRESET_MAP: Record<string, LightThemePreset> = {
  mist: "slate",
  peach: "sand",
};

const LEGACY_DARK_PRESET_MAP: Record<string, DarkThemePreset> = {
  nord: "ocean",
  graphite: "obsidian",
};

export function parseLightThemePreset(value: string | null | undefined): LightThemePreset {
  if (value && value in LEGACY_LIGHT_PRESET_MAP) {
    return LEGACY_LIGHT_PRESET_MAP[value];
  }
  if (value && LIGHT_THEME_PRESETS.includes(value as LightThemePreset)) {
    return value as LightThemePreset;
  }
  return "default";
}

export function parseDarkThemePreset(value: string | null | undefined): DarkThemePreset {
  if (value && value in LEGACY_DARK_PRESET_MAP) {
    return LEGACY_DARK_PRESET_MAP[value];
  }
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
