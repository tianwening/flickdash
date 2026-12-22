"use strict";

const { createElement: h } = require("react");
const {
  Action,
  ActionPanel,
  Detail,
  Icon,
  List,
  Navigation,
  showToast,
} = require("@raycast/api");

const ITEMS = [
  { id: "alpha", title: "Release Checklist", subtitle: "2 steps", body: "# Release Checklist\n\n- Verify build\n- Generate report" },
  { id: "beta", title: "Runtime Notes", subtitle: "Synthetic", body: "# Runtime Notes\n\nAll actions route through host calls." },
];

function ItemDetail({ item }) {
  const { pop } = Navigation.useNavigation();
  return h(
    Detail,
    {
      navigationTitle: item.title,
      markdown: item.body,
      metadata: h(
        Detail.Metadata,
        null,
        h(Detail.Metadata.Label, { title: "ID", text: item.id }),
        h(Detail.Metadata.Separator),
        h(Detail.Metadata.Link, {
          title: "Docs",
          text: "example.invalid",
          target: "https://example.invalid/compat",
        }),
      ),
      actions: h(
        ActionPanel,
        null,
        h(Action, {
          title: "Mark Reviewed",
          icon: Icon.Checkmark,
          onAction: () =>
            showToast({ style: "success", title: `Reviewed ${item.title}` }),
        }),
        h(Action.CopyToClipboard, {
          title: "Copy Body",
          content: item.body,
        }),
        h(Action, {
          title: "Back to List",
          onAction: () => pop(),
        }),
      ),
    },
  );
}

function BrowseView() {
  return h(
    List,
    { searchBarPlaceholder: "Filter fixture items" },
    h(
      List.Section,
      { title: "Fixtures" },
      ITEMS.map((item) =>
        h(List.Item, {
          key: item.id,
          title: item.title,
          subtitle: item.subtitle,
          accessories: [{ text: item.subtitle }],
          actions: h(
            ActionPanel,
            null,
            h(Action.Push, {
              title: "Open Detail",
              target: h(ItemDetail, { item }),
            }),
            h(Action.CopyToClipboard, {
              title: "Copy Title",
              content: item.title,
            }),
          ),
        }),
      ),
    ),
    h(List.EmptyView, { title: "No items" }),
  );
}

module.exports = { default: BrowseView };
