// Navigation stack fixture: a root list that pushes detail screens, and detail
// screens that push deeper or pop through `Navigation.useNavigation()`.
"use strict";

const { createElement: h } = require("react");
const { Action, ActionPanel, Detail, List, Navigation } = require("@raycast/api");

function DetailScreen(props) {
  const title = props.title;
  const { pop } = Navigation.useNavigation();
  return h(
    Detail,
    {
      markdown: `# ${title}`,
      navigationTitle: title,
      actions: h(
        ActionPanel,
        null,
        h(Action, {
          title: "Pop with hook",
          onAction: () => {
            pop();
          },
        }),
        h(Action.Push, {
          title: "Push deeper",
          target: h(DetailScreen, { title: `${title} > deeper` }),
        }),
        h(Action.CopyToClipboard, { title: "Copy screen", content: `screen:${title}` }),
      ),
    },
  );
}

function Root() {
  return h(
    List,
    { searchBarPlaceholder: "Search screens" },
    h(
      List.Item,
      {
        title: "Alpha",
        subtitle: "root item",
        actions: h(
          ActionPanel,
          null,
          h(Action.Push, {
            title: "Open detail",
            target: h(DetailScreen, { title: "Alpha detail" }),
          }),
          h(Action.CopyToClipboard, { title: "Copy root", content: "root-alpha" }),
        ),
      },
    ),
    h(
      List.Item,
      {
        title: "Beta",
        subtitle: "second root item",
        actions: h(
          ActionPanel,
          null,
          h(Action.Push, {
            title: "Open detail",
            target: h(DetailScreen, { title: "Beta detail" }),
          }),
        ),
      },
    ),
  );
}

module.exports = { default: Root };
