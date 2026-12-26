import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";

import { loadTsx } from "./tsxHarness.mjs";

const source = readFileSync(
  new URL("../components/WindowLayoutView.tsx", import.meta.url),
  "utf8",
);
const i18nMock = await import("../i18n/i18n.ts");
await i18nMock.loadLocale("zh-CN");
const exported = loadTsx("./components/WindowLayoutView.tsx", { "../i18n/i18n": i18nMock });

const {
  WindowLayoutView,
  DEFAULT_SCREENS,
  isPreviewEnabled,
  listLayoutPresets,
  effectiveScaleFactor,
  snapRectToScale,
  toPhysicalRect,
  computeLayoutRect,
  normalizeShortcut,
  detectShortcutConflicts,
  moveSelectionIndex,
  handleLayoutKeyDown,
} = exported;

function renderView(props) {
  return renderToStaticMarkup(createElement(WindowLayoutView, props));
}

const zeroInsets = { left: 0, top: 0, right: 0, bottom: 0 };

test("preview gate stays closed unless enabled is strictly true", () => {
  assert.equal(isPreviewEnabled(true), true);
  for (const candidate of [false, undefined, null, 0, 1, "preview", "true", {}]) {
    assert.equal(isPreviewEnabled(candidate), false);
  }

  const disabledMarkup = renderView({ enabled: false });
  assert.match(disabledMarkup, /窗口布局预览已停用/);
  assert.match(disabledMarkup, /FLICKDASH_WINDOW_LAYOUT=preview/);
  assert.doesNotMatch(disabledMarkup, /<button\b/);
  assert.doesNotMatch(disabledMarkup, /<input\b/);
  assert.doesNotMatch(disabledMarkup, /role="listbox"/);

  const coercedMarkup = renderView({ enabled: "preview" });
  assert.match(coercedMarkup, /窗口布局预览已停用/);
  assert.doesNotMatch(coercedMarkup, /<button\b/);
});

test("enabled preview renders layout options, coordinates, and conflict alerts", () => {
  const markup = renderView({
    enabled: true,
    selectedIndex: 0,
    globalHotkeys: ["Alt+Control+Left"],
    shortcutDrafts: {
      "window.left-half": "ctrl+opt+arrowleft",
      "window.right-half": "alt+ctrl+left",
    },
  });
  assert.match(markup, /模拟预览模式/);
  assert.match(markup, /role="listbox"/);
  assert.match(markup, /逻辑坐标：/);
  assert.match(markup, /物理像素：/);
  assert.match(markup, /显示器边界：/);
  assert.match(markup, /归一化快捷键：Control\+Alt\+Left/);
  assert.match(markup, /快捷键冲突：/);
  assert.match(markup, /全局热键/);
  assert.match(markup, /右半屏/);
});

test("query filters preview presets and shows empty state when nothing matches", () => {
  const matched = renderView({ enabled: true, query: "最大", selectedIndex: 0 });
  assert.match(matched, /最大化/);
  assert.match(matched, /近似最大化/);
  assert.match(matched, /垂直最大化/);
  assert.doesNotMatch(matched, /左半屏/);

  const empty = renderView({ enabled: true, query: "does-not-exist-xyz", selectedIndex: 0 });
  assert.match(empty, /未找到匹配的窗口布局/);
  assert.doesNotMatch(empty, /role="listbox"/);
});

test("layout presets cover halves, quarters, thirds, maximize, center, and screen switches", () => {
  const presets = listLayoutPresets();
  assert.equal(presets.length, 22);
  presets[0].title = "mutated";
  assert.equal(listLayoutPresets()[0].title, "左半屏");

  const single = [
    {
      id: 1,
      name: "Single",
      frame: { x: 0, y: 0, width: 1001, height: 901 },
      workArea: { x: 0, y: 24, width: 1001, height: 877 },
      scaleFactor: 1.0,
      isPrimary: true,
    },
  ];
  const windowRect = { x: 50, y: 50, width: 400, height: 300 };

  const leftHalf = computeLayoutRect(single, windowRect, "window.left-half", zeroInsets);
  const rightHalf = computeLayoutRect(single, windowRect, "window.right-half", zeroInsets);
  assert.equal(leftHalf.logical.width, 501);
  assert.equal(rightHalf.logical.width, 500);
  assert.equal(leftHalf.logical.x + leftHalf.logical.width, rightHalf.logical.x);

  const leftThird = computeLayoutRect(single, windowRect, "window.left-third", zeroInsets);
  const centerThird = computeLayoutRect(single, windowRect, "window.center-third", zeroInsets);
  const rightThird = computeLayoutRect(single, windowRect, "window.right-third", zeroInsets);
  assert.equal(leftThird.logical.width + centerThird.logical.width + rightThird.logical.width, 1001);
  assert.equal(leftThird.logical.x + leftThird.logical.width, centerThird.logical.x);
  assert.equal(centerThird.logical.x + centerThird.logical.width, rightThird.logical.x);

  const maximized = computeLayoutRect(single, windowRect, "window.maximize", zeroInsets);
  assert.deepEqual(maximized.logical, { x: 0, y: 24, width: 1001, height: 877 });

  const almostMax = computeLayoutRect(single, windowRect, "window.almost-maximize", zeroInsets);
  assert.equal(almostMax.withinWorkArea, true);
  assert.equal(almostMax.logical.width, Math.round(1001 * 0.9));
  assert.equal(almostMax.logical.height, Math.round(877 * 0.9));

  const maxHeight = computeLayoutRect(single, windowRect, "window.maximize-height", zeroInsets);
  assert.equal(maxHeight.logical.width, windowRect.width);
  assert.equal(maxHeight.logical.height, 877);

  const firstTwo = computeLayoutRect(single, windowRect, "window.first-two-thirds", zeroInsets);
  const lastTwo = computeLayoutRect(single, windowRect, "window.last-two-thirds", zeroInsets);
  assert.equal(firstTwo.logical.width, leftThird.logical.width + centerThird.logical.width);
  assert.equal(lastTwo.logical.width, centerThird.logical.width + rightThird.logical.width);

  const restored = computeLayoutRect(single, windowRect, "window.restore", zeroInsets);
  assert.deepEqual(restored.logical, windowRect);

  const topRight = computeLayoutRect(single, windowRect, "window.top-right-quarter", {
    left: 10,
    top: 10,
    right: 10,
    bottom: 10,
  });
  assert.equal(topRight.withinWorkArea, true);
  assert.equal(topRight.logical.x + topRight.logical.width, 991);

  const centeredOversized = computeLayoutRect(
    single,
    { x: 0, y: 0, width: 4000, height: 3000 },
    "window.center",
    zeroInsets,
  );
  assert.deepEqual(centeredOversized.logical, { x: 0, y: 24, width: 1001, height: 877 });
});

test("shortcut normalization handles modifier order, aliases, duplicates, and case", () => {
  assert.equal(normalizeShortcut("  shift + cmd + option + ctrl + left "), "Control+Alt+Shift+Command+Left");
  assert.equal(normalizeShortcut("⌘+⌥+⌃+arrowleft"), "Control+Alt+Command+Left");
  assert.equal(normalizeShortcut("CTRL+ctrl+Alt+a"), "Control+Alt+A");
  assert.equal(normalizeShortcut("super+f12"), "Super+F12");
  assert.equal(normalizeShortcut("   "), "");
});

test("shortcut conflict detection catches global and sibling layout conflicts", () => {
  const globalConflict = detectShortcutConflicts(
    "window.left-half",
    "opt+cmd+SPACE",
    ["command + alt + space"],
    {},
  );
  assert.equal(globalConflict.valid, true);
  assert.equal(globalConflict.normalized, "Alt+Command+Space");
  assert.equal(globalConflict.conflicts.length, 1);
  assert.equal(globalConflict.conflicts[0].kind, "global");

  const layoutConflict = detectShortcutConflicts(
    "window.left-half",
    "Alt+Ctrl+Left",
    [],
    {
      "window.left-half": "Alt+Ctrl+Left",
      "window.right-half": "control+option+arrowleft",
    },
  );
  assert.equal(layoutConflict.conflicts.length, 1);
  assert.equal(layoutConflict.conflicts[0].kind, "layout");
  assert.equal(layoutConflict.conflicts[0].withId, "window.right-half");

  assert.equal(detectShortcutConflicts("window.left-half", "Left", [], {}).valid, false);
  assert.equal(detectShortcutConflicts("window.left-half", "Ctrl+Alt", [], {}).valid, false);
  assert.equal(detectShortcutConflicts("window.left-half", "Ctrl+A+B", [], {}).valid, false);
  assert.equal(detectShortcutConflicts("window.left-half", "", ["Ctrl+A"], {}).conflicts.length, 0);
});

test("cross-screen moves preserve relative position and compute DPI physical coordinates", () => {
  const startWindow = { x: 900, y: 400, width: 400, height: 400 };
  const movedNext = computeLayoutRect(DEFAULT_SCREENS, startWindow, "window.next-screen", zeroInsets);
  assert.equal(movedNext.sourceScreen.id, 1);
  assert.equal(movedNext.targetScreen.id, 2);
  assert.equal(movedNext.scaleFactor, 1.0);
  assert.equal(movedNext.withinWorkArea, true);
  assert.deepEqual(movedNext.physical, movedNext.logical);

  const movedPrev = computeLayoutRect(DEFAULT_SCREENS, startWindow, "window.previous-screen", zeroInsets);
  assert.equal(movedPrev.sourceScreen.id, 1);
  assert.equal(movedPrev.targetScreen.id, 3);
  assert.equal(movedPrev.scaleFactor, 1.5);
  assert.equal(movedPrev.withinWorkArea, true);
  assert.equal(Math.abs(movedPrev.logical.x % 2), 0);
  assert.equal(Math.abs(movedPrev.logical.y % 2), 0);
  assert.deepEqual(movedPrev.physical, toPhysicalRect(movedPrev.logical, 1.5));

  const snapped125 = snapRectToScale({ x: 3, y: 3, width: 100, height: 100 }, 1.25);
  assert.equal(snapped125.x % 4, 0);
  assert.equal(snapped125.y % 4, 0);

  assert.equal(effectiveScaleFactor(0), 1);
  assert.equal(effectiveScaleFactor(-2), 1);
  assert.equal(effectiveScaleFactor(Number.NaN), 1);
  assert.equal(computeLayoutRect([], startWindow, "window.left-half"), null);

  const fallbackScreen = [
    {
      id: 9,
      name: "Fallback",
      frame: { x: 0, y: 0, width: 1200, height: 800 },
      workArea: { x: 0, y: 0, width: 0, height: 0 },
      scaleFactor: 2.0,
      isPrimary: true,
    },
  ];
  const fallbackMax = computeLayoutRect(fallbackScreen, startWindow, "window.maximize", zeroInsets);
  assert.deepEqual(fallbackMax.logical, { x: 0, y: 0, width: 1200, height: 800 });
  assert.deepEqual(fallbackMax.physical, { x: 0, y: 0, width: 2400, height: 1600 });
});

test("keyboard navigation respects list boundaries and maps Enter and Escape", () => {
  assert.equal(moveSelectionIndex(0, -1, 5), 0);
  assert.equal(moveSelectionIndex(4, 1, 5), 4);
  assert.equal(moveSelectionIndex(2, 1, 5), 3);
  assert.equal(moveSelectionIndex(10, 0, 5), 4);
  assert.equal(moveSelectionIndex(3, -1, 0), 0);

  assert.deepEqual(handleLayoutKeyDown("ArrowUp", 0, 5), { nextIndex: 0, action: "move" });
  assert.deepEqual(handleLayoutKeyDown("ArrowDown", 4, 5), { nextIndex: 4, action: "move" });
  assert.deepEqual(handleLayoutKeyDown("ArrowDown", 1, 5), { nextIndex: 2, action: "move" });
  assert.deepEqual(handleLayoutKeyDown("Home", 3, 5), { nextIndex: 0, action: "move" });
  assert.deepEqual(handleLayoutKeyDown("End", 1, 5), { nextIndex: 4, action: "move" });
  assert.deepEqual(handleLayoutKeyDown("Enter", 2, 5), { nextIndex: 2, action: "apply" });
  assert.deepEqual(handleLayoutKeyDown("Enter", 0, 0), { nextIndex: 0, action: "none" });
  assert.deepEqual(handleLayoutKeyDown("Escape", 2, 5), { nextIndex: 2, action: "back" });
  assert.deepEqual(handleLayoutKeyDown("KeyA", 2, 5), { nextIndex: 2, action: "none" });
});
