// Fixture covering the convenience actions and the imperative host APIs. Every
// action only produces a `hostCall` message; nothing here touches the system
// clipboard or a browser.
"use strict";

const { createElement: h } = require("react");
const {
  Action,
  ActionPanel,
  Clipboard,
  List,
  Toast,
  closeMainWindow,
  open,
  showHUD,
  showToast,
} = require("@raycast/api");

function Root() {
  return h(
    List,
    null,
    h(
      List.Item,
      {
        title: "Actions",
        subtitle: "one of everything",
        actions: h(
          ActionPanel,
          null,
          h(Action.CopyToClipboard, {
            title: "Copy convenience",
            content: "synthetic-copy",
            onCopy: (value) => {
              showToast({ title: "Copied", message: String(value) });
            },
          }),
          h(Action.OpenInBrowser, {
            title: "Open convenience",
            url: "https://example.com/flickdash",
            onOpen: (value) => {
              showHUD(`opened ${String(value)}`);
            },
          }),
          h(Action, {
            title: "Copy with api",
            onAction: () => Clipboard.copy("direct-copy"),
          }),
          h(Action, {
            title: "Toast success",
            onAction: () =>
              showToast({
                style: Toast.Style.Success,
                title: "Saved",
                message: "3 items",
              }),
          }),
          h(Action, {
            title: "Toast without message",
            onAction: () => showToast({ title: "Only a title" }),
          }),
          h(Action, {
            title: "Toast without options",
            onAction: () => showToast(),
          }),
          h(Action, {
            title: "Show hud",
            onAction: () => showHUD("Counter is now 7"),
          }),
          h(Action, {
            title: "Open mail link",
            onAction: () => open("mailto:someone@example.com"),
          }),
          h(Action, {
            title: "Close window",
            onAction: () => closeMainWindow(),
          }),
        ),
      },
    ),
  );
}

module.exports = { default: Root };
