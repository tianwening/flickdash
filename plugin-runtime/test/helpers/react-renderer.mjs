//! A tiny React renderer for the tests of this repository.
//!
//! The launcher front end and the plugin runtime both need a *real* render to
//! be tested: the behaviour under test lives in effects, event handlers and
//! state, none of which a static markup dump can reach. `react-dom` needs a
//! full DOM implementation, which this repository does not have and does not
//! want as a dependency, so the renderer is built on `react-reconciler`, which
//! the plugin runtime already depends on.
//!
//! The renderer produces a plain object tree instead of DOM nodes. Each
//! instance keeps the props it was created with, so a test can find a node by
//! type and call its handler directly.
//!
//! React and the reconciler must come from the *same* installation: a hook
//! reads the dispatcher of the React that created it, so two copies of React
//! in one process break every hook. Everything here therefore resolves
//! `react` and `react-reconciler` from `plugin-runtime/package.json`.

import { createRequire } from "node:module";
import path from "node:path";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));

//! `plugin-runtime/`
export const runtimeRoot = path.resolve(here, "../..");

const runtimeRequire = createRequire(path.join(runtimeRoot, "package.json"));

//! The one React installation of this process.
export const React = runtimeRequire("react");
export const ReactJSXRuntime = runtimeRequire("react/jsx-runtime");

const Reconciler = runtimeRequire("react-reconciler");
const { DefaultEventPriority } = runtimeRequire("react-reconciler/constants");
const scheduler = runtimeRequire("scheduler");

const CONTAINER_TYPE = "#root";
const TEXT_TYPE = "#text";

function createNode(type, props) {
  return {
    type,
    props: props ?? {},
    children: [],
    parent: null,
  };
}

function createTextNode(text) {
  return { type: TEXT_TYPE, props: {}, children: [], parent: null, text: String(text) };
}

function detach(parent, child) {
  const index = parent.children.indexOf(child);
  if (index >= 0) parent.children.splice(index, 1);
  child.parent = null;
}

function insert(parent, child, before) {
  detach(parent, child);
  const index = parent.children.indexOf(before);
  if (index < 0) {
    parent.children.push(child);
  } else {
    parent.children.splice(index, 0, child);
  }
  child.parent = parent;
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

  appendInitialChild: (parent, child) => insert(parent, child, undefined),
  appendChild: (parent, child) => insert(parent, child, undefined),
  appendChildToContainer: (container, child) => insert(container, child, undefined),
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
    instance.text = String(nextText);
  },
  commitMount: () => {},
  resetTextContent: () => {},

  prepareForCommit: () => null,
  resetAfterCommit: () => {
    commitCount += 1;
  },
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

//! How many commits the renderer has made. A stable tree stops moving it.
let commitCount = 0;

//! Flushes the passive effects React scheduled.
export function flushEffects() {
  const flush = scheduler.unstable_flushAllWithoutAsserting ?? scheduler.unstable_flushAll;
  if (typeof flush === "function") flush();
  scheduler.unstable_flushUntilNextPaint?.();
}

//! A rendered tree.
export class Render {
  constructor() {
    this.container = createNode(CONTAINER_TYPE, {});
    this.errors = [];
    this.root = reconciler.createContainer(
      this.container,
      0,
      null,
      false,
      null,
      "flickdash-test",
      (error) => this.errors.push(error),
      (error) => this.errors.push(error),
      (error) => this.errors.push(error),
      null,
    );
  }

  //! Renders `element` and lets React finish the commit and its effects.
  async render(element) {
    reconciler.updateContainer(element, this.root, null, null);
    flushEffects();
    await settle();
    return this;
  }

  async unmount() {
    reconciler.updateContainer(null, this.root, null, null);
    flushEffects();
    await settle();
  }

  //! The root node of the tree.
  get tree() {
    return this.container.children[0] ?? null;
  }

  //! Every node of the tree, in document order.
  all() {
    const found = [];
    const visit = (node) => {
      if (!node) return;
      found.push(node);
      for (const child of node.children ?? []) visit(child);
    };
    visit(this.tree);
    return found;
  }

  //! The first node of `type`, or null.
  find(type) {
    return this.all().find((node) => node.type === type) ?? null;
  }

  //! Every node of `type`.
  findAll(type) {
    return this.all().filter((node) => node.type === type);
  }

  //! The text of the tree, with the nodes joined by a space.
  text() {
    return this.all()
      .filter((node) => node.type === TEXT_TYPE)
      .map((node) => node.text)
      .join(" ");
  }
}

//! Lets the scheduler, the commit and the effects of a render finish.
//!
//! The concurrent root schedules its work through the scheduler and the
//! passive effects through the task queue. Both are flushed here until the
//! tree stops changing, so a test never has to wait for a timer to see the
//! result of a render.
export async function settle(rounds = 8) {
  let previous = null;
  for (let round = 0; round < rounds; round += 1) {
    flushEffects();
    await new Promise((resolve) => setTimeout(resolve, 0));
    flushEffects();
    const now = commitCount;
    if (now === previous) return;
    previous = now;
  }
}

//! Renders `element` once and returns the tree.
export async function render(element) {
  const view = new Render();
  await view.render(element);
  return view;
}

//! Lets React finish the effects it scheduled after an event.
export async function flush() {
  await settle();
}

//! The class name of a node, e.g. `row-title`.
export function classNameOf(node) {
  const value = node?.props?.className;
  return typeof value === "string" ? value : "";
}

//! The text of a node and of its children.
export function textOf(node) {
  if (!node) return "";
  if (node.type === TEXT_TYPE) return node.text;
  return (node.children ?? []).map(textOf).join("");
}
