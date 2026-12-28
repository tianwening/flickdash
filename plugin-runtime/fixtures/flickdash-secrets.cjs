const React = require("react");
const { Action, ActionPanel, List, Secrets, showHUD } = require("@flickdash/api");

module.exports = function SecretsFixture() {
  const run = async () => {
    await Secrets.set("token", "synthetic-value");
    const value = await Secrets.get("token");
    const keys = await Secrets.list();
    await Secrets.delete("token");
    await showHUD(`${value}:${keys.join(",")}`);
  };
  return React.createElement(
    List,
    null,
    React.createElement(List.Item, {
      id: "secrets",
      title: "Secrets",
      actions: React.createElement(
        ActionPanel,
        null,
        React.createElement(Action, { title: "Run", onAction: run }),
      ),
    }),
  );
};
