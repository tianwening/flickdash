"use strict";

const { createElement: h } = require("react");
const { MenuBarExtra, showToast } = require("@raycast/api");

function StatusMenuBar() {
  return h(
    MenuBarExtra,
    { title: "Compat", tooltip: "Compatibility Menu Bar Fixture" },
    h(
      MenuBarExtra.Section,
      { title: "Actions" },
      h(MenuBarExtra.Item, {
        title: "Refresh Status",
        onAction: () =>
          showToast({ style: "info", title: "MenuBarExtra refreshed" }),
      }),
    ),
    h(MenuBarExtra.Separator),
    h(
      MenuBarExtra.Submenu,
      { title: "More" },
      h(MenuBarExtra.Item, {
        title: "Ping",
        onAction: () => showToast({ style: "success", title: "Pong" }),
      }),
    ),
  );
}

module.exports = { default: StatusMenuBar };
