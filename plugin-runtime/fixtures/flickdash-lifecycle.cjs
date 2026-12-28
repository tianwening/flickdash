const React = require("react");
const { List, showHUD } = require("@flickdash/api");

module.exports = function LifecycleFixture() {
  setTimeout(() => {
    showHUD("late-from-stopped-session").catch((error) => {
      if (!error || error.code !== "error.plugin.session_stopped") {
        void showHUD("unexpected-error-shape");
      }
    });
  }, 40);
  return React.createElement(List, null);
};
