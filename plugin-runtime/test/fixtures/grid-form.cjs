// Grid selection → form → submit.
//
// The grid carries the four icon shapes a plugin may produce: a catalogue name,
// an asset inside its own package, a remote URL that must be refused, and a
// path that climbs out of the package.
"use strict";

const { createElement: h } = require("react");
const {
  Action,
  ActionPanel,
  Form,
  Grid,
  Icon,
  Keyboard,
  showToast,
} = require("@raycast/api");

const TILES = [
  { id: "name", title: "目录图标", icon: Icon.Globe },
  { id: "asset", title: "本地资源", icon: { source: "assets/tile.png", mask: "circle" } },
  { id: "remote", title: "远端图片", icon: { source: "https://evil.test/track.png" } },
  { id: "escape", title: "越界路径", icon: { source: "../../../etc/passwd" } },
  { id: "data", title: "数据 URI", icon: { source: "data:image/png;base64,AAAA" } },
  { id: "script", title: "脚本资源", icon: { source: "assets/payload.js" } },
];

function TileForm({ tile }) {
  return h(Form, {
    navigationTitle: `编辑 ${tile.title}`,
    actions: h(ActionPanel, null,
      h(Action.SubmitForm, {
        title: "保存",
        icon: Icon.Checkmark,
        shortcut: Keyboard.Shortcut.Common.Save,
        onSubmit: (values) => {
          // The shape the plugin gets: one object keyed by field id. Nothing is
          // printed here, so a password cannot reach a log by accident.
          showToast({
            style: "success",
            title: "已保存",
            message: `${Object.keys(values).length} 个字段`,
          });
        },
      })),
  },
  h(Form.TextField, {
    id: "name",
    title: "名称",
    defaultValue: tile.title,
    required: true,
    minLength: 2,
  }),
  h(Form.PasswordField, { id: "token", title: "令牌", required: true, defaultValue: "s3cret" }),
  h(Form.TextArea, { id: "notes", title: "备注", placeholder: "多行" }),
  h(Form.Checkbox, { id: "public", title: "公开", label: "所有人可见" }),
  h(Form.Dropdown, { id: "color", title: "颜色" },
    h(Form.Dropdown.Section, { title: "基本" },
      h(Form.Dropdown.Item, { title: "蓝色", value: "blue" }),
      h(Form.Dropdown.Item, { title: "红色", value: "red" }))),
  h(Form.TagPicker, { id: "tags", title: "标签" },
    h(Form.TagPicker.Item, { title: "工作", value: "work" }),
    h(Form.TagPicker.Item, { title: "个人", value: "personal" })),
  h(Form.DatePicker, { id: "due", title: "截止" }),
  h(Form.Separator),
  h(Form.Description, { title: "说明", text: "所有字段都可选，除名称与令牌。" }));
}

function Root() {
  return h(Grid, { columns: 3, aspectRatio: "1" },
    TILES.map((tile) => h(Grid.Item, {
      key: tile.id,
      title: tile.title,
      icon: tile.icon,
      content: tile.id,
      actions: h(ActionPanel, null,
        h(Action.Push, { title: "编辑", target: h(TileForm, { tile }) })),
    })),
    h(Grid.EmptyView, { title: "没有图片" }));
}

module.exports = { default: Root };
