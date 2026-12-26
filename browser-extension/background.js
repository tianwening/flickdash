const NATIVE_HOST = "dev.flickdash.tabs";
const api = typeof browser !== "undefined" ? browser : chrome;

let port = null;
let reconnectTimer = null;
let reconnectDelayMs = 2000;

const MAX_RECONNECT_DELAY_MS = 30000;

function detectBrowser() {
  const ua = (typeof navigator !== "undefined" && navigator.userAgent) || "";
  if (/Firefox\//i.test(ua)) return { browser: "firefox", version: matchVersion(ua, /Firefox\/([\d.]+)/i) };
  if (/Edg\//i.test(ua)) return { browser: "edge", version: matchVersion(ua, /Edg\/([\d.]+)/i) };
  if (/Vivaldi\//i.test(ua)) return { browser: "vivaldi", version: matchVersion(ua, /Vivaldi\/([\d.]+)/i) };
  if (/Brave/i.test(ua)) return { browser: "brave", version: matchVersion(ua, /Chrome\/([\d.]+)/i) };
  if (/Arc\//i.test(ua)) return { browser: "arc", version: matchVersion(ua, /Chrome\/([\d.]+)/i) };
  if (/Chrome\//i.test(ua)) return { browser: "chrome", version: matchVersion(ua, /Chrome\/([\d.]+)/i) };
  return { browser: "unknown", version: null };
}

function matchVersion(ua, pattern) {
  const match = ua.match(pattern);
  return match ? match[1] : null;
}

async function sendHello(targetPort) {
  const detected = detectBrowser();
  let browser = detected.browser;
  let version = detected.version;
  if (typeof api?.runtime?.getBrowserInfo === "function") {
    try {
      const info = await api.runtime.getBrowserInfo();
      if (info?.name) browser = String(info.name).toLowerCase();
      if (info?.version) version = String(info.version);
    } catch (_err) {
      // Fall back to user agent detection.
    }
  }
  const hello = {
    type: "hello",
    browser,
    extensionId: api?.runtime?.id || undefined,
  };
  if (version) hello.version = version;
  try {
    targetPort.postMessage(hello);
  } catch (_err) {
    // The port may already be closing.
  }
}

function scheduleReconnect() {
  if (reconnectTimer !== null) return;
  const delay = reconnectDelayMs;
  reconnectDelayMs = Math.min(reconnectDelayMs * 2, MAX_RECONNECT_DELAY_MS);
  reconnectTimer = setTimeout(() => {
    reconnectTimer = null;
    connect();
  }, delay);
}

function connect() {
  if (port !== null) return;
  if (!api?.runtime?.connectNative) return;
  try {
    port = api.runtime.connectNative(NATIVE_HOST);
  } catch (_err) {
    port = null;
    scheduleReconnect();
    return;
  }
  reconnectDelayMs = 2000;
  void sendHello(port);

  port.onMessage.addListener(async (msg) => {
    if (!msg || msg.type !== "request" || typeof msg.id !== "string") return;
    const activePort = port;
    if (!activePort) return;
    try {
      if (msg.method === "listTabs") {
        const tabs = await api.tabs.query({});
        const focusedWindowId = await focusedWindow();
        const payload = tabs.map((tab) => {
          const item = {
            id: tab.id,
            windowId: tab.windowId ?? 0,
            title: tab.title || "",
            url: tab.url || "",
            // A tab is "active" for the host when it is the tab of the window
            // the user is looking at. Several windows can have an active tab,
            // so the focused window decides which one counts.
            active:
              Boolean(tab.active) &&
              (focusedWindowId === null || tab.windowId === focusedWindowId),
          };
          if (typeof tab.favIconUrl === "string" && tab.favIconUrl.length > 0) {
            item.faviconUrl = tab.favIconUrl;
          }
          return item;
        });
        activePort.postMessage({ type: "response", id: msg.id, ok: true, result: payload });
      } else if (msg.method === "activateTab" && typeof msg.tabId === "number") {
        const tab = await api.tabs.update(msg.tabId, { active: true });
        const winId = typeof msg.windowId === "number" ? msg.windowId : tab?.windowId;
        if (typeof winId === "number" && api.windows?.update) {
          await api.windows.update(winId, { focused: true });
        }
        activePort.postMessage({ type: "response", id: msg.id, ok: true });
      } else if (msg.method === "closeTab" && typeof msg.tabId === "number") {
        await api.tabs.remove(msg.tabId);
        activePort.postMessage({ type: "response", id: msg.id, ok: true });
      } else {
        activePort.postMessage({
          type: "response",
          id: msg.id,
          ok: false,
          error: "unsupported method",
        });
      }
    } catch (err) {
      activePort.postMessage({
        type: "response",
        id: msg.id,
        ok: false,
        error: String(err),
      });
    }
  });
  port.onDisconnect.addListener(() => {
    port = null;
    scheduleReconnect();
  });
}

//! The window the browser is currently showing.
//!
//! Returns `null` when the browser does not expose its windows, so the host
//! falls back to the active tab of any window.
async function focusedWindow() {
  try {
    const window = await api.windows?.getLastFocused?.();
    return typeof window?.id === "number" ? window.id : null;
  } catch (err) {
    return null;
  }
}

if (api?.tabs?.onActivated?.addListener) {
  api.tabs.onActivated.addListener(() => {
    if (port === null) connect();
  });
}
if (api?.windows?.onFocusChanged?.addListener) {
  api.windows.onFocusChanged.addListener(() => {
    if (port === null) connect();
  });
}

connect();
