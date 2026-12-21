// Fixture with a search handler and an action that echoes its arguments, so the
// tests can check that `dispatch` forwards the `args` list of the host message
// to the handler. This is how a typed query reaches `onSearchTextChange`.
"use strict";

const { createElement: h, useState } = require("react");
const { Action, ActionPanel, List, showHUD } = require("@raycast/api");

function Search() {
  const [text, setText] = useState("");
  const [echo, setEcho] = useState("none");

  return h(
    List,
    {
      onSearchTextChange: (value) => setText(String(value ?? "")),
      searchBarPlaceholder: "Type to filter",
    },
    h(
      List.Item,
      {
        title: "Search state",
        subtitle: `search: ${text}`,
        actions: h(
          ActionPanel,
          null,
          h(Action, {
            title: "Echo args",
            onAction: (...args) => {
              setEcho(JSON.stringify(args));
              showHUD(`args: ${JSON.stringify(args)}`);
            },
          }),
        ),
      },
    ),
    h(List.Item, { title: "Echo", subtitle: `echo: ${echo}` }),
  );
}

module.exports = { default: Search };
