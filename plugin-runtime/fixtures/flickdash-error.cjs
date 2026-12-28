const React = require("react");
const { Action, ActionPanel, List, getSelectedText, showHUD } = require("@flickdash/api");

module.exports = function ErrorFixture() {
  const run = async () => {
    try {
      await getSelectedText();
    } catch (error) {
      await showHUD(error && typeof error.code === "string" ? error.code : "missing-code");
    }
  };
  return React.createElement(
    List,
    null,
    React.createElement(List.Item, {
      id: "error",
      title: "Error",
      actions: React.createElement(
        ActionPanel,
        null,
        React.createElement(Action, { title: "Run", onAction: run }),
      ),
    }),
  );
};
