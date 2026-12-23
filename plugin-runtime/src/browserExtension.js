// Standalone browser extension bridge for plugin-runtime.
// Wire into plugin-runtime/src/api.js via createBrowserExtensionBridge(hostCall, unsupported).

export function createBrowserExtensionBridge(hostCall, unsupported) {
  async function getTabs() {
    const result = await hostCall("BrowserExtension", "getTabs", []);
    return Array.isArray(result) ? result : [];
  }

  async function getFrontmostBrowserTab() {
    const result = await hostCall("BrowserExtension", "getFrontmostTab", []);
    return result ?? null;
  }

  const BrowserExtension = Object.freeze({
    getContent: () => unsupported("BrowserExtension.getContent"),
    getTabs,
  });

  return {
    BrowserExtension,
    getFrontmostBrowserTab,
  };
}
