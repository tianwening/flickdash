"use strict";

const {
  BrowserExtension,
  WindowManagement,
  getFrontmostBrowserTab,
  getSelectedFinderItems,
  getSelectedText,
} = require("@raycast/api");

function assertThrowsCode(fn, expectedCode) {
  let caught = null;
  try {
    fn();
  } catch (error) {
    caught = error;
  }
  if (!caught || !String(caught.message).includes(expectedCode)) {
    throw new Error(`expected ${expectedCode}`);
  }
}

async function checkHostCapabilities() {
  await getSelectedText();
  await getSelectedFinderItems();
  await getFrontmostBrowserTab();
  const tabs = await BrowserExtension.getTabs();
  if (!Array.isArray(tabs)) {
    throw new Error("expected tabs array");
  }
  await WindowManagement.getWindowsOnActiveDesktop();
  await WindowManagement.getActiveWindow();
  assertThrowsCode(
    () => WindowManagement.setWindowBounds(0, { x: 0, y: 0, width: 100, height: 100 }),
    "error.window.invalid_window_id",
  );
  assertThrowsCode(
    () => WindowManagement.setWindowBounds(1, { x: 0, y: 0, width: 0, height: 100 }),
    "error.window.invalid_rect",
  );
  await WindowManagement.setWindowBounds(1, { x: 10, y: 20, width: 800, height: 600 });
}

module.exports = { default: checkHostCapabilities };
