import Reconciler from "react-reconciler";
import { DefaultEventPriority } from "react-reconciler/constants";

export const SLOT_TYPE = "__slot";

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
  constructor({ onTree, onError }) {
    this.handlers = new Map();
    this.unmounted = false;
    this.onTree = onTree;
    this.onError = onError;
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

    const props = {};
    for (const key of Object.keys(node.props)) {
      if (key === "children") continue;
      const value = this.encode(node.props[key], node.id, key, executable);
      if (value !== undefined) props[key] = value;
    }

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
    }
    if (node.type === "Form" && executable) {
      const bindSubmit = (handle) => {
        const callback = this.handlers.get(handle?.$fn);
        if (!callback) return;
        this.handlers.set(handle.$fn, (values) => callback(formValues(children, values)));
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
