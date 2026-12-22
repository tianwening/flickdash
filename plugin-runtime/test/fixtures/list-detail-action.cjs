// List → detail → action, the flow a Raycast plugin is written around.
//
// Self-written, no dependency beyond `@raycast/api` and `react`. Nothing here
// touches the system: every action ends in a `hostCall` the test answers.
"use strict";

const { createElement: h } = require("react");
const {
  Action,
  ActionPanel,
  Detail,
  Icon,
  Keyboard,
  List,
  Navigation,
  showToast,
} = require("@raycast/api");

const NOTES = [
  { id: "1", title: "发布说明", subtitle: "2026-12-21", body: "# 发布说明\n\n- 列表\n- 详情" },
  { id: "2", title: "待办", subtitle: "3 项", body: "# 待办\n\n1. 图标\n2. 表单" },
];

function NoteDetail({ note }) {
  const { pop } = Navigation.useNavigation();
  return h(Detail, {
    navigationTitle: note.title,
    markdown: note.body,
    metadata: h(Detail.Metadata, null,
      h(Detail.Metadata.Label, { title: "编号", text: note.id }),
      h(Detail.Metadata.Separator),
      h(Detail.Metadata.Link, { title: "来源", text: "example.com", target: "https://example.com/note" })),
    actions: h(ActionPanel, null,
      h(Action.CopyToClipboard, {
        title: "复制正文",
        icon: Icon.CopyClipboard,
        shortcut: Keyboard.Shortcut.Common.Copy,
        content: note.body,
      }),
      h(Action, {
        title: "标记已读",
        icon: Icon.Checkmark,
        style: "regular",
        onAction: () => showToast({ style: "success", title: `已读 ${note.title}` }),
      }),
      h(Action, {
        title: "删除",
        icon: Icon.Trash,
        style: "destructive",
        onAction: () => showToast({ style: "warning", title: `删除 ${note.title}` }),
      }),
      h(Action, {
        title: "暂不可用",
        icon: Icon.Lock,
        disabled: true,
        onAction: () => showToast({ title: "不该被调用" }),
      }),
      h(Action, {
        title: "返回列表",
        onAction: () => pop(),
      })),
  });
}

function Root() {
  return h(List, { searchBarPlaceholder: "搜索笔记" },
    h(List.Section, { title: "最近" },
      NOTES.map((note) => h(List.Item, {
        key: note.id,
        title: note.title,
        subtitle: note.subtitle,
        icon: { source: "assets/tile.png", tintColor: "#3b7dd8", fallback: Icon.Document },
        accessories: [{ text: note.subtitle }],
        actions: h(ActionPanel, null,
          h(Action.Push, { title: "打开详情", target: h(NoteDetail, { note }) }),
          h(Action.CopyToClipboard, { title: "复制标题", content: note.title })),
      }))),
    h(List.EmptyView, { title: "没有笔记" }));
}

module.exports = { default: Root };
