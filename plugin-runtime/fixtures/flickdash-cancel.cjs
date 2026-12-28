const React = require("react");
const { Action, ActionPanel, List, getSelectedText, showHUD } = require("@flickdash/api");

module.exports = function CancelFixture() {
  const run = async () => {
    const controller = new AbortController();
    const timer = setTimeout(() => controller.abort(), 20);
    try {
      await getSelectedText({ signal: controller.signal });
    } catch (error) {
      await showHUD(error && typeof error.code === "string" ? error.code : "missing-code");
    } finally {
      clearTimeout(timer);
    }
  };
  return React.createElement(
    List,
    null,
    React.createElement(List.Item, {
      id: "cancel",
      title: "Cancel",
      actions: React.createElement(
        ActionPanel,
        null,
        React.createElement(Action, { title: "Run", onAction: run }),
      ),
    }),
  );
};
