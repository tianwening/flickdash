//! Required and length rules of the form fields, checked in the runtime.
//!
//! The launcher checks them too — a submission that is refused there never
//! leaves the panel. Checking them here as well is what makes the rule the
//! plugin declared authoritative: a host that forwards a submission without
//! looking at it still cannot call `onSubmit` with a value the plugin said it
//! needs.
//!
//! A refused submission is not an error: the field carries an `error` prop in
//! the next tree, which is how Raycast reports it, and `onSubmit` is not called.

const TEXT_FIELDS = new Set(["Form.TextField", "Form.PasswordField", "Form.TextArea"]);

//! The fields of one form node, as the reconciler serialised them.
export function formFields(children) {
  return children.filter(({ type, props }) =>
    typeof props?.id === "string" && props.id !== "" && FIELDS.has(type));
}

const FIELDS = new Set([
  "Form.TextField", "Form.PasswordField", "Form.TextArea", "Form.Checkbox",
  "Form.Dropdown", "Form.TagPicker", "Form.DatePicker", "Form.FilePicker",
]);

//! The ids of the fields whose value is a secret.
export function secretFieldIds(children) {
  return children
    .filter(({ type, props }) => type === "Form.PasswordField" && typeof props?.id === "string")
    .map(({ props }) => props.id);
}

//! One error message per field id, empty when everything the plugin asked for
//! is there. `values` is what the submission carried, keyed by field id.
//!
//! The messages are stable keys, not sentences: the panel owns the
//! dictionary and renders them in the language in effect. A plugin that
//! writes its own wording still wins, because a sentence is not a key.
export function validateForm(children, values) {
  const errors = new Map();
  for (const field of formFields(children)) {
    const message = validateField(field, values?.[field.props.id]);
    if (message) errors.set(field.props.id, message);
  }
  return errors;
}

//! The message of one field, or null when it is acceptable.
export function validateField(field, value) {
  const props = field.props ?? {};
  const required = props.required === true;
  const empty = isEmpty(field.type, value);
  // A checkbox says what it needs in its own words: "required" reads as a
  // text field. The message is a stable key: the panel translates it with
  // the dictionary of the language in effect.
  if (required && field.type === "Form.Checkbox" && value !== true) {
    return "plugin.form.checkRequired";
  }
  if (required && empty) return "plugin.form.required";
  if (empty) return null;

  if (TEXT_FIELDS.has(field.type)) {
    const text = String(value);
    const min = numberOr(props.minLength);
    const max = numberOr(props.maxLength);
    // The numbers come from the field itself, so the key only names the
    // rule and the panel fills in the values.
    if (min !== null && text.length < min) return "plugin.form.minLength";
    if (max !== null && text.length > max) return "plugin.form.maxLength";
  }

  if (field.type === "Form.Dropdown" || field.type === "Form.TagPicker") {
    const allowed = optionValues(field);
    // A value the plugin never offered is not the one the user picked.
    if (allowed.length > 0) {
      const values = Array.isArray(value) ? value : [value];
      for (const entry of values) {
        if (!allowed.includes(entry)) return "plugin.form.selectFromList";
      }
    }
  }

  return null;
}

function numberOr(value) {
  return typeof value === "number" && Number.isFinite(value) ? value : null;
}

function isEmpty(type, value) {
  if (value === undefined || value === null) return true;
  if (typeof value === "string") return value.trim() === "";
  if (Array.isArray(value)) return value.length === 0;
  if (type === "Form.Checkbox") return value !== true;
  return false;
}

//! The values the plugin offered, read from the `*.Item` children.
function optionValues(field) {
  const values = [];
  const visit = (node) => {
    if (node.type.endsWith(".Item") && typeof node.props?.value === "string") {
      values.push(node.props.value);
      return;
    }
    for (const child of node.children ?? []) visit(child);
  };
  for (const child of field.children ?? []) visit(child);
  return values;
}
