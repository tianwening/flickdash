// A detail whose markdown tries every way in: raw HTML, a script, an external
// image, a `javascript:` link, a `data:` link and a path outside the package.
//
// The runtime parses the document into whitelist blocks, so the tree must not
// contain the payload as anything but text.
"use strict";

const { createElement: h } = require("react");
const { Action, ActionPanel, Detail, List } = require("@raycast/api");

const ATTACKS = {
  html: [
    "# 标题",
    "<script>alert(1)</script>",
    '<img src="https://evil.test/x.png" onerror="alert(1)">',
    '<iframe src="https://evil.test/"></iframe>',
    "<style>body{display:none}</style>",
  ].join("\n"),
  links: [
    "[好链接](https://example.com/safe)",
    "[脚本链接](javascript:alert(1))",
    "[数据链接](data:text/html;base64,PHNjcmlwdD5hbGVydCgxKTwvc2NyaXB0Pg==)",
    "[文件链接](file:///etc/passwd)",
    "[邮件](mailto:someone@example.com)",
  ].join("\n\n"),
  images: [
    "![本地](assets/tile.png)",
    "![远端](https://evil.test/track.png)",
    "![越界](../../../etc/passwd)",
    "![数据](data:image/png;base64,AAAA)",
    "![协议](//evil.test/track.png)",
  ].join("\n\n"),
  flood: Array.from({ length: 400 }, (_, index) => `- 项目 ${index}`).join("\n"),
};

function AttackDetail({ kind }) {
  return h(Detail, {
    navigationTitle: kind,
    markdown: ATTACKS[kind],
    actions: h(ActionPanel, null, h(Action, { title: "无操作" })),
  });
}

function Root() {
  return h(List, null,
    Object.keys(ATTACKS).map((kind) => h(List.Item, {
      key: kind,
      title: kind,
      actions: h(ActionPanel, null,
        h(Action.Push, { title: "查看", target: h(AttackDetail, { kind }) })),
    })));
}

module.exports = { default: Root };
