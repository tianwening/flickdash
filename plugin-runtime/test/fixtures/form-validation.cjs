// Required fields, defaults, controlled values and the two ways a submission
// may be refused: a missing required field, and a value the plugin never offered.
"use strict";

const { createElement: h } = require("react");
const { Action, ActionPanel, Form, showHUD } = require("@raycast/api");

function Root() {
  return h(Form, {
    actions: h(ActionPanel, null,
      h(Action.SubmitForm, {
        title: "提交",
        onSubmit: (values) => showHUD(`ok:${values.name}|${values.color}|${values.secret}`),
      })),
    onSubmit: (values) => showHUD(`form:${values.name}|${values.color}|${values.secret}`),
  },
  h(Form.TextField, { id: "name", title: "名称", required: true, maxLength: 4 }),
  h(Form.PasswordField, { id: "secret", title: "口令", required: true }),
  h(Form.Dropdown, { id: "color", title: "颜色", defaultValue: "blue" },
    h(Form.Dropdown.Item, { title: "蓝", value: "blue" }),
    h(Form.Dropdown.Item, { title: "红", value: "red" })),
  h(Form.Checkbox, { id: "agree", title: "同意", required: true }),
  h(Form.TextField, { id: "echo", title: "回显", value: "controlled" }));
}

module.exports = { default: Root };
