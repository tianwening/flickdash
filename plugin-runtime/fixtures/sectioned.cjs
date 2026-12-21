// Fixture with an action inside an `ActionPanel.Section`, so the tests can check
// that a nested action still gets an addressable handler id.
"use strict";

const { createElement: h } = require("react");
const { Action, ActionPanel, Clipboard, List } = require("@raycast/api");

function Sectioned() {
  return h(
    List,
    null,
    h(
      List.Item,
      {
        title: "Sectioned",
        actions: h(
          ActionPanel,
          null,
          h(
            ActionPanel.Section,
            { title: "Group" },
            h(Action, {
              title: "Copy sectioned",
              onAction: () => Clipboard.copy("sectioned"),
            }),
          ),
        ),
      },
    ),
  );
}

module.exports = { default: Sectioned };
