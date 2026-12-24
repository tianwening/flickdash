const React = require("react");
const { List, Detail, Action, ActionPanel, showToast, Toast } = require("@raycast/api");

function StressDetail({ item }) {
  return React.createElement(Detail, {
    navigationTitle: item.title,
    markdown: "# " + item.title + "\n\n" + "x".repeat(400),
    actions: React.createElement(
      ActionPanel,
      null,
      React.createElement(Action, {
        title: "Mark Reviewed",
        onAction: async () => {
          await showToast({ style: Toast.Style.Success, title: "Reviewed " + item.title });
        },
      }),
    ),
  });
}

module.exports = function StressView() {
  const items = Array.from({ length: 40 }, (_, i) => ({
    id: "stress-" + i,
    title: "Stress Item " + i,
  }));
  return React.createElement(
    List,
    { navigationTitle: "Stress List" },
    items.map((item) =>
      React.createElement(List.Item, {
        key: item.id,
        title: item.title,
        actions: React.createElement(
          ActionPanel,
          null,
          React.createElement(Action.Push, {
            title: "Open Detail",
            target: React.createElement(StressDetail, { item }),
          }),
        ),
      }),
    ),
  );
};
