// Fixture used for the handler id stability tests: it re-renders the same list
// with a new subtitle on every bump, and it can remove an item so a previously
// published handler id becomes stale.
"use strict";

const { createElement: h, useEffect, useState } = require("react");
const { Action, ActionPanel, Clipboard, List, LocalStorage } = require("@raycast/api");

function Storage() {
  const [value, setValue] = useState("0");
  const [showCounter, setShowCounter] = useState(true);

  useEffect(() => {
    let cancelled = false;
    LocalStorage.getItem("stored").then((stored) => {
      if (!cancelled) setValue(stored ?? "0");
    });
    return () => {
      cancelled = true;
    };
  }, []);

  const bump = () => setValue((current) => String(Number(current) + 1));

  const children = [];
  if (showCounter) {
    children.push(
      h(
        List.Item,
        {
          key: "counter",
          title: "Counter",
          subtitle: `value: ${value}`,
          actions: h(
            ActionPanel,
            null,
            h(Action, { title: "Bump", onAction: bump }),
            h(Action, {
              title: "Copy counter",
              onAction: () => Clipboard.copy(`counter-${value}`),
            }),
          ),
        },
      ),
    );
  }
  children.push(
    h(
      List.Item,
      {
        key: "static",
        title: "Static",
        subtitle: "never changes",
        actions: h(
          ActionPanel,
          null,
          h(Action, {
            title: "Copy static",
            onAction: () => Clipboard.copy("static"),
          }),
          h(Action, {
            title: "Toggle counter",
            onAction: () => setShowCounter((current) => !current),
          }),
        ),
      },
    ),
  );

  return h(List, null, children);
}

module.exports = { default: Storage };
