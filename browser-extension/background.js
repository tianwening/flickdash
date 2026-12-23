const NATIVE_HOST = "dev.flickdash.tabs";
const api = typeof browser !== "undefined" ? browser : chrome;

let port = null;

function connect() {
  if (!api?.runtime?.connectNative) return;
  port = api.runtime.connectNative(NATIVE_HOST);
  port.onMessage.addListener(async (msg) => {
    if (!msg || typeof msg.id !== "string") return;
    try {
      if (msg.method === "listTabs") {
        const tabs = await api.tabs.query({});
        const payload = tabs.map((tab) => ({
          id: tab.id,
          windowId: tab.windowId,
          title: tab.title || "",
          url: tab.url || "",
          active: Boolean(tab.active),
        }));
        port.postMessage({ id: msg.id, ok: true, result: payload });
      } else if (msg.method === "activateTab" && typeof msg.tabId === "number") {
        const tab = await api.tabs.update(msg.tabId, { active: true });
        const winId = typeof msg.windowId === "number" ? msg.windowId : tab?.windowId;
        if (typeof winId === "number" && api.windows?.update) {
          await api.windows.update(winId, { focused: true });
        }
        port.postMessage({ id: msg.id, ok: true, result: null });
      } else if (msg.method === "closeTab" && typeof msg.tabId === "number") {
        await api.tabs.remove(msg.tabId);
        port.postMessage({ id: msg.id, ok: true, result: null });
      } else {
        port.postMessage({ id: msg.id, ok: false, error: "unsupported method" });
      }
    } catch (err) {
      port.postMessage({ id: msg.id, ok: false, error: String(err) });
    }
  });
  port.onDisconnect.addListener(() => {
    port = null;
  });
}

connect();
