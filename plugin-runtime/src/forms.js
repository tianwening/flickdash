//! The values and the errors of one form, owned by one session.
//!
//! A Flickdash form is edited in the launcher, so the runtime does not own the
//! fields: it learns their values when a submission arrives. `Form.useFormValues()`
//! is part of the API, and this is what makes it answer.
//!
//! The state belongs to a session (`main.js`), never to a module map: two
//! sessions of the same plugin must not read each other's draft, and a stopped
//! session must not leave values behind.

//! One form state, created per session.
export function createFormState() {
  const values = new Map();
  const errors = new Map();
  let secret = new Set();
  let listener = null;

  const state = {
    //! The ids of the fields whose value is a secret, read from the tree.
    //!
    //! A password is needed once, as the argument of the submission the plugin
    //! asked for. Keeping a copy would give every later render — and every error
    //! message that prints the values — a plaintext secret, so it is dropped.
    setSecret(ids) {
      secret = new Set((ids ?? []).map(String));
    },

    isSecret(id) {
      return secret.has(String(id));
    },

    //! Records what the launcher reported for one submission.
    report(reported) {
      if (!reported || typeof reported !== "object") return;
      for (const [id, value] of Object.entries(reported)) {
        if (secret.has(String(id))) continue;
        values.set(String(id), value);
      }
      listener?.();
    },

    //! The current values, as `Form.useFormValues()` hands them over.
    read() {
      return Object.fromEntries(values);
    },

    //! Refuses one submission: the messages show on the fields of the next tree.
    refuse(messages) {
      errors.clear();
      for (const [id, message] of messages) errors.set(String(id), message);
      listener?.();
    },

    accept() {
      if (errors.size === 0) return;
      errors.clear();
      listener?.();
    },

    errorOf(id) {
      return errors.get(String(id)) ?? null;
    },

    hasErrors() {
      return errors.size > 0;
    },

    //! The form on screen subscribes, so a refusal or a reported value repaints
    //! the fields.
    attach(onChange) {
      listener = onChange;
    },

    detach() {
      listener = null;
    },

    notify() {
      listener?.();
    },

    //! A mounted form or an ended session starts clean.
    reset() {
      values.clear();
      errors.clear();
      secret = new Set();
    },
  };
  return state;
}

//! The state of the session that is rendering or dispatching now.
//!
//! The runtime is one process and handles one message at a time, and `host.js`
//! already marks the current session the same way for host calls. A form value
//! is session scoped through this marker, never through a global map.
let current = null;

export function setCurrentForm(state) {
  current = state;
}

export function currentForm() {
  return current;
}
