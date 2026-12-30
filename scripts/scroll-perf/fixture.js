// Synthetic Tauri IPC fixture for the scroll benchmark. It mirrors the data
// shapes used by scripts/home-browser.mjs but always supplies large lists.
(() => {
  const platform = "macos";
  localStorage.setItem("flickdash.onboardingCompleted", "1");
  const callbacks = new Map();
  const listeners = new Map();
  let next = 0;
  window.emit = (event, payload) =>
    listeners.get(event)?.forEach((id) => callbacks.get(id)?.({ event, payload }));
  window.ready = [];
  window.icons = 0;
  window.calls = [];

  const n = 10000;
  window.items = Array.from({ length: n }, (_, i) => {
    const k = (i * 7919 + 42) % n;
    return {
      id: "app:fixture." + k,
      kind: "app",
      title: "Tool " + String(k).padStart(5, "0"),
      subtitle: null,
      positions: [],
    };
  }).sort((a, b) => (a.title < b.title ? -1 : 1));
  window.favs = window.items.slice(0, 80).map((x) => x.id);
  window.wire = JSON.stringify(window.items);
  window.decode = [];
  window.fetchRows = async ({ query }) => {
    const start = performance.now();
    const rows = JSON.parse(window.wire);
    window.decode.push(performance.now() - start);
    if (rows.length) rows[0].title += query;
    return rows;
  };

  const now = Math.floor(Date.now() / 1000);
  window.files = Array.from({ length: 10000 }, (_, i) => {
    const name = `report-${String(i).padStart(5, "0")}.txt`;
    return {
      name,
      path: `/fixture/reports/${name}`,
      isDir: false,
      subtitle: "/fixture/reports",
      size: 1024 + i,
      modified: now - i * 3600,
    };
  });
  window.searchFilesFixture = ({ query }) => {
    if (!query) return window.files;
    const needle = query.toLowerCase();
    return window.files.filter((row) => row.name.toLowerCase().includes(needle));
  };

  window.bookmarksFixture = Array.from({ length: 5000 }, (_, i) => ({
    bookmark: {
      id: "bookmark-" + i,
      browser: i % 2 ? "chrome" : "safari",
      profile: "Default",
      title: "Bookmark " + String(i).padStart(5, "0"),
      url: "https://example.test/" + i,
      folder_path: "Dev",
      date_added: null,
    },
    score: 5000 - i,
    domain: "example.test",
  }));
  window.tabsFixture = Array.from({ length: 2000 }, (_, i) => ({
    hostId: "host-1",
    browser: "chrome",
    id: i,
    windowId: 1 + (i % 50),
    title: "Tab " + String(i).padStart(5, "0"),
    url: "https://site" + (i % 20) + ".test/page/" + i,
    domain: "site" + (i % 20) + ".test",
    active: i === 0,
    faviconUrl: null,
  }));
  window.windowsFixture = Array.from({ length: 5000 }, (_, i) => ({
    id: "win-" + i,
    title: "Window " + String(i).padStart(5, "0"),
    appName: "App " + (i % 20),
    minimized: i % 3 === 0,
    screenId: 1 + (i % 2),
    screenIndex: 1 + (i % 2),
    screenPrimary: i % 2 === 0,
  }));
  window.workspacesFixture = Array.from({ length: 2000 }, (_, i) => ({
    id: "ws-" + i,
    name: "Workspace " + String(i).padStart(5, "0"),
    windowCount: 1 + (i % 7),
  }));
  window.contentsFixture = Array.from({ length: 5000 }, (_, i) => ({
    path: "/docs/report-" + String(i).padStart(5, "0") + ".pdf",
    name: "report-" + String(i).padStart(5, "0") + ".pdf",
    isDir: false,
    subtitle: "/docs",
    size: 10 + i,
    modified: null,
    depth: 0,
  }));
  window.screenshotsFixture = {
    rows: Array.from({ length: 3000 }, (_, i) => ({
      name: "shot-" + String(i).padStart(5, "0") + ".png",
      path: "/shots/shot-" + String(i).padStart(5, "0") + ".png",
      modified: 1 + i,
      size: 20 + i,
      matchText: "invoice " + i,
    })),
    ocrAvailable: true,
    indexing: false,
  };

  window.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener() {} };
  window.__TAURI_INTERNALS__ = {
    transformCallback(fn) {
      callbacks.set(++next, fn);
      return next;
    },
    unregisterCallback(id) {
      callbacks.delete(id);
    },
    async invoke(cmd, args = {}) {
      switch (cmd) {
        case "plugin:event|listen":
          listeners.set(args.event, [...(listeners.get(args.event) || []), args.handler]);
          return args.handler;
        case "settings_get":
          return null;
        case "shown_generation":
          return 1;
        case "report_ready":
          window.ready.push({ generation: args.generation, ok: args.ready, at: performance.now() });
          return null;
        case "diagnostics":
          return { platform };
        case "panel_material":
        case "panel_material_apply":
          return { effective: "solid" };
        case "tools_status":
          return { memory: true, files: window.files.length, layouts: [] };
        case "favorites_list":
          return window.favs;
        case "search":
          return window.fetchRows(args);
        case "file_search":
        {
          const list = window.searchFilesFixture(args);
          if (!Array.isArray(list)) return list;
          if (args?.home === "preview") {
            return { rows: list.slice(0, 8), total: null, nextCursor: null, revision: 1, stale: false };
          }
          const offset =
            typeof args?.cursor === "string" && args.cursor.startsWith("v1.1.")
              ? Number(args.cursor.slice(5)) || 0
              : 0;
          const limit = Math.max(1, Math.min(200, Number(args?.limit) || 100));
          const end = Math.min(list.length, offset + limit);
          return {
            rows: list.slice(offset, end),
            total: list.length,
            nextCursor: end < list.length ? `v1.1.${end}` : null,
            revision: 1,
            stale: false,
          };
        }
        case "file_preview_image":
        case "file_preview_text":
        case "file_preview_document":
        case "file_video_poster":
          return null;
        case "command_icon":
          window.icons++;
          return "data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' width='24' height='24'/%3E";
        case "command_details":
        case "favicon_fetch":
          return null;
        case "clip_history":
          return [];
        case "bookmarks_search":
          return window.bookmarksFixture;
        case "browser_tabs_search":
          return window.tabsFixture;
        case "window_search":
          return window.windowsFixture;
        case "window_layout_screens":
          return [];
        case "workspace_list":
          return window.workspacesFixture;
        case "file_content_search":
          return window.contentsFixture;
        case "screenshots_search":
          return window.screenshotsFixture;
        case "bookmark_open":
        case "clip_write":
        case "clip_write_and_paste":
        case "clip_restore_and_paste":
        case "link_add":
        case "window_activate":
        case "window_minimize":
        case "workspace_restore":
        case "workspace_remove":
        case "file_open":
        case "file_reveal":
        case "favorites_reorder":
          window.calls.push({ cmd, args });
          return null;
        case "activate":
          window.calls.push({ cmd, args });
          return { hidden: false, kind: "app" };
        default:
          return [];
      }
    },
  };
})();
