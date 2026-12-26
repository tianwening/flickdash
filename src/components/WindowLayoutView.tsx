import { useMemo, useState } from "react";
import { t } from "../i18n/i18n";
import type { KeyboardEvent } from "react";
import { WindowLayoutGlyph } from "./icons/WindowLayoutGlyph";
import {
  filterLayoutPresets,
  layoutPresets,
  type DisplayScreen,
  type LayoutCommandId,
  type LayoutGroupFilter,
  type LayoutPreset,
  type LayoutRect,
} from "../lib/windowLayout";
import { Button } from "./ui/button";
import { EmptyState } from "./ui/EmptyState";

export { layoutPresets, type DisplayScreen, type LayoutCommandId, type LayoutPreset, type LayoutRect };

export interface LayoutInsets {
  left: number;
  top: number;
  right: number;
  bottom: number;
}

export interface ShortcutConflict {
  kind: "global" | "layout";
  withId: string;
  withTitle: string;
  normalized: string;
}

export interface ShortcutCheckResult {
  raw: string;
  normalized: string;
  valid: boolean;
  reason: string | null;
  conflicts: ShortcutConflict[];
}

export interface LayoutPreviewResult {
  commandId: LayoutCommandId;
  sourceScreen: DisplayScreen;
  targetScreen: DisplayScreen;
  logical: LayoutRect;
  physical: LayoutRect;
  scaleFactor: number;
  insets: LayoutInsets;
  withinWorkArea: boolean;
}

export interface LayoutKeyAction {
  nextIndex: number;
  action: "move" | "apply" | "back" | "none";
}

export interface WindowLayoutViewProps {
  enabled: boolean;
  query?: string;
  groupFilter?: LayoutGroupFilter;
  screens?: DisplayScreen[];
  windowRect?: LayoutRect;
  insets?: LayoutInsets;
  selectedIndex?: number;
  globalHotkeys?: string[];
  shortcutDrafts?: Record<string, string>;
  onSelectIndex?: (index: number) => void;
  onShortcutDraftChange?: (commandId: LayoutCommandId, shortcut: string) => void;
  onPreviewCommand?: (result: LayoutPreviewResult) => void;
  onBack?: () => void;
  className?: string;
}

export const DEFAULT_INSETS: LayoutInsets = {
  left: 8,
  top: 8,
  right: 8,
  bottom: 8,
};

export const DEFAULT_WINDOW_RECT: LayoutRect = {
  x: 100,
  y: 100,
  width: 800,
  height: 500,
};

export const DEFAULT_SCREENS: DisplayScreen[] = [
  {
    id: 1,
    name: t("window.screen.primary"),
    frame: { x: 0, y: 0, width: 1440, height: 900 },
    workArea: { x: 0, y: 24, width: 1440, height: 876 },
    scaleFactor: 2.0,
    isPrimary: true,
  },
  {
    id: 2,
    name: t("window.screen.right"),
    frame: { x: 1440, y: -200, width: 2560, height: 1440 },
    workArea: { x: 1440, y: -200, width: 2560, height: 1440 },
    scaleFactor: 1.0,
    isPrimary: false,
  },
  {
    id: 3,
    name: t("window.screen.left"),
    frame: { x: -1920, y: 100, width: 1920, height: 1080 },
    workArea: { x: -1920, y: 100, width: 1920, height: 1080 },
    scaleFactor: 1.5,
    isPrimary: false,
  },
];

const presetTitle = (id: string): string =>
  layoutPresets().find((preset) => preset.id === id)?.title ?? id;

const MODIFIER_ORDER = ["Control", "Alt", "Shift", "Command", "Super"] as const;

const MODIFIER_ALIASES = new Map<string, (typeof MODIFIER_ORDER)[number]>([
  ["ctrl", "Control"],
  ["control", "Control"],
  ["⌃", "Control"],
  ["alt", "Alt"],
  ["option", "Alt"],
  ["opt", "Alt"],
  ["⌥", "Alt"],
  ["shift", "Shift"],
  ["⇧", "Shift"],
  ["cmd", "Command"],
  ["command", "Command"],
  ["meta", "Command"],
  ["⌘", "Command"],
  ["super", "Super"],
  ["win", "Super"],
  ["windows", "Super"],
]);

const KEY_ALIASES = new Map<string, string>([
  ["left", "Left"],
  ["arrowleft", "Left"],
  ["right", "Right"],
  ["arrowright", "Right"],
  ["up", "Up"],
  ["arrowup", "Up"],
  ["down", "Down"],
  ["arrowdown", "Down"],
  ["enter", "Return"],
  ["return", "Return"],
  ["esc", "Escape"],
  ["escape", "Escape"],
  ["space", "Space"],
  ["spacebar", "Space"],
  ["tab", "Tab"],
  ["backspace", "Backspace"],
  ["delete", "Delete"],
  ["home", "Home"],
  ["end", "End"],
  ["pageup", "PageUp"],
  ["pagedown", "PageDown"],
]);

export function isPreviewEnabled(value: unknown): boolean {
  return value === true;
}

export function listLayoutPresets(): LayoutPreset[] {
  return layoutPresets().map((preset) => ({ ...preset }));
}

export function effectiveScaleFactor(scaleFactor: number): number {
  return Number.isFinite(scaleFactor) && scaleFactor > 0 ? scaleFactor : 1;
}

function isEmptyRect(rect: LayoutRect): boolean {
  return rect.width <= 0 || rect.height <= 0;
}

export function usableWorkArea(screen: DisplayScreen): LayoutRect {
  return isEmptyRect(screen.workArea) ? { ...screen.frame } : { ...screen.workArea };
}

export function intersectionArea(first: LayoutRect, second: LayoutRect): number {
  const left = Math.max(first.x, second.x);
  const top = Math.max(first.y, second.y);
  const right = Math.min(first.x + first.width, second.x + second.width);
  const bottom = Math.min(first.y + first.height, second.y + second.height);
  return Math.max(0, right - left) * Math.max(0, bottom - top);
}

function rectCenter(rect: LayoutRect): { centerX: number; centerY: number } {
  return {
    centerX: rect.x + Math.trunc(rect.width / 2),
    centerY: rect.y + Math.trunc(rect.height / 2),
  };
}

export function findScreenIndex(screens: DisplayScreen[], windowRect: LayoutRect): number {
  if (!Array.isArray(screens) || screens.length === 0) return -1;
  let bestIndex = -1;
  let bestOverlap = 0;
  for (let index = 0; index < screens.length; index += 1) {
    const overlap = intersectionArea(windowRect, screens[index].frame);
    if (overlap > bestOverlap) {
      bestOverlap = overlap;
      bestIndex = index;
    }
  }
  if (bestIndex >= 0) return bestIndex;

  const windowCenter = rectCenter(windowRect);
  let nearestIndex = 0;
  let bestDistance = Number.POSITIVE_INFINITY;
  for (let index = 0; index < screens.length; index += 1) {
    const screenCenter = rectCenter(screens[index].frame);
    const deltaX = windowCenter.centerX - screenCenter.centerX;
    const deltaY = windowCenter.centerY - screenCenter.centerY;
    const distance = deltaX * deltaX + deltaY * deltaY;
    if (distance < bestDistance) {
      bestDistance = distance;
      nearestIndex = index;
    }
  }
  return nearestIndex;
}

export function snapCoordinate(value: number, scaleFactor: number): number {
  const scale = effectiveScaleFactor(scaleFactor);
  if (Math.abs(scale - 1) < Number.EPSILON) return Math.trunc(value);
  const base = Math.trunc(value);
  let best = base;
  let bestError = Number.POSITIVE_INFINITY;
  for (let candidate = base - 1; candidate <= base + 1; candidate += 1) {
    const device = candidate * scale;
    const fraction = Math.abs(device - Math.round(device));
    const error = fraction * 1000 + Math.abs(candidate - base);
    if (error < bestError) {
      bestError = error;
      best = candidate;
    }
  }
  return best;
}

export function snapRectToScale(rect: LayoutRect, scaleFactor: number): LayoutRect {
  const snappedX = snapCoordinate(rect.x, scaleFactor);
  const snappedY = snapCoordinate(rect.y, scaleFactor);
  const snappedRight = Math.max(snappedX + 1, snapCoordinate(rect.x + rect.width, scaleFactor));
  const snappedBottom = Math.max(snappedY + 1, snapCoordinate(rect.y + rect.height, scaleFactor));
  return {
    x: snappedX,
    y: snappedY,
    width: snappedRight - snappedX,
    height: snappedBottom - snappedY,
  };
}

export function clampRectToArea(rect: LayoutRect, area: LayoutRect): LayoutRect {
  const width = Math.max(1, Math.min(rect.width, area.width));
  const height = Math.max(1, Math.min(rect.height, area.height));
  const maxX = Math.max(area.x, area.x + area.width - width);
  const maxY = Math.max(area.y, area.y + area.height - height);
  const clampedX = Math.min(Math.max(rect.x, area.x), maxX);
  const clampedY = Math.min(Math.max(rect.y, area.y), maxY);
  return { x: clampedX, y: clampedY, width, height };
}

export function toPhysicalRect(logical: LayoutRect, scaleFactor: number): LayoutRect {
  const scale = effectiveScaleFactor(scaleFactor);
  const left = Math.round(logical.x * scale);
  const top = Math.round(logical.y * scale);
  const right = Math.round((logical.x + logical.width) * scale);
  const bottom = Math.round((logical.y + logical.height) * scale);
  return {
    x: left,
    y: top,
    width: Math.max(1, right - left),
    height: Math.max(1, bottom - top),
  };
}

export function applyInsets(area: LayoutRect, insets: LayoutInsets): LayoutRect {
  const padLeft = Math.max(0, Math.trunc(insets.left));
  const padTop = Math.max(0, Math.trunc(insets.top));
  const padRight = Math.max(0, Math.trunc(insets.right));
  const padBottom = Math.max(0, Math.trunc(insets.bottom));
  const left = area.x + padLeft;
  const top = area.y + padTop;
  const right = area.x + area.width - padRight;
  const bottom = area.y + area.height - padBottom;
  return {
    x: left,
    y: top,
    width: Math.max(1, right - left),
    height: Math.max(1, bottom - top),
  };
}

function splitTwo(length: number): [number, number] {
  const second = Math.floor(length / 2);
  const first = length - second;
  return [Math.max(1, first), Math.max(1, second)];
}

function splitThree(length: number): [number, number, number] {
  const base = Math.floor(length / 3);
  const remainder = length % 3;
  const first = base + (remainder > 0 ? 1 : 0);
  const second = base + (remainder > 1 ? 1 : 0);
  const third = base;
  return [Math.max(1, first), Math.max(1, second), Math.max(1, third)];
}

function freeSpaceRatio(position: number, areaStart: number, areaLength: number, windowLength: number): number {
  const free = areaLength - windowLength;
  if (free <= 0) return 0;
  const offset = position - areaStart;
  return Math.min(1, Math.max(0, offset / free));
}

function moveWindowToScreen(target: DisplayScreen, source: DisplayScreen, windowRect: LayoutRect): LayoutRect {
  const sourceArea = usableWorkArea(source);
  const targetArea = usableWorkArea(target);
  const width = Math.max(1, Math.min(windowRect.width, targetArea.width));
  const height = Math.max(1, Math.min(windowRect.height, targetArea.height));
  if (isEmptyRect(sourceArea) || isEmptyRect(targetArea)) {
    return {
      x: targetArea.x + Math.floor((targetArea.width - width) / 2),
      y: targetArea.y + Math.floor((targetArea.height - height) / 2),
      width,
      height,
    };
  }
  const freeX = targetArea.width - width;
  const freeY = targetArea.height - height;
  const offsetX = freeSpaceRatio(windowRect.x, sourceArea.x, sourceArea.width, width) * freeX;
  const offsetY = freeSpaceRatio(windowRect.y, sourceArea.y, sourceArea.height, height) * freeY;
  return {
    x: targetArea.x + Math.round(offsetX),
    y: targetArea.y + Math.round(offsetY),
    width,
    height,
  };
}

function cycleScreenIndex(count: number, current: number, step: number): number {
  if (count <= 0) return 0;
  return (((current + step) % count) + count) % count;
}

function tileOnArea(area: LayoutRect, commandId: LayoutCommandId, insets: LayoutInsets): LayoutRect {
  const inner = applyInsets(area, insets);
  const [leftWidth, rightWidth] = splitTwo(inner.width);
  const [topHeight, bottomHeight] = splitTwo(inner.height);
  const [firstThird, secondThird, thirdThird] = splitThree(inner.width);
  const rightX = inner.x + inner.width - rightWidth;
  const bottomY = inner.y + inner.height - bottomHeight;

  switch (commandId) {
    case "window.left-half":
      return { x: inner.x, y: inner.y, width: leftWidth, height: inner.height };
    case "window.right-half":
      return { x: rightX, y: inner.y, width: rightWidth, height: inner.height };
    case "window.top-half":
      return { x: inner.x, y: inner.y, width: inner.width, height: topHeight };
    case "window.bottom-half":
      return { x: inner.x, y: bottomY, width: inner.width, height: bottomHeight };
    case "window.top-left-quarter":
      return { x: inner.x, y: inner.y, width: leftWidth, height: topHeight };
    case "window.top-right-quarter":
      return { x: rightX, y: inner.y, width: rightWidth, height: topHeight };
    case "window.bottom-left-quarter":
      return { x: inner.x, y: bottomY, width: leftWidth, height: bottomHeight };
    case "window.bottom-right-quarter":
      return { x: rightX, y: bottomY, width: rightWidth, height: bottomHeight };
    case "window.left-third":
      return { x: inner.x, y: inner.y, width: firstThird, height: inner.height };
    case "window.center-third":
      return { x: inner.x + firstThird, y: inner.y, width: secondThird, height: inner.height };
    case "window.right-third":
      return { x: inner.x + inner.width - thirdThird, y: inner.y, width: thirdThird, height: inner.height };
    case "window.first-two-thirds":
      return { x: inner.x, y: inner.y, width: firstThird + secondThird, height: inner.height };
    case "window.last-two-thirds":
      return { x: inner.x + firstThird, y: inner.y, width: secondThird + thirdThird, height: inner.height };
    case "window.almost-maximize": {
      const width = Math.max(1, Math.round(inner.width * 0.9));
      const height = Math.max(1, Math.round(inner.height * 0.9));
      return {
        x: inner.x + Math.floor((inner.width - width) / 2),
        y: inner.y + Math.floor((inner.height - height) / 2),
        width,
        height,
      };
    }
    case "window.maximize":
    default:
      return inner;
  }
}

function scaleAroundCenter(area: LayoutRect, windowRect: LayoutRect, factor: number): LayoutRect {
  const minWidth = Math.max(1, Math.min(200, area.width));
  const minHeight = Math.max(1, Math.min(150, area.height));
  const width = Math.max(minWidth, Math.min(area.width, Math.round(windowRect.width * factor)));
  const height = Math.max(minHeight, Math.min(area.height, Math.round(windowRect.height * factor)));
  const centerX = windowRect.x + Math.round(windowRect.width / 2);
  const centerY = windowRect.y + Math.round(windowRect.height / 2);
  return clampRectToArea(
    {
      x: centerX - Math.floor(width / 2),
      y: centerY - Math.floor(height / 2),
      width,
      height,
    },
    area,
  );
}

export function computeLayoutRect(
  screens: DisplayScreen[],
  windowRect: LayoutRect,
  commandId: LayoutCommandId,
  insets: LayoutInsets = DEFAULT_INSETS,
): LayoutPreviewResult | null {
  const sourceIndex = findScreenIndex(screens, windowRect);
  if (sourceIndex < 0) return null;

  const sourceScreen = screens[sourceIndex];
  let targetIndex = sourceIndex;
  if (commandId === "window.next-screen") {
    targetIndex = cycleScreenIndex(screens.length, sourceIndex, 1);
  } else if (commandId === "window.previous-screen") {
    targetIndex = cycleScreenIndex(screens.length, sourceIndex, -1);
  }
  const targetScreen = screens[targetIndex];
  const targetArea = usableWorkArea(targetScreen);

  let placed: LayoutRect;
  if (targetIndex !== sourceIndex) {
    placed = moveWindowToScreen(targetScreen, sourceScreen, windowRect);
  } else if (commandId === "window.center") {
    const width = Math.max(1, Math.min(windowRect.width, targetArea.width));
    const height = Math.max(1, Math.min(windowRect.height, targetArea.height));
    placed = {
      x: targetArea.x + Math.floor((targetArea.width - width) / 2),
      y: targetArea.y + Math.floor((targetArea.height - height) / 2),
      width,
      height,
    };
  } else if (commandId === "window.maximize-height") {
    const inner = applyInsets(targetArea, insets);
    const width = Math.max(1, Math.min(windowRect.width, inner.width));
    const maxX = inner.x + Math.max(0, inner.width - width);
    const x = Math.max(inner.x, Math.min(windowRect.x, maxX));
    placed = { x, y: inner.y, width, height: inner.height };
  } else if (commandId === "window.larger") {
    placed = scaleAroundCenter(targetArea, windowRect, 1.1);
  } else if (commandId === "window.smaller") {
    placed = scaleAroundCenter(targetArea, windowRect, 0.9);
  } else if (
    commandId === "window.restore" ||
    commandId === "window.next-screen" ||
    commandId === "window.previous-screen"
  ) {
    placed = { ...windowRect };
  } else {
    placed = tileOnArea(targetArea, commandId, insets);
  }

  const scaleFactor = effectiveScaleFactor(targetScreen.scaleFactor);
  const logical = clampRectToArea(snapRectToScale(placed, scaleFactor), targetArea);
  const physical = toPhysicalRect(logical, scaleFactor);
  const withinWorkArea =
    logical.x >= targetArea.x &&
    logical.y >= targetArea.y &&
    logical.x + logical.width <= targetArea.x + targetArea.width &&
    logical.y + logical.height <= targetArea.y + targetArea.height;

  return {
    commandId,
    sourceScreen,
    targetScreen,
    logical,
    physical,
    scaleFactor,
    insets: { ...insets },
    withinWorkArea,
  };
}

function parseShortcutTokens(raw: string): {
  modifiers: (typeof MODIFIER_ORDER)[number][];
  keys: string[];
} {
  const trimmed = typeof raw === "string" ? raw.trim() : "";
  if (trimmed === "") return { modifiers: [], keys: [] };
  const parts = trimmed.split("+").map((segment) => segment.trim()).filter((segment) => segment.length > 0);
  const modifierSet = new Set<(typeof MODIFIER_ORDER)[number]>();
  const keys: string[] = [];

  for (const part of parts) {
    const lowered = part.toLowerCase();
    const modifier = MODIFIER_ALIASES.get(lowered);
    if (modifier) {
      modifierSet.add(modifier);
      continue;
    }
    const aliased = KEY_ALIASES.get(lowered);
    if (aliased) {
      keys.push(aliased);
      continue;
    }
    if (/^f([1-9]|1[0-9]|2[0-4])$/.test(lowered)) {
      keys.push(lowered.toUpperCase());
      continue;
    }
    if (part.length === 1) {
      keys.push(part.toUpperCase());
      continue;
    }
    keys.push(part.charAt(0).toUpperCase() + part.slice(1).toLowerCase());
  }

  const orderedModifiers = MODIFIER_ORDER.filter((modifier) => modifierSet.has(modifier));
  return { modifiers: orderedModifiers, keys };
}

export function normalizeShortcut(raw: string): string {
  const { modifiers, keys } = parseShortcutTokens(raw);
  if (modifiers.length === 0 && keys.length === 0) return "";
  return [...modifiers, ...keys].join("+");
}

export function detectShortcutConflicts(
  commandId: string,
  rawShortcut: string,
  globalHotkeys: string[] = [],
  layoutDrafts: Record<string, string> = {},
): ShortcutCheckResult {
  const raw = typeof rawShortcut === "string" ? rawShortcut.trim() : "";
  if (raw === "") {
    return { raw: "", normalized: "", valid: true, reason: null, conflicts: [] };
  }

  const { modifiers, keys } = parseShortcutTokens(raw);
  const normalized = [...modifiers, ...keys].join("+");
  if (keys.length === 0) {
    return { raw, normalized, valid: false, reason: t("window.shortcut.missingKey"), conflicts: [] };
  }
  if (keys.length > 1) {
    return { raw, normalized, valid: false, reason: t("window.shortcut.singleKey"), conflicts: [] };
  }
  if (modifiers.length === 0) {
    return { raw, normalized, valid: false, reason: t("window.shortcut.missingModifier"), conflicts: [] };
  }

  const conflicts: ShortcutConflict[] = [];
  const seenGlobal = new Set<string>();
  for (const hotkey of globalHotkeys) {
    const candidate = normalizeShortcut(hotkey);
    if (candidate !== "" && candidate === normalized && !seenGlobal.has(candidate)) {
      seenGlobal.add(candidate);
      conflicts.push({
        kind: "global",
        withId: candidate,
        withTitle: t("window.shortcut.globalConflict", { shortcut: candidate }),
        normalized: candidate,
      });
    }
  }

  for (const [otherId, otherRaw] of Object.entries(layoutDrafts)) {
    if (otherId === commandId) continue;
    const candidate = normalizeShortcut(otherRaw);
    if (candidate !== "" && candidate === normalized) {
      conflicts.push({
        kind: "layout",
        withId: otherId,
        withTitle: presetTitle(otherId),
        normalized: candidate,
      });
    }
  }

  return { raw, normalized, valid: true, reason: null, conflicts };
}

export function moveSelectionIndex(current: number, delta: number, count: number): number {
  const total = Number.isFinite(count) ? Math.trunc(count) : 0;
  if (total <= 0) return 0;
  const base = Number.isFinite(current) ? Math.trunc(current) : 0;
  const step = Number.isFinite(delta) ? Math.trunc(delta) : 0;
  return Math.min(total - 1, Math.max(0, base + step));
}

export function handleLayoutKeyDown(key: string, currentIndex: number, count: number): LayoutKeyAction {
  const total = Number.isFinite(count) ? Math.trunc(count) : 0;
  const clamped = moveSelectionIndex(currentIndex, 0, total);
  switch (key) {
    case "ArrowDown":
      return { nextIndex: moveSelectionIndex(clamped, 1, total), action: "move" };
    case "ArrowUp":
      return { nextIndex: moveSelectionIndex(clamped, -1, total), action: "move" };
    case "Home":
      return { nextIndex: 0, action: "move" };
    case "End":
      return { nextIndex: total > 0 ? total - 1 : 0, action: "move" };
    case "Enter":
      return { nextIndex: clamped, action: total > 0 ? "apply" : "none" };
    case "Escape":
      return { nextIndex: clamped, action: "back" };
    default:
      return { nextIndex: clamped, action: "none" };
  }
}

function formatRect(rect: LayoutRect): string {
  return `(${rect.x}, ${rect.y}) · ${rect.width} × ${rect.height}`;
}

export function WindowLayoutView(props: WindowLayoutViewProps) {
  const {
    enabled,
    query = "",
    groupFilter = "all",
    screens = DEFAULT_SCREENS,
    windowRect = DEFAULT_WINDOW_RECT,
    insets = DEFAULT_INSETS,
    selectedIndex,
    globalHotkeys = [],
    shortcutDrafts,
    onSelectIndex,
    onShortcutDraftChange,
    onPreviewCommand,
    onBack,
    className,
  } = props;

  const [internalIndex, setInternalIndex] = useState(0);
  const [internalDrafts, setInternalDrafts] = useState<Record<string, string>>({});

  const allPresets = layoutPresets();
  const presets = filterLayoutPresets(allPresets, query, groupFilter);
  const activeIndex = moveSelectionIndex(selectedIndex ?? internalIndex, 0, presets.length);
  const activePreset = presets[activeIndex] ?? null;
  const drafts = shortcutDrafts ?? internalDrafts;

  const preview = useMemo(
    () =>
      enabled === true && activePreset
        ? computeLayoutRect(screens, windowRect, activePreset.id, insets)
        : null,
    [enabled, screens, windowRect, activePreset, insets],
  );

  const shortcutChecks = useMemo(() => {
    const checks = new Map<string, ShortcutCheckResult>();
    if (enabled !== true) return checks;
    for (const preset of allPresets) {
      checks.set(
        preset.id,
        detectShortcutConflicts(preset.id, drafts[preset.id] ?? "", globalHotkeys, drafts),
      );
    }
    return checks;
  }, [enabled, allPresets, drafts, globalHotkeys]);

  if (!isPreviewEnabled(enabled)) {
    return (
      <section className={className ? `rounded-panel border border-border bg-elevated/60 p-3.5 shadow-sm ${className}` : "rounded-panel border border-border bg-elevated/60 p-3.5 shadow-sm"} aria-label={t("window.preview.aria")}>
        <EmptyState
          artwork="layout"
          title={t("window.preview.disabledTitle")}
          hint={t("window.preview.disabledHint")}
        />
      </section>
    );
  }

  if (!activePreset) {
    return (
      <section className={className ? `space-y-3 rounded-panel border border-border bg-elevated/60 p-3.5 shadow-sm ${className}` : "space-y-3 rounded-panel border border-border bg-elevated/60 p-3.5 shadow-sm"} aria-label={t("window.preview.simAria")}>
        <div className="flex items-center gap-2">
          <span className="text-[12px] text-muted-foreground">
            {t("window.preview.banner", { count: screens.length })}
          </span>
        </div>
        <EmptyState
          artwork="layout"
          title={t("window.preview.emptyTitle")}
          hint={t("window.preview.emptyHint")}
        />
      </section>
    );
  }

  const activeCheck = shortcutChecks.get(activePreset.id) ?? {
    raw: "",
    normalized: "",
    valid: true,
    reason: null,
    conflicts: [],
  };

  function selectRow(nextIndex: number) {
    const bounded = moveSelectionIndex(nextIndex, 0, presets.length);
    if (selectedIndex === undefined) setInternalIndex(bounded);
    onSelectIndex?.(bounded);
  }

  function applyRow(index: number) {
    const preset = presets[moveSelectionIndex(index, 0, presets.length)];
    const result = computeLayoutRect(screens, windowRect, preset.id, insets);
    if (result) onPreviewCommand?.(result);
  }

  function updateDraft(commandId: LayoutCommandId, value: string) {
    if (shortcutDrafts === undefined) {
      setInternalDrafts((previous) => ({ ...previous, [commandId]: value }));
    }
    onShortcutDraftChange?.(commandId, value);
  }

  function handleKeyDown(event: KeyboardEvent<HTMLElement>) {
    if (event.nativeEvent?.isComposing || event.keyCode === 229) return;
    if (event.target instanceof HTMLInputElement) {
      if (event.key === "Escape") {
        event.preventDefault();
        event.stopPropagation?.();
        onBack?.();
      }
      return;
    }
    if (event.metaKey || event.ctrlKey || event.altKey || event.shiftKey) return;
    const outcome = handleLayoutKeyDown(event.key, activeIndex, presets.length);
    if (outcome.action === "move") {
      event.preventDefault();
      event.stopPropagation?.();
      selectRow(outcome.nextIndex);
    } else if (outcome.action === "apply") {
      event.preventDefault();
      event.stopPropagation?.();
      applyRow(outcome.nextIndex);
    } else if (outcome.action === "back") {
      event.preventDefault();
      event.stopPropagation?.();
      onBack?.();
    }
  }

  return (
    <section
      className={className ? `space-y-3 rounded-panel border border-border bg-elevated/60 p-3.5 shadow-sm ${className}` : "space-y-3 rounded-panel border border-border bg-elevated/60 p-3.5 shadow-sm"}
      aria-label={t("window.preview.simAria")}
      onKeyDown={handleKeyDown}
    >
      <div className="flex items-center gap-2">
        <span className="text-[12px] text-muted-foreground">
          {t("window.preview.banner", { count: screens.length })}
        </span>
      </div>

      <ul className="results" role="listbox" aria-label={t("window.preview.presetsAria")} tabIndex={0}>
        {presets.map((preset, index) => {
          const isSelected = index === activeIndex;
          const check = shortcutChecks.get(preset.id);
          const hasConflict = Boolean(check && check.conflicts.length > 0);
          const isInvalid = Boolean(check && !check.valid);
          const draftText = drafts[preset.id] ?? "";
          return (
            <li
              key={preset.id}
              className={isSelected ? "row selected" : "row"}
              data-index={index}
              role="option"
              aria-selected={isSelected}
              onMouseEnter={() => selectRow(index)}
              onClick={() => {
                selectRow(index);
                applyRow(index);
              }}
            >
              <WindowLayoutGlyph commandId={preset.id} />
              <div className="row-main">
                <span className="row-title">{preset.title}</span>
                <span className="row-subtitle">{preset.description}</span>
              </div>
              <span className="row-kind">
                {hasConflict
                  ? t("window.preview.conflict")
                  : isInvalid
                    ? t("window.preview.invalid")
                    : check?.normalized || (draftText.trim() ? draftText : t("window.preview.unset"))}
              </span>
            </li>
          );
        })}
      </ul>

      <div className="detail" aria-label={t("window.preview.detailAria")}>
        <div className="detail-title">
          {t("window.preview.detailTitle", { title: activePreset.title })}
        </div>
        {preview ? (
          <div className="detail-body">
            <p>
              {t("window.preview.targetScreen", {
                name: preview.targetScreen.name,
                scale: preview.scaleFactor,
              })}
            </p>
            <p>{t("window.preview.logical", { rect: formatRect(preview.logical) })}</p>
            <p>{t("window.preview.physical", { rect: formatRect(preview.physical) })}</p>
            <p>
              {t("window.preview.bounds", { frame: formatRect(preview.targetScreen.frame) })}
              {formatRect(usableWorkArea(preview.targetScreen))}
            </p>
            <p>
              {t("window.preview.workAreaCheck", {
                status: preview.withinWorkArea
                  ? t("window.preview.within")
                  : t("window.preview.outside"),
              })}
            </p>
          </div>
        ) : (
          <p className="text-[12px] text-muted-foreground">{t("window.preview.noScreen")}</p>
        )}
      </div>

      <div className="flex items-center gap-2">
        <label htmlFor={`layout-shortcut-${activePreset.id}`}>
          {t("window.preview.draftLabel", { title: activePreset.title })}
        </label>
        <input
          id={`layout-shortcut-${activePreset.id}`}
          type="text"
          placeholder={t("window.preview.draftPlaceholder")}
          value={drafts[activePreset.id] ?? ""}
          onChange={(event) => updateDraft(activePreset.id, event.target.value)}
        />
        <Button variant="secondary" size="sm" type="button" onClick={() => applyRow(activeIndex)}>
          {t("window.preview.applyBtn")}
        </Button>
      </div>

      {activeCheck.normalized && activeCheck.valid ? (
        <p className="text-[12px] text-muted-foreground">
          {t("window.preview.normalized", { shortcut: activeCheck.normalized })}
        </p>
      ) : null}
      {!activeCheck.valid && activeCheck.reason ? (
        <p className="rounded-control border border-destructive/30 bg-destructive/10 px-3 py-2 text-[12px] text-destructive" role="alert">
          {t("window.preview.invalidReason", { reason: activeCheck.reason })}
        </p>
      ) : null}
      {activeCheck.conflicts.length > 0 ? (
        <p className="rounded-control border border-destructive/30 bg-destructive/10 px-3 py-2 text-[12px] text-destructive" role="alert">
          {t("window.preview.conflictWith", {
            conflicts: activeCheck.conflicts.map((conflict) => conflict.withTitle).join("、"),
          })}
        </p>
      ) : null}
    </section>
  );
}
