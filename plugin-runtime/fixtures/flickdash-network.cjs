const React = require("react");
const { Action, ActionPanel, List, Network, showHUD } = require("@flickdash/api");

module.exports = function NetworkFixture() {
  const run = async () => {
    const response = await Network.fetch("https://api.example.test/v1/items?q=1", {
      method: "post",
      headers: { "x-test": "1" },
      body: "payload",
      timeoutMs: 2500,
    });
    const data = await response.json();
    await showHUD(`${response.status}:${data.value}:${response.url}`);
  };
  const cancel = async () => {
    const controller = new AbortController();
    const timer = setTimeout(() => controller.abort(), 20);
    try {
      await Network.fetch(
        { url: "https://api.example.test/slow", method: "GET" },
        { signal: controller.signal },
      );
      await showHUD("unexpected-success");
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
      id: "network",
      title: "Network",
      actions: React.createElement(
        ActionPanel,
        null,
        React.createElement(Action, { title: "Run", onAction: run }),
        React.createElement(Action, { title: "Cancel", onAction: cancel }),
      ),
    }),
  );
};
