import Reconciler from "react-reconciler";
import { DefaultEventPriority } from "react-reconciler/constants";

import { normalizeIcon, normalizeTint } from "./icons.js";
import { parseMarkdown } from "./markdown.js";
import { secretFieldIds, validateForm } from "./validation.js";

export const SLOT_TYPE = "__slot";

//! The props that carry a picture. They are normalised into the descriptors of
//! `icons.js`, so the front end never sees a URL, an absolute path or a React
//! element, and nothing outside the plugin package can be reached.
const ICON_PROPS = new Set(["icon", "image"]);

//! The props that carry a markdown document. They are parsed into whitelist
//! blocks here: raw HTML must not travel to a renderer as a string that some
//! other component might hand to `dangerouslySetInnerHTML`.
const MARKDOWN_PROPS = new Set(["markdown"]);

let nextNodeId = 1;

function createNode(type, props) {
  return { id: nextNodeId++, type, props: props ?? {}, children: [] };
}

function createTextNode(text) {
  return { id: nextNodeId++, type: "#text", props: {}, text: String(text), children: [] };
}

function detach(parent, child) {
  const index = parent.children.indexOf(child);
  if (index >= 0) parent.children.splice(index, 1);
}

function insert(parent, child, before) {
  detach(parent, child);
  const index = parent.children.indexOf(before);
  if (index < 0) parent.children.push(child);
  else parent.children.splice(index, 0, child);
}

const config = {
  supportsMutation: true,
  supportsPersistence: false,
  supportsHydration: false,
  isPrimaryRenderer: true,
  noTimeout: -1,
  warnsIfNotActing: false,

  getRootHostContext: () => ({}),
  getChildHostContext: (parentContext) => parentContext,
  getPublicInstance: (instance) => instance,

  createInstance: (type, props) => createNode(type, props),
  createTextInstance: (text) => createTextNode(text),

  appendInitialChild: (parent, child) => parent.children.push(child),
  appendChild: (parent, child) => {
    detach(parent, child);
    parent.children.push(child);
  },
  appendChildToContainer: (container, child) => {
    detach(container, child);
    container.children.push(child);
  },
  insertBefore: (parent, child, before) => insert(parent, child, before),
  insertInContainerBefore: (container, child, before) => insert(container, child, before),
  removeChild: (parent, child) => detach(parent, child),
  removeChildFromContainer: (container, child) => detach(container, child),
  clearContainer: (container) => {
    container.children.length = 0;
  },

  finalizeInitialChildren: () => false,
  shouldSetTextContent: () => false,
  commitUpdate: (instance, type, previousProps, nextProps) => {
    instance.props = nextProps;
  },
  commitTextUpdate: (instance, previousText, nextText) => {
    instance.text = nextText;
  },
  commitMount: () => {},
  resetTextContent: () => {},

  prepareForCommit: () => null,
  resetAfterCommit: (container) => container.onCommit(),
  preparePortalMount: () => {},
  detachDeletedInstance: () => {},

  scheduleTimeout: (callback, delay) => setTimeout(callback, delay),
  cancelTimeout: (handle) => clearTimeout(handle),

  getCurrentUpdatePriority: () => DefaultEventPriority,
  setCurrentUpdatePriority: () => {},
  resolveUpdatePriority: () => DefaultEventPriority,
  getCurrentEventPriority: () => DefaultEventPriority,
  shouldAttemptEagerTransition: () => false,
  requestPostPaintCallback: () => {},
  trackSchedulerEvent: () => {},
  resolveEventType: () => null,
  resolveEventTimeStamp: () => -1.1,
  maySuspendCommit: () => false,
  preloadInstance: () => true,
  startSuspendingCommit: () => {},
  suspendInstance: () => {},
  waitForCommitToBeReady: () => null,
  NotPendingTransition: null,
  HostTransitionContext: {
    $$typeof: Symbol.for("react.context"),
    Provider: null,
    Consumer: null,
    _currentValue: null,
    _currentValue2: null,
    _threadCount: 0,
  },
  resetFormInstance: () => {},
  bindToConsole: (method, args) => () => method.apply(console, args),

  beforeActiveInstanceBlur: () => {},
  afterActiveInstanceBlur: () => {},
  prepareScopeUpdate: () => {},
  getInstanceFromScope: () => null,
  getInstanceFromNode: () => null,
};

const reconciler = Reconciler(config);

export class Surface {
  constructor({ onTree, onError, assets = null, form = null }) {
    this.handlers = new Map();
    this.unmounted = false;
    this.onTree = onTree;
    this.onError = onError;
    this.assets = assets;
    //! The form state of this session: values, refusals and which field is a
    //! secret. Null in a session that has none, and then nothing is recorded.
    this.form = form;
    this.container = {
      id: 0,
      type: "#root",
      props: {},
      children: [],
      onCommit: () => this.flush(),
    };
    this.root = reconciler.createContainer(
      this.container,
      0,
      null,
      false,
      null,
      "flickdash",
      (error) => this.onError(error),
      (error) => this.onError(error),
      (error) => this.onError(error),
      null,
    );
  }

  render(element) {
    reconciler.updateContainer(element, this.root, null, null);
  }

  unmount() {
    // A stopped session must not publish another tree: the host already forgot
    // it, and an empty render would clear whatever the user is looking at.
    this.unmounted = true;
    try {
      reconciler.updateContainer(null, this.root, null, null);
    } catch (error) {
      this.onError(error);
    }
    this.handlers.clear();
  }

  flush() {
    if (this.unmounted) return;
    this.handlers.clear();
    // Only the screen the user sees may answer a dispatch. The screens below it
    // stay mounted, so their handles are still published (the host validates the
    // shape of every tree), but they are not executable any more.
    const stacked = this.container.children.some((node) => node.type === "__screen");
    const children = this.container.children
      .map((node) => this.serialize(node, !stacked || node.props?.active === true))
      .filter((node) => node !== null);
    this.onTree({ children });
  }

  dispatch(handlerId, args, onComplete) {
    const handler = this.handlers.get(handlerId);
    if (!handler) return false;
    Promise.resolve(handler(...args)).then(
      () => onComplete?.(),
      (error) => this.onError(error),
    );
    return true;
  }

  serialize(node, executable = true) {
    if (node.type === "#text") {
      return { id: node.id, type: "#text", props: { text: String(node.text) }, children: [] };
    }

    // A password is never written into the tree, not even as its default: the
    // tree is rendered, forwarded and may be printed in a diagnostic. The value
    // the plugin declared stays in the runtime, where the submission picks it up.
    const redact = node.type === "Form.PasswordField";
    const props = {};
    for (const key of Object.keys(node.props)) {
      if (key === "children") continue;
      if (redact && (key === "value" || key === "defaultValue")) continue;
      const value = this.encode(this.normalize(key, node.props[key]), node.id, key, executable);
      if (value !== undefined) props[key] = value;
    }
    if (redact) props.secret = true;

    const children = [];
    for (const child of node.children) {
      if (child.type === SLOT_TYPE) {
        const name = child.props?.name;
        if (!name) continue;
        const contents = child.children
          .map((entry) => this.serialize(entry, executable))
          .filter((entry) => entry !== null);
        if (contents.length === 0) continue;
        props[name] = child.props.single === false ? contents : mergeSingle(contents);
        continue;
      }
      const serialized = this.serialize(child, executable);
      if (serialized) children.push(serialized);
    }

    if (fieldDefaults.has(node.type)) {
      props.defaultValue ??= node.type === "Form.Dropdown"
        ? children.flatMap((child) => child.type === "Form.Dropdown.Section" ? child.children : [child])
            .find((child) => child.type === "Form.Dropdown.Item")?.props.value ?? ""
        : fieldDefaults.get(node.type);
      if (executable && node.type === "Form.DatePicker" && typeof node.props.onChange === "function") {
        this.handlers.set(`${node.id}:onChange`, (value) => node.props.onChange(formDate(value)));
      }
      // A submission the runtime refused puts its reason on the field, which is
      // how the API reports it. The message a plugin declared wins: it knows the
      // field better than the rule does.
      if (executable && props.error === undefined) {
        const message = this.form?.errorOf(node.props?.id);
        if (message) props.error = message;
      }
    }
    if (node.type === "Form" && executable) {
      // Which field is a secret is decided from the tree, before any value is
      // recorded, so the first submission already keeps it out.
      this.form?.setSecret(secretFieldIds(children));
      // The serialized fields, with the value a password field declared put
      // back: it was redacted from the tree, and only here may it be read.
      const fields = children.flatMap((child) => {
        if (!fieldDefaults.has(child.type)) return [];
        if (child.type !== "Form.PasswordField") return [child];
        const raw = node.children.find((entry) => entry.id === child.id);
        return [{
          ...child,
          props: {
            ...child.props,
            ...(raw?.props.value !== undefined ? { value: raw.props.value } : {}),
            ...(raw?.props.defaultValue !== undefined ? { defaultValue: raw.props.defaultValue } : {}),
          },
        }];
      });
      const bindSubmit = (handle) => {
        const callback = this.handlers.get(handle?.$fn);
        if (!callback) return;
        this.handlers.set(handle.$fn, (reported) => {
          const values = formValues(fields, reported);
          this.form?.report(values);
          // Required and length rules are checked here as well as in the
          // launcher: a submission that ignores them never reaches the plugin.
          const errors = validateForm(fields, values);
          if (errors.size > 0) {
            this.form?.refuse(errors);
            return undefined;
          }
          this.form?.accept();
          return callback(values);
        });
      };
      bindSubmit(props.onSubmit);
      const visit = (action) => {
        if (action.props.submitForm) bindSubmit(action.props.onAction);
        action.children.forEach(visit);
      };
      if (props.actions) visit(props.actions);
    }
    return { id: node.id, type: node.type, props, children };
  }

  //! One prop on its way into the tree, judged for safety.
  //!
  //! `Grid.Item` may hand its picture over as `content`; a string there is the
  //! text of the tile in Flickdash, so only a structured value is read as an
  //! image. A `color` becomes one of the known names or is dropped.
  normalize(key, value) {
    if (value === undefined || value === null) return value;
    if (ICON_PROPS.has(key)) return normalizeIcon(value, this.assets);
    if (MARKDOWN_PROPS.has(key)) {
      return typeof value === "string" ? parseMarkdown(value, this.assets) : [];
    }
    if (key === "content") {
      return typeof value === "string" ? value : normalizeIcon(value, this.assets);
    }
    if (key === "color") return normalizeTint(value);
    return value;
  }

  encode(value, nodeId, key, executable = true) {
    if (value === undefined) return undefined;
    if (value === null) return null;
    switch (typeof value) {
      case "function": {
        const handlerId = `${nodeId}:${key}`;
        if (executable) this.handlers.set(handlerId, value);
        return { $fn: handlerId };
      }
      case "string":
      case "number":
      case "boolean":
        return value;
      case "bigint":
        return Number(value);
      case "symbol":
        return undefined;
      default:
        break;
    }
    if (value instanceof Date) return { $date: value.toISOString() };
    if (Array.isArray(value)) {
      return (
        value.map((item, index) => this.encode(item, nodeId, `${key}.${index}`, executable) ?? null)
      );
    }
    if (value.$$typeof) return undefined;
    const encoded = {};
    for (const name of Object.keys(value)) {
      const item = this.encode(value[name], nodeId, `${key}.${name}`, executable);
      if (item !== undefined) encoded[name] = item;
    }
    return encoded;
  }
}

const fieldDefaults = new Map([
  ["Form.TextField", ""], ["Form.PasswordField", ""], ["Form.TextArea", ""],
  ["Form.Checkbox", false], ["Form.Dropdown", ""], ["Form.TagPicker", []],
  ["Form.DatePicker", null], ["Form.FilePicker", []],
]);

function formDate(value) {
  if (!value) return null;
  const date = new Date(value.$date ?? value);
  return Number.isFinite(date.getTime()) ? date : null;
}

function formValues(fields, values) {
  return Object.fromEntries(fields.flatMap(({ type, props }) => {
    if (!fieldDefaults.has(type) || typeof props.id !== "string") return [];
    const value = Object.hasOwn(values ?? {}, props.id)
      ? values[props.id] : props.value ?? props.defaultValue;
    let result;
    if (type === "Form.DatePicker") result = formDate(value);
    else if (type === "Form.Checkbox") result = value === true;
    else if (Array.isArray(fieldDefaults.get(type))) {
      result = Array.isArray(value) ? value.filter((entry) => typeof entry === "string") : [];
    } else result = typeof value === "string" ? value : "";
    return [[props.id, result]];
  }));
}

function mergeSingle(contents) {
  if (contents.length === 1) return contents[0];
  const [first, ...rest] = contents;
  if (rest.some((node) => node.type !== first.type)) return first;
  const merged = {
    id: first.id,
    type: first.type,
    props: { ...first.props },
    children: [...first.children],
  };
  for (const node of rest) {
    Object.assign(merged.props, node.props);
    merged.children.push(...node.children);
  }
  return merged;
}
