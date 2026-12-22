// `Form.useFormValues()` after a submission, in two sessions.
//
// The point of the fixture is isolation and secrecy: the values of one session
// must not be readable by another, and the password field must not appear in the
// tree the front end renders.
"use strict";

const { createElement: h, useState } = require("react");
const { Action, ActionPanel, Form } = require("@raycast/api");

//! A hook may only be read below the form, exactly as in Raycast: the values
//! live in the context the form provides.
function Seen({ revision }) {
  const values = Form.useFormValues();
  return h(Form.Description, {
    id: "seen",
    title: "当前值",
    // Deliberately the whole map: if a secret were kept in the runtime state it
    // would show up here, and the test asserts it does not.
    text: `${revision}:${JSON.stringify(values)}`,
  });
}

function Root() {
  const [revision, setRevision] = useState(0);
  return h(Form, {
    actions: h(ActionPanel, null,
      h(Action.SubmitForm, {
        title: "保存",
        onSubmit: (submitted) => setRevision(1 + Object.keys(submitted).length),
      })),
  },
  h(Form.TextField, { id: "name", title: "名称", defaultValue: "初始" }),
  h(Form.PasswordField, { id: "token", title: "令牌", defaultValue: "s3cret" }),
  h(Seen, { revision }));
}

module.exports = { default: Root };
