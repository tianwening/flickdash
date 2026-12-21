// Fixture whose handler always rejects, to check that one broken session is
// reported as `failed` while the runtime keeps serving other sessions.
"use strict";

const { createElement: h } = require("react");
const { Action, ActionPanel, List } = require("@raycast/api");

function Broken() {
  return h(
    List,
    null,
    h(
      List.Item,
      {
        title: "Boom",
        actions: h(
          ActionPanel,
          null,
          h(Action, {
            title: "Throw",
            onAction: async () => {
              throw new Error("synthetic handler failure");
            },
          }),
          h(Action, {
            title: "Throw synchronously",
            onAction: () => {
              throw new Error("synthetic sync failure");
            },
          }),
        ),
      },
    ),
  );
}

module.exports = { default: Broken };
