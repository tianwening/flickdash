"use strict";

const { createElement: h } = require("react");
const { environment, List } = require("@raycast/api");

function WindowsInfo() {
  return h(
    List,
    { searchBarPlaceholder: "Windows fixture" },
    h(List.Item, {
      title: "Target Platform",
      subtitle: String(environment.platform || "unknown"),
    }),
  );
}

module.exports = { default: WindowsInfo };
