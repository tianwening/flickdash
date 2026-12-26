export interface AppleShortcutEntry {
  name: string;
  folder: string | null;
}

export type PowerToysLightSwitchMode =
  | "Off"
  | "FixedHours"
  | "SunsetToSunrise"
  | "FollowNightLight";

export const POWERTOYS_LIGHT_SWITCH_MODES: readonly {
  id: PowerToysLightSwitchMode;
  labelKey:
    | "powertoys.lightSwitch.modeOff"
    | "powertoys.lightSwitch.modeFixedHours"
    | "powertoys.lightSwitch.modeSunset"
    | "powertoys.lightSwitch.modeNightLight";
}[] = [
  { id: "Off", labelKey: "powertoys.lightSwitch.modeOff" },
  { id: "FixedHours", labelKey: "powertoys.lightSwitch.modeFixedHours" },
  { id: "SunsetToSunrise", labelKey: "powertoys.lightSwitch.modeSunset" },
  { id: "FollowNightLight", labelKey: "powertoys.lightSwitch.modeNightLight" },
];

export interface PowerToysModuleEntry {
  id: string;
  name: string;
  enabled: boolean;
}

export interface PowerToysLightSwitchStatus {
  enabled: boolean;
  mode: PowerToysLightSwitchMode;
  currentTheme: string | null;
}

export function appleShortcutFolders(items: readonly AppleShortcutEntry[]): string[] {
  const seen = new Set<string>();
  for (const item of items) {
    if (item.folder && item.folder.trim().length > 0) {
      seen.add(item.folder);
    }
  }
  return Array.from(seen).sort((a, b) => a.localeCompare(b));
}

export function filterAppleShortcuts(
  items: readonly AppleShortcutEntry[],
  query: string,
  folder: string,
): AppleShortcutEntry[] {
  const normalized = query.trim().toLowerCase();
  return items.filter((item) => {
    if (folder !== "all") {
      if (folder === "__unfiled__") {
        if (item.folder) return false;
      } else if (item.folder !== folder) {
        return false;
      }
    }
    if (!normalized) return true;
    return (
      item.name.toLowerCase().includes(normalized) ||
      (item.folder?.toLowerCase().includes(normalized) ?? false)
    );
  });
}

export function isLightSwitchMode(value: unknown): value is PowerToysLightSwitchMode {
  return (
    value === "Off" ||
    value === "FixedHours" ||
    value === "SunsetToSunrise" ||
    value === "FollowNightLight"
  );
}

export function parsePowerToysModules(raw: string): PowerToysModuleEntry[] {
  try {
    const parsed: unknown = JSON.parse(raw);
    if (!Array.isArray(parsed)) return [];
    const result: PowerToysModuleEntry[] = [];
    for (const row of parsed) {
      if (!row || typeof row !== "object") continue;
      const record = row as Record<string, unknown>;
      const id =
        typeof record.id === "string"
          ? record.id
          : typeof record.Id === "string"
            ? record.Id
            : typeof record.name === "string"
              ? record.name
              : typeof record.Name === "string"
                ? record.Name
                : "";
      const name =
        typeof record.displayName === "string"
          ? record.displayName
          : typeof record.name === "string"
            ? record.name
            : typeof record.Name === "string"
              ? record.Name
              : id;
      const enabled =
        typeof record.enabled === "boolean"
          ? record.enabled
          : typeof record.Enabled === "boolean"
            ? record.Enabled
            : false;
      if (id.length > 0) {
        result.push({ id, name, enabled });
      }
    }
    return result;
  } catch {
    return [];
  }
}

export function parseLightSwitchStatus(raw: string): PowerToysLightSwitchStatus {
  try {
    const parsed: unknown = JSON.parse(raw);
    if (!parsed || typeof parsed !== "object") {
      return { enabled: false, mode: "Off", currentTheme: null };
    }
    const record = parsed as Record<string, unknown>;
    const modeRaw = record.mode ?? record.Mode;
    const mode = isLightSwitchMode(modeRaw) ? modeRaw : "Off";
    const enabled =
      typeof record.enabled === "boolean"
        ? record.enabled
        : typeof record.Enabled === "boolean"
          ? record.Enabled
          : mode !== "Off";
    const themeRaw = record.currentTheme ?? record.CurrentTheme ?? record.theme;
    const currentTheme = typeof themeRaw === "string" && themeRaw.length > 0 ? themeRaw : null;
    return { enabled, mode, currentTheme };
  } catch {
    return { enabled: false, mode: "Off", currentTheme: null };
  }
}
