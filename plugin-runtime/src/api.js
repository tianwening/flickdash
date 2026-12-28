import {
  createContext,
  createElement as h,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import { AsyncLocalStorage } from "node:async_hooks";

import { FlickdashError, hostCall } from "./host.js";
import { createBrowserExtensionBridge } from "./browserExtension.js";
import { currentForm } from "./forms.js";
import { COLOR_HEX, ICON_NAMES, Color } from "./icons.js";
import { SLOT_TYPE } from "./reconciler.js";

function slot(name, element, single = true) {
  if (element === undefined || element === null || element === false) return null;
  return h(SLOT_TYPE, { key: `slot:${name}`, name, single }, element);
}

function omit(props, keys) {
  const output = {};
  for (const key of Object.keys(props)) {
    if (!keys.includes(key)) output[key] = props[key];
  }
  return output;
}

const NavigationContext = createContext(null);

export function useNavigation() {
  const navigation = useContext(NavigationContext);
  if (navigation) return navigation;
  return { push: () => {}, pop: () => {} };
}

export const Navigation = { useNavigation };

//! PascalCase key of one canonical icon name, `copy-clipboard` → `CopyClipboard`.
function iconKey(name) {
  return name
    .split("-")
    .map((part) => (part.length <= 2 ? part.toUpperCase() : part[0].toUpperCase() + part.slice(1)))
    .join("");
}

export const Icon = Object.freeze({
  ...Object.fromEntries(ICON_NAMES.map((name) => [iconKey(name), name])),
  // Names a shipped bundle reaches for that the catalogue spells differently.
  CopyClipboard: "copy-clipboard",
  Clipboard: "clipboard",
  Dot: "dot",
  CircleFilled: "circle-filled",
  CircleProgress75: "circle-progress-75",
  Finder: "folder",
  Snippets: "text",
  Text: "text",
  EyeDisabled: "eye-disabled",
  TwoPerson: "add-person",
});

export { Color, COLOR_HEX };

export const Image = Object.freeze({
  Mask: Object.freeze({ Circle: "circle", RoundedRectangle: "roundedRectangle" }),
});

export const ActionStyle = Object.freeze({ Regular: "regular", Destructive: "destructive" });

export const Alert = Object.freeze({
  ActionStyle: Object.freeze({ Default: "default", Cancel: "cancel", Destructive: "destructive" }),
});

export const GridFit = Object.freeze({ Contain: "contain", Fill: "fill" });
export const GridInset = Object.freeze({
  None: "none", Small: "small", Medium: "medium", Large: "large" });
export const GridItemSize = Object.freeze({ Small: "S", Medium: "M", Large: "L" });
export const GridAspectRatio = Object.freeze({
  One: "1", ThreeToTwo: "3/2", TwoToThree: "2/3", FourToThree: "4/3",
  ThreeToFour: "3/4", SixteenToNine: "16/9", NineToSixteen: "9/16",
});
export const DatePickerType = Object.freeze({ Date: "date", DateTime: "date_time" });
export const PopToRootType = Object.freeze({
  Immediate: "immediate",
  LowerRoot: "lowerRoot",
  LowerRootIfNested: "lowerRootIfNested",
});

export const Keyboard = Object.freeze({
  Shortcut: Object.freeze({
    Common: Object.freeze({
      Copy: { modifiers: ["cmd", "shift"], key: "c" },
      CopyDeeplink: { modifiers: ["cmd", "shift"], key: "c" },
      CopyName: { modifiers: ["cmd", "shift"], key: "." },
      CopyPath: { modifiers: ["cmd", "shift"], key: "," },
      Save: { modifiers: ["cmd"], key: "s" },
      Duplicate: { modifiers: ["cmd"], key: "d" },
      Edit: { modifiers: ["cmd"], key: "e" },
      MoveDown: { modifiers: ["cmd", "shift"], key: "arrowDown" },
      MoveUp: { modifiers: ["cmd", "shift"], key: "arrowUp" },
      New: { modifiers: ["cmd"], key: "n" },
      Open: { modifiers: ["cmd"], key: "o" },
      OpenWith: { modifiers: ["cmd", "shift"], key: "o" },
      Pin: { modifiers: ["cmd", "shift"], key: "p" },
      Refresh: { modifiers: ["cmd"], key: "r" },
      Remove: { modifiers: ["ctrl"], key: "x" },
      RemoveAll: { modifiers: ["ctrl", "shift"], key: "x" },
      ToggleQuickLook: { modifiers: ["cmd"], key: "y" },
    }),
  }),
});

export function NavigationRoot({ initial, controls, onStackChange }) {
  const [stack, setStack] = useState(() => [{ key: 0, element: initial }]);
  const nextKey = useRef(1);

  const push = useCallback(
    (element) => {
      setStack((current) => {
        const next = [...current, { key: nextKey.current++, element }];
        onStackChange?.(next.length);
        return next;
      });
    },
    [onStackChange],
  );

  const pop = useCallback(() => {
    setStack((current) => {
      if (current.length <= 1) return current;
      const next = current.slice(0, -1);
      onStackChange?.(next.length);
      return next;
    });
  }, [onStackChange]);

  const value = useMemo(() => ({ push, pop }), [push, pop]);
  if (controls) {
    controls.push = push;
    controls.pop = pop;
  }

  return h(
    NavigationContext.Provider,
    { value },
    stack.map((entry, index) =>
      h("__screen", { key: entry.key, active: index === stack.length - 1 }, entry.element),
    ),
  );
}

function section(type) {
  return function SectionComponent(props) {
    return h(type, omit(props, ["children"]), props.children);
  };
}

function emptyView(type) {
  return function EmptyViewComponent(props) {
    return h(type, omit(props, ["children", "actions"]), slot("actions", props.actions), props.children);
  };
}

function collection(type, props) {
  const rest = omit(props, ["children", "actions", "searchBarAccessory"]);
  if (rest.filtering === undefined) rest.filtering = props.onSearchTextChange === undefined;
  return h(
    type,
    rest,
    slot("actions", props.actions),
    slot("searchBarAccessory", props.searchBarAccessory),
    props.children,
  );
}

function dropdown(type) {
  return Object.assign(section(type), {
    Item: section(`${type}.Item`),
    Section: section(`${type}.Section`),
  });
}

//! One field of a form, registered with the form above it.
//!
//! A Flickdash form is *uncontrolled* from the point of view of the runtime: the
//! field the user edits lives in the launcher, and the values come back with the
//! submission. Registering the id here is what lets a field restore a stored
//! value and lets `Form.useFormValues()` answer without waiting for a submit.
const FormContext = createContext(null);

//! The values of the form that is on screen.
//!
//! The reconciler keeps them per session (`forms.js`) while the launcher types;
//! a field registers with the context above it so the default of a field that
//! was never touched is the one the plugin declared.
export function useFormValues() {
  const form = useContext(FormContext);
  if (!form) return {};
  return form.values();
}

function field(type, fallback) {
  const Component = function FormField(props) {
    return h(
      type,
      omit(props, ["children", "accessory", "ref"]),
      slot("accessory", props.accessory),
      props.children,
    );
  };
  Component.displayName = type;
  return Component;
}

//! The fields of a form, read from the elements it was given.
//!
//! Registering during the render of the form — rather than in an effect of each
//! field — is what makes `useFormValues()` answer on the very first paint: an
//! effect runs after the commit, and a value read before that would be the
//! default of a field the form has already rendered.
function collectFields(children, fields) {
  for (const child of Array.isArray(children) ? children : [children]) {
    if (!child || typeof child !== "object") continue;
    if (child.props?.id && typeof child.props.id === "string") {
      const type = typeof child.type === "string" ? child.type : child.type?.displayName;
      if (typeof type === "string" && FIELD_FALLBACK.has(type)) {
        fields.set(child.props.id, FIELD_FALLBACK.get(type));
      }
    }
    collectFields(child.props?.children, fields);
  }
}

const FIELD_FALLBACK = new Map([
  ["Form.TextField", ""], ["Form.PasswordField", ""], ["Form.TextArea", ""],
  ["Form.Checkbox", false], ["Form.Dropdown", ""], ["Form.TagPicker", []],
  ["Form.DatePicker", null], ["Form.FilePicker", []],
]);

const List = (props) => collection("List", props);
List.Dropdown = dropdown("List.Dropdown");

export const Grid = (props) => collection("Grid", props);
Grid.Item = emptyView("Grid.Item");
Grid.Section = section("Grid.Section");
Grid.EmptyView = emptyView("Grid.EmptyView");
Grid.Dropdown = dropdown("Grid.Dropdown");

export const Form = function FormComponent(props) {
  // The fields of this render, so a field that disappeared is not reported any
  // more and one that appeared is reported at once.
  const fields = new Map();
  collectFields(props.children, fields);
  // What the launcher reported for one submission. It belongs to this session's
  // form state (`forms.js`), never to a module map: two sessions of the same
  // plugin must not read each other's draft.
  // Captured once: the session this form belongs to. A re-render triggered by a
  // dispatch of *another* session must not switch whose values this form reads.
  const state = useRef(currentForm()).current;
  const [, bump] = useState(0);
  useEffect(() => {
    if (!state) return undefined;
    state.attach(() => bump((revision) => revision + 1));
    return () => state.detach();
  }, [state]);
  const context = useMemo(
    () => ({
      // A value the launcher reported wins; otherwise the one the plugin
      // declared. A secret is never part of it (see `forms.js`).
      values: () => Object.fromEntries([...fields].map(([id, fallback]) => {
        const reported = state?.read() ?? {};
        return [id, reported[id] !== undefined ? reported[id] : fallback];
      })),
    }),
    // The fields of this render are part of the identity of the context, so a
    // form that changes its fields hands its values over again.
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [state, [...fields.keys()].join("\u0000")],
  );
  return h(
    FormContext.Provider,
    { value: context },
    h(
      "Form",
      omit(props, ["children", "actions", "searchBarAccessory"]),
      slot("actions", props.actions),
      slot("searchBarAccessory", props.searchBarAccessory),
      props.children,
    ),
  );
};

Form.TextField = field("Form.TextField", "");
Form.PasswordField = field("Form.PasswordField", "");
Form.TextArea = field("Form.TextArea", "");
Form.Checkbox = field("Form.Checkbox", false);
Form.DatePicker = field("Form.DatePicker", null);
Form.DatePicker.Type = DatePickerType;
Form.FilePicker = field("Form.FilePicker", []);
Form.Separator = section("Form.Separator");
Form.Description = section("Form.Description");
Form.TagPicker = field("Form.TagPicker", []);
Form.TagPicker.Item = section("Form.TagPicker.Item");
Form.TagPickerItem = Form.TagPicker.Item;
Form.Dropdown = Object.assign(field("Form.Dropdown", ""), {
  Item: section("Form.Dropdown.Item"),
  Section: section("Form.Dropdown.Section"),
});
Form.DropdownItem = Form.Dropdown.Item;
Form.DropdownSection = Form.Dropdown.Section;
Form.useFormValues = useFormValues;

function ListItem(props) {
  return h(
    "List.Item",
    omit(props, ["children", "actions", "detail"]),
    slot("actions", props.actions),
    slot("detail", props.detail),
    props.children,
  );
}

List.Item = ListItem;
List.Section = section("List.Section");
List.EmptyView = emptyView("List.EmptyView");

function detail(type, props) {
  return h(
    type,
    omit(props, ["children", "actions", "metadata"]),
    slot("actions", props.actions),
    slot("metadata", props.metadata),
    props.children,
  );
}

const Detail = (props) => detail("Detail", props);
List.Item.Detail = (props) => detail("List.Item.Detail", props);
Detail.Metadata = section("Detail.Metadata");
List.Item.Detail.Metadata = Detail.Metadata;
for (const name of ["Label", "Link", "Separator", "TagList"]) {
  Detail.Metadata[name] = section(`Detail.Metadata.${name}`);
}
Detail.Metadata.TagList.Item = section("Detail.Metadata.TagList.Item");

function link(type) {
  return function Link({ target, href, ...props }) {
    const url = target ?? href;
    return h(type, { ...props, target: url, onOpen: url ? () => open(url) : undefined });
  };
}
Form.LinkAccessory = link("Form.LinkAccessory");
Detail.Metadata.Link = link("Detail.Metadata.Link");

function ActionPanel(props) {
  return h("ActionPanel", omit(props, ["children"]), props.children);
}
ActionPanel.Section = section("ActionPanel.Section");
ActionPanel.Submenu = function Submenu(props) {
  return h("ActionPanel.Submenu", omit(props, ["children"]), props.children);
};
// Shipped bundles still use the deprecated names.
ActionPanel.Item = Action;

function Action(props) {
  // `disabled` is read by the launcher to grey a row out and to refuse it, so
  // it stays a plain prop; everything else travels as the plugin wrote it.
  return h("Action", omit(props, ["children"]));
}

function convenience(displayName, build) {
  const Component = function ConvenienceAction(props) {
    return h(Action, {
      style: props.style,
      shortcut: props.shortcut,
      autoFocus: props.autoFocus,
      disabled: props.disabled,
      subtitle: props.subtitle,
      ...build(props),
    });
  };
  Component.displayName = displayName;
  return Component;
}

Action.SubmitForm = convenience("Action.SubmitForm", ({ onSubmit, ...props }) => ({
  ...props,
  title: props.title ?? "plugin.action.submitForm",
  icon: props.icon ?? Icon.Checkmark,
  onAction: onSubmit,
  submitForm: true,
}));

Action.CopyToClipboard = convenience("Action.CopyToClipboard", (props) => ({
  title: props.title ?? "plugin.action.copyToClipboard",
  icon: props.icon ?? Icon.CopyClipboard,
  onAction: async () => {
    const content = clipboardContent(props.content);
    await hostCall("Clipboard", "copy", [{ text: content }]);
    props.onCopy?.(props.content);
  },
}));

//! What goes on the clipboard. A file the plugin names travels as its path:
//! the host only accepts text, and a path is what a user means by it.
function clipboardContent(content) {
  if (content === undefined || content === null) return "";
  if (typeof content === "string" || typeof content === "number") return String(content);
  if (typeof content === "object") {
    const parts = [];
    for (const key of ["text", "content", "file", "files", "path", "link", "url"]) {
      const value = content[key];
      if (typeof value === "string" || typeof value === "number") parts.push(String(value));
      else if (Array.isArray(value)) {
        for (const entry of value) {
          if (typeof entry === "string" || typeof entry === "number") parts.push(String(entry));
        }
      }
    }
    if (parts.length > 0) return parts.join("\n");
  }
  return String(content);
}

Action.Paste = convenience("Action.Paste", (props) => ({
  title: props.title ?? "plugin.action.pasteInActiveApp",
  icon: props.icon ?? Icon.Clipboard,
  onAction: async () => {
    const content = clipboardContent(props.content);
    await hostCall("Clipboard", "paste", [{ text: content }]);
    props.onPaste?.(props.content);
  },
}));

Action.OpenInBrowser = convenience("Action.OpenInBrowser", (props) => ({
  title: props.title ?? "plugin.action.openInBrowser",
  icon: props.icon ?? Icon.Globe,
  onAction: async () => {
    await hostCall("System", "open", [{ target: String(props.url ?? "") }]);
    props.onOpen?.(props.url);
  },
}));

Action.Open = convenience("Action.Open", (props) => ({
  title: props.title ?? "plugin.action.open",
  icon: props.icon ?? Icon.Document,
  onAction: async () => {
    await hostCall("System", "open", [{ target: String(props.target ?? "") }]);
    props.onOpen?.(props.target);
  },
}));

Action.Push = function ActionPush(props) {
  const { push } = useNavigation();
  return h(Action, {
    title: props.title,
    icon: props.icon,
    shortcut: props.shortcut,
    style: props.style,
    autoFocus: props.autoFocus,
    disabled: props.disabled,
    onAction: () => {
      push(props.target);
      props.onPush?.();
    },
  });
};

Action.Trash = convenience("Action.Trash", (props) => ({
  title: props.title ?? "plugin.action.moveToTrash",
  icon: props.icon ?? Icon.Trash,
  style: props.style ?? ActionStyle.Destructive,
  onAction: () => unsupported("Action.Trash"),
}));

Action.CreateSnippet = convenience("Action.CreateSnippet", (props) => ({
  title: props.title ?? "plugin.action.createSnippet",
  icon: props.icon ?? Icon.Text,
  onAction: () => unsupported("Action.CreateSnippet"),
}));

Action.CreateQuicklink = convenience("Action.CreateQuicklink", (props) => ({
  title: props.title ?? "plugin.action.createQuicklink",
  icon: props.icon ?? Icon.Link,
  onAction: () => unsupported("Action.CreateQuicklink"),
}));

Action.ToggleQuickLook = convenience("Action.ToggleQuickLook", (props) => ({
  title: props.title ?? "plugin.action.toggleQuickLook",
  icon: props.icon ?? Icon.Eye,
  onAction: () => unsupported("Action.ToggleQuickLook"),
}));

//! A capability Flickdash does not have yet.
//!
//! It rejects with a readable reason instead of throwing a `TypeError`: the
//! failure reaches the plugin, which can report it, and the session stays alive.
export function unsupported(what) {
  return Promise.reject(new FlickdashError("error.plugin.unsupported", what));
}

function MenuBarExtra(props) {
  return h("MenuBarExtra", omit(props, ["children"]), props.children);
}
MenuBarExtra.Item = (props) =>
  h("MenuBarExtra.Item", omit(props, ["children", "alternate"]), slot("alternate", props.alternate));
MenuBarExtra.Submenu = section("MenuBarExtra.Submenu");
MenuBarExtra.Section = section("MenuBarExtra.Section");
MenuBarExtra.Separator = section("MenuBarExtra.Separator");

export const Clipboard = {
  //! Copies text, a link or files. Only text reaches the host: it is the one
  //! thing the clipboard capability accepts.
  copy: (content, options = {}) =>
    hostCall("Clipboard", "copy", [{ text: clipboardContent(content) }]),
  readText: (options = {}) =>
    hostCall("Clipboard", "readText", [], { signal: options?.signal }),
  //! Reads the clipboard as a whole. Only the text is filled in: an image or
  //! a rich flavour is not handed to a plugin yet.
  read: async () => {
    const contents = await hostCall("Clipboard", "read", []);
    return contents && typeof contents === "object" ? contents : { text: "" };
  },
  //! Writes text to the clipboard. The same as `copy`, under the name the
  //! real package uses for it.
  write: (content, options = {}) =>
    hostCall("Clipboard", "copy", [{ text: clipboardContent(content) }]),
  //! Puts text into the frontmost application.
  //!
  //! The text goes on the clipboard and the host presses the paste key in the
  //! application in front. The panel does not take the focus, so the text
  //! lands where the user was working.
  paste: (content) =>
    hostCall("Clipboard", "paste", [{ text: clipboardContent(content) }]),
  clear: () => hostCall("Clipboard", "clear", []),
};

export const LocalStorage = {
  getItem: async (key) => {
    const value = await hostCall("Storage", "getItem", [{ key: String(key) }]);
    return typeof value === "string" ? value : undefined;
  },
  setItem: (key, value) =>
    hostCall("Storage", "setItem", [{ key: String(key), value: String(value) }]),
  removeItem: (key) => hostCall("Storage", "removeItem", [{ key: String(key) }]),
  allItems: () => hostCall("Storage", "allItems", []),
  clear: async () => {
    const items = await hostCall("Storage", "allItems", []);
    const keys = items && typeof items === "object" ? Object.keys(items) : [];
    for (const key of keys) {
      await hostCall("Storage", "removeItem", [{ key: String(key) }]);
    }
  },
};

//! An in-memory cache that lives as long as the runtime process.
//!
//! `@raycast/api` promises a cache that survives the command, not the app. A
//! plugin that stores a token here expects it to be gone after a restart, which
//! is what this gives it — and it never writes anything the host did not allow.
//!
//! The real package hands out a *class*: a plugin may build a cache of its
//! own with `new Cache("name")`, and it may also use the shared one through
//! `Cache.set(...)`. Both ways are here, so neither breaks.
class CacheStore {
  constructor(name = "default") {
    this.name = String(name);
    this.entries = new Map();
  }

  set(key, value, options = {}) {
    const name = String(key);
    const expiry = options.expiration ? cacheExpiry(options.expiration) : undefined;
    this.entries.set(name, { value: String(value), expiry });
    return Promise.resolve();
  }

  get(key) {
    const entry = this.entries.get(String(key));
    if (!entry) return Promise.resolve(undefined);
    if (entry.expiry !== undefined && entry.expiry <= Date.now()) {
      this.entries.delete(String(key));
      return Promise.resolve(undefined);
    }
    return Promise.resolve(entry.value);
  }

  async has(key) {
    return (await this.get(key)) !== undefined;
  }

  remove(key) {
    this.entries.delete(String(key));
    return Promise.resolve();
  }

  clear() {
    this.entries.clear();
    return Promise.resolve();
  }
}

const sharedCache = new CacheStore("shared");

export const Cache = Object.assign(
  class Cache extends CacheStore {
    static set(key, value, options = {}) {
      return sharedCache.set(key, value, options);
    }

    static get(key) {
      return sharedCache.get(key);
    }

    static has(key) {
      return sharedCache.has(key);
    }

    static remove(key) {
      return sharedCache.remove(key);
    }

    static clear() {
      return sharedCache.clear();
    }
  },
  { Subscription: Object.freeze({ MinusFiveMinutes: "-5m" }) },
);

function cacheExpiry(expiration) {
  if (typeof expiration === "object" && expiration !== null) {
    const amount = Number(expiration.amount);
    const unit = String(expiration.unit ?? "minute");
    const factor = { second: 1000, minute: 60_000, hour: 3_600_000, day: 86_400_000 }[unit] ?? 60_000;
    return Date.now() + (Number.isFinite(amount) ? amount : 0) * factor;
  }
  if (expiration instanceof Date) return expiration.getTime();
  return undefined;
}

const baseEnvironment = {
  platform: process.platform === "win32" ? "windows" : "macOS",
  isDevelopment: false,
  launchType: "userInitiated",
  commandName: "",
  commandMode: "view",
  extensionName: "",
  extensionVersion: "",
  raycastVersion: "",
  theme: "dark",
  textColor: "#e8eaf0",
  locale: "en",
  canAccess: () => false,
  supportsOpening: true,
  //! The folder with the assets of the extension. A plugin that reads its
  //! own data files needs it, so the session fills it in when it starts.
  assetsPath: "",
  //! The folder the extension lives in.
  extensionPath: "",
  //! A writable folder the extension may use for its own support files.
  supportPath: "",
};

const environmentStorage = new AsyncLocalStorage();

//! The environment a plugin observes belongs to the session that created it.
//!
//! Two commands may run at once in one runtime process; a single mutable
//! object would let the newest session overwrite the locale, theme or paths
//! of the other one. Reads consult the active session first and fall back to
//! the legacy defaults used by direct compatibility tests.
export const environment = new Proxy(baseEnvironment, {
  get(target, property, receiver) {
    const active = environmentStorage.getStore();
    if (active && property in active) return active[property];
    return Reflect.get(target, property, receiver);
  },
  set(target, property, value, receiver) {
    const active = environmentStorage.getStore();
    if (active) {
      active[property] = value;
      return true;
    }
    return Reflect.set(target, property, value, receiver);
  },
});

/// Builds the immutable-for-others environment snapshot of one session.
export function createEnvironment({ paths = {}, context = {} } = {}) {
  const snapshot = { ...baseEnvironment };
  snapshot.assetsPath = paths.assetsPath ?? "";
  snapshot.extensionPath = paths.extensionPath ?? "";
  snapshot.supportPath = paths.supportPath ?? paths.extensionPath ?? "";
  const theme = context.appearance === "light" ? "light" : "dark";
  snapshot.theme = theme;
  snapshot.appearance = theme;
  snapshot.textColor = theme === "light" ? "#1c1c1e" : "#e8eaf0";
  if (typeof context.commandName === "string") snapshot.commandName = context.commandName;
  if (typeof context.commandMode === "string" && context.commandMode !== "") {
    snapshot.commandMode = context.commandMode;
  }
  if (typeof context.launchType === "string" && context.launchType !== "") {
    snapshot.launchType = context.launchType;
  }
  if (typeof context.extensionName === "string") {
    snapshot.extensionName = context.extensionName;
  }
  if (typeof context.extensionVersion === "string") {
    snapshot.extensionVersion = context.extensionVersion;
  }
  if (typeof context.locale === "string" && context.locale !== "") {
    snapshot.locale = context.locale;
  }
  return snapshot;
}

export function runWithEnvironment(snapshot, callback) {
  return environmentStorage.run(snapshot, callback);
}

//! Fills the paths of the environment of the running session.
//!
//! The environment belongs to a session, and a session is what knows where
//! the extension lives. The host sets the paths when the session starts.
export function setEnvironmentPaths({ assetsPath, extensionPath, supportPath }) {
  baseEnvironment.assetsPath = assetsPath ?? "";
  baseEnvironment.extensionPath = extensionPath ?? "";
  baseEnvironment.supportPath = supportPath ?? extensionPath ?? "";
}

export function setEnvironmentContext({
  appearance,
  commandName,
  commandMode,
  launchType,
  extensionName,
  locale,
} = {}) {
  const theme = appearance === "light" ? "light" : "dark";
  baseEnvironment.theme = theme;
  baseEnvironment.appearance = theme;
  baseEnvironment.textColor = theme === "light" ? "#1c1c1e" : "#e8eaf0";
  if (typeof commandName === "string") {
    baseEnvironment.commandName = commandName;
  }
  if (typeof commandMode === "string" && commandMode !== "") {
    baseEnvironment.commandMode = commandMode;
  }
  if (typeof launchType === "string" && launchType !== "") {
    baseEnvironment.launchType = launchType;
  }
  if (typeof extensionName === "string") {
    baseEnvironment.extensionName = extensionName;
  }
  if (typeof locale === "string" && locale !== "") {
    baseEnvironment.locale = locale;
  }
}

export const LaunchType = Object.freeze({
  UserInitiated: "userInitiated",
  Background: "background",
  Raycast: "raycast",
});

export const Toast = {
  Style: { Success: "success", Info: "info", Warning: "warning", Failure: "error", Error: "error" },
  Priority: { Primary: "primary", Secondary: "secondary" },
};

const TOAST_STYLE = {
  SUCCESS: "success",
  INFO: "info",
  WARNING: "warning",
  FAILURE: "error",
  ANIMATED: "info",
};

export async function showToast(options = {}) {
  const style = typeof options.style === "string" ? options.style : Toast.Style.Info;
  await hostCall("System", "showToast", [
    {
      // Raycast spells its styles in caps; the host takes the lower-case word.
      style: TOAST_STYLE[style.toUpperCase()] ?? style,
      title: String(options.title ?? ""),
      message: options.message === undefined ? undefined : String(options.message),
    },
  ]);
}

export async function showHUD(title) {
  await hostCall("System", "showHud", [{ title: String(title ?? "") }]);
}

export async function confirmAlert(options = {}) {
  const primary = options.primaryAction ?? {};
  const dismiss = options.dismissAction ?? {};
  try {
    const confirmed = await hostCall("System", "confirmAlert", [
      {
        title: String(options.title ?? ""),
        message: options.message === undefined ? undefined : String(options.message),
        primaryTitle: primary.title === undefined ? undefined : String(primary.title),
        primaryStyle: typeof primary.style === "string" ? primary.style : "default",
        dismissTitle: dismiss.title === undefined ? undefined : String(dismiss.title),
      },
    ]);
    return confirmed === true;
  } catch {
    return false;
  }
}

export async function open(target) {
  await hostCall("System", "open", [{ target: String(target ?? "") }]);
}

export async function closeMainWindow() {
  await hostCall("System", "closeMainWindow", []);
}

export async function popToRoot(options) {
  const clearSearchBar = Boolean(options && typeof options === "object" && options.clearSearchBar);
  await hostCall("System", "popToRoot", [{ clearSearchBar }]);
}

export function clearSearchBar() {
  return Promise.resolve();
}

export function trash() {
  return unsupported("trash");
}

export function showInFinder() {
  return unsupported("showInFinder");
}

export function getApplications(path) {
  return hostCall("System", "getApplications", path ? [{ path: String(path) }] : []);
}

export function getDefaultApplication() {
  return unsupported("getDefaultApplication");
}

export function getFrontmostApplication() {
  return hostCall("System", "getFrontmostApplication", []);
}

export function getSelectedText(options = {}) {
  return hostCall("System", "getSelectedText", [], { signal: options?.signal });
}

export function getSelectedFinderItems() {
  return hostCall("System", "getSelectedFinderItems", []);
}

const browserBridge = createBrowserExtensionBridge(hostCall, unsupported);

export function getFrontmostBrowserTab() {
  return browserBridge.getFrontmostBrowserTab();
}

export function captureException() {
  return Promise.resolve();
}

export function launchCommand(options = {}) {
  return hostCall("System", "launchCommand", [options]);
}

export function updateCommandMetadata() {
  return Promise.resolve();
}

export function openExtensionPreferences() {
  return hostCall("System", "openExtensionPreferences", []);
}

export function openCommandPreferences() {
  return hostCall("System", "openCommandPreferences", []);
}

//! Namespaces a bundle may import but Flickdash cannot serve. They exist so the
//! import resolves; calling one gives the plugin a readable reason.
function rejectingNamespace(name, members) {
  const target = {};
  for (const member of members) target[member] = () => unsupported(`${name}.${member}`);
  return Object.freeze(target);
}

export const AI = Object.freeze({
  ...rejectingNamespace("AI", ["ask", "experimental_decide", "refreshModels"]),
  Model: Object.freeze({}),
  Creativity: Object.freeze({}),
});

export const BrowserExtension = browserBridge.BrowserExtension;

export const WindowManagement = Object.freeze({
  DesktopType: Object.freeze({ User: "User", FullScreen: "FullScreen" }),
  getWindowsOnActiveDesktop: () => hostCall("WindowManagement", "getWindowsOnActiveDesktop", []),
  getActiveWindow: () => hostCall("WindowManagement", "getActiveWindow", []),
  getDesktops: () => hostCall("WindowManagement", "getDesktops", []),
  setWindowBounds: (windowId, bounds) => {
    const request = normalizeWindowBoundsRequest(windowId, bounds);
    return hostCall("WindowManagement", "setWindowBounds", [request]);
  },
});

//! Builds the request of `WindowManagement.setWindowBounds`.
//!
//! The call may arrive as `(windowId, bounds)` or as one object holding both,
//! because plugins written against different versions of the API use both
//! shapes. The numbers are checked here, so a broken request never reaches
//! the host.
function normalizeWindowBoundsRequest(windowId, bounds) {
  const source = bounds && typeof bounds === "object" ? bounds : windowId;
  const id = bounds && typeof bounds === "object" ? windowId : source?.windowId;
  const rect = bounds && typeof bounds === "object" ? bounds : source?.bounds ?? source;
  if (!Number.isInteger(id) || id <= 0) {
    throw new Error("error.window.invalid_window_id");
  }
  if (!rect || typeof rect !== "object") {
    throw new Error("error.window.invalid_rect");
  }
  const x = Number(rect.x);
  const y = Number(rect.y);
  const width = Number(rect.width);
  const height = Number(rect.height);
  if (![x, y, width, height].every((value) => Number.isFinite(value))) {
    throw new Error("error.window.invalid_rect");
  }
  if (width <= 0 || height <= 0) {
    throw new Error("error.window.invalid_rect");
  }
  return {
    windowId: id,
    bounds: { x: Math.trunc(x), y: Math.trunc(y), width: Math.trunc(width), height: Math.trunc(height) },
  };
}

const OAuthRedirectMethod = Object.freeze({
  Web: "web",
  App: "app",
  AppURI: "appURI",
  ClientIdMetadataDocument: "clientIdMetadataDocument",
});

export class PKCEClient {
  constructor(options = {}) {
    this.redirectMethod = options.redirectMethod ?? OAuthRedirectMethod.Web;
    this.providerName = options.providerName ?? "";
    this.providerIcon = options.providerIcon;
    this.providerId = options.providerId ?? this.providerName;
    this.description = options.description;
  }

  async authorizationRequest(options = {}) {
    return hostCall("OAuth", "authorizationRequest", [
      {
        providerId: this.providerId,
        providerName: this.providerName,
        redirectMethod: this.redirectMethod,
        endpoint: options.endpoint,
        clientId: options.clientId,
        scope: options.scope,
        extraParameters: options.extraParameters,
      },
    ]);
  }

  async authorize(options = {}) {
    return hostCall("OAuth", "authorize", [
      {
        providerId: this.providerId,
        providerName: this.providerName,
        redirectMethod: this.redirectMethod,
        ...options,
      },
    ]);
  }

  async getTokens() {
    const result = await hostCall("OAuth", "getTokens", [{ providerId: this.providerId }]);
    return result ?? undefined;
  }

  async setTokens(tokens) {
    await hostCall("OAuth", "setTokens", [{ providerId: this.providerId, tokens }]);
  }

  async removeTokens() {
    await hostCall("OAuth", "removeTokens", [{ providerId: this.providerId }]);
  }
}

export const OAuth = Object.freeze({
  RedirectMethod: OAuthRedirectMethod,
  PKCEClient,
  ...rejectingNamespace("OAuth", ["authorize", "refreshAccessToken", "getAccessToken"]),
});

//! Structured host-mediated networking.
//!
//! No request is sent from the Node runtime's own network stack: the URL,
//! method, headers, body and timeout travel to the Rust host, which checks the
//! plugin's declared domains before opening a socket. The returned response is
//! a small, serialisable value; `text()` and `json()` are conveniences over
//! `body` and never trigger an extra request.
export const Network = Object.freeze({
  async fetch(input, init = {}) {
    const request = normalizeNetworkRequest(input, init);
    const signal = init?.signal ?? (typeof input === "object" ? input?.signal : undefined);
    if (signal?.aborted) throw new FlickdashError("error.cancelled");
    const response = await hostCall("Network", "fetch", [request], { signal });
    const body = typeof response?.body === "string" ? response.body : "";
    const status = typeof response?.status === "number" ? response.status : 0;
    const headers = response?.headers && typeof response.headers === "object" ? response.headers : {};
    const url = typeof response?.url === "string" ? response.url : request.url;
    return Object.freeze({
      ok: response?.ok === true || (status >= 200 && status < 300),
      status,
      headers,
      url,
      body,
      text: async () => body,
      json: async () => JSON.parse(body),
    });
  },
});

function normalizeNetworkRequest(input, init) {
  const source = typeof input === "string" ? { url: input } : (input && typeof input === "object" ? input : {});
  const initValues = init && typeof init === "object" ? init : {};
  const url = String(source.url ?? source.href ?? "");
  const method = String(initValues.method ?? source.method ?? "GET").toUpperCase();
  const rawHeaders = initValues.headers ?? source.headers ?? {};
  const headers = {};
  if (Array.isArray(rawHeaders)) {
    for (const pair of rawHeaders) {
      if (Array.isArray(pair) && pair.length === 2) headers[String(pair[0])] = String(pair[1]);
    }
  } else if (rawHeaders && typeof rawHeaders === "object") {
    for (const [key, value] of Object.entries(rawHeaders)) headers[String(key)] = String(value);
  }
  const bodyValue = initValues.body ?? source.body;
  const body = bodyValue === undefined || bodyValue === null ? undefined : String(bodyValue);
  const timeoutValue = initValues.timeoutMs ?? source.timeoutMs;
  const timeoutMs = Number.isFinite(Number(timeoutValue)) ? Number(timeoutValue) : undefined;
  return { url, method, headers, body, timeoutMs };
}

//! Credentials stored by the host in the operating system credential store.
//!
//! Values are namespaced by the extension that owns the running session and
//! never enter plugin Storage, SQLite, logs or the render tree.
export const Secrets = Object.freeze({
  get: (key) => hostCall("Secrets", "get", [{ key: String(key) }]),
  set: (key, value) => hostCall("Secrets", "set", [{ key: String(key), value: String(value) }]),
  delete: (key) => hostCall("Secrets", "delete", [{ key: String(key) }]),
  list: () => hostCall("Secrets", "list", []),
});

export function getPreferenceValues(preferences = {}) {
  return structuredClone(preferences);
}

// Deprecated flat aliases that shipped bundles still import.
export const copyTextToClipboard = (text) => Clipboard.copy(text);
export const pasteText = (text) => Clipboard.paste(text);
export const clearClipboard = () => Clipboard.clear();
export const getLocalStorageItem = LocalStorage.getItem;
export const setLocalStorageItem = LocalStorage.setItem;
export const removeLocalStorageItem = LocalStorage.removeItem;
export const allLocalStorageItems = LocalStorage.allItems;
export const clearLocalStorage = LocalStorage.clear;
export const randomId = () => Math.random().toString(36).slice(2);
export const ActionPanelItem = Action;
export const ActionPanelSection = ActionPanel.Section;
export const ActionPanelSubmenu = ActionPanel.Submenu;
export const CopyToClipboardAction = Action.CopyToClipboard;
export const OpenInBrowserAction = Action.OpenInBrowser;
export const OpenAction = Action.Open;
export const PasteAction = Action.Paste;
export const PushAction = Action.Push;
export const ShowInFinderAction = Action.Trash;
export const SubmitFormAction = Action.SubmitForm;
export const TrashAction = Action.Trash;
export const ImageMask = Image.Mask;
export const ToastStyle = Toast.Style;
export const AlertActionStyle = Alert.ActionStyle;

export { List, Detail, ActionPanel, Action, MenuBarExtra, FormContext };
