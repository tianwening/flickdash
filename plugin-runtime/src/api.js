import {
  createContext,
  createElement as h,
  useCallback,
  useContext,
  useMemo,
  useRef,
  useState,
} from "react";

import { hostCall } from "./host.js";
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

function List(props) {
  const rest = omit(props, ["children", "actions", "searchBarAccessory"]);
  if (rest.filtering === undefined) rest.filtering = props.onSearchTextChange === undefined;
  return h(
    "List",
    rest,
    slot("actions", props.actions),
    slot("searchBarAccessory", props.searchBarAccessory),
    props.children,
  );
}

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

function Detail(props) {
  return h(
    "Detail",
    omit(props, ["children", "actions", "metadata"]),
    slot("actions", props.actions),
    slot("metadata", props.metadata),
    props.children,
  );
}

function ActionPanel(props) {
  return h("ActionPanel", omit(props, ["children"]), props.children);
}
ActionPanel.Section = section("ActionPanel.Section");
ActionPanel.Submenu = function Submenu(props) {
  return h("ActionPanel.Submenu", omit(props, ["children"]), props.children);
};

function Action(props) {
  return h("Action", omit(props, ["children"]));
}

function convenience(displayName, build) {
  const Component = function ConvenienceAction(props) {
    return h(Action, build(props));
  };
  Component.displayName = displayName;
  return Component;
}

Action.CopyToClipboard = convenience("Action.CopyToClipboard", (props) => ({
  title: props.title ?? "Copy to Clipboard",
  icon: props.icon,
  onAction: async () => {
    await hostCall("Clipboard", "copy", [{ text: String(props.content ?? "") }]);
    props.onCopy?.(props.content);
  },
}));

Action.OpenInBrowser = convenience("Action.OpenInBrowser", (props) => ({
  title: props.title ?? "Open in Browser",
  icon: props.icon,
  onAction: async () => {
    await hostCall("System", "open", [{ target: String(props.url ?? "") }]);
    props.onOpen?.(props.url);
  },
}));

Action.Open = convenience("Action.Open", (props) => ({
  title: props.title ?? "Open",
  icon: props.icon,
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
    onAction: () => {
      push(props.target);
      props.onPush?.();
    },
  });
};

export const Clipboard = {
  copy: (text) => hostCall("Clipboard", "copy", [{ text: String(text ?? "") }]),
  readText: () => hostCall("Clipboard", "readText", []),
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
};

export const environment = {
  platform: process.platform === "win32" ? "windows" : "macOS",
  isDevelopment: false,
  launchType: "userInitiated",
  commandName: "",
  extensionName: "",
  supportsOpening: true,
};

export const LaunchType = { UserInitiated: "userInitiated", Background: "background" };

export const Icon = {
  CopyClipboard: "copy-clipboard",
  Globe: "globe",
  Document: "document",
  AppWindow: "app-window",
  Plus: "plus",
  Trash: "trash",
};

export const Toast = {
  Style: { Success: "success", Info: "info", Warning: "warning", Error: "error" },
};

export async function showToast(options) {
  await hostCall("System", "showToast", [
    {
      style: options?.style ?? Toast.Style.Info,
      title: String(options?.title ?? ""),
      message: options?.message === undefined ? undefined : String(options.message),
    },
  ]);
}

export async function showHUD(title) {
  await hostCall("System", "showHud", [{ title: String(title ?? "") }]);
}

export async function open(target) {
  await hostCall("System", "open", [{ target: String(target ?? "") }]);
}

export async function closeMainWindow() {
  await hostCall("System", "closeMainWindow", []);
}

export function getPreferenceValues() {
  return {};
}

export { List, Detail, ActionPanel, Action };
