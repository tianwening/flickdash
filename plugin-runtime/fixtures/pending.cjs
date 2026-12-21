// Fixture whose handler waits for a host call that the harness never answers,
// so a `stop` has to settle the pending promise instead of leaking a rejection.
"use strict";

const { createElement: h } = require("react");
const { Action, ActionPanel, List, showHUD } = require("@raycast/api");

function Pending() {
  return h(
    List,
    null,
    h(
      List.Item,
      {
        title: "Pending",
        actions: h(
          ActionPanel,
          null,
          h(Action, {
            title: "Await host",
            onAction: async () => {
              await showHUD("never answered");
              await showHUD("second step");
            },
          }),
        ),
      },
    ),
  );
}

module.exports = { default: Pending };
