import { createElement } from "react";
import {
  Action, ActionPanel, List, Grid, Form, Detail, Clipboard, LocalStorage,
  useNavigation, closeMainWindow, popToRoot, showHUD, showToast, confirmAlert, open,
  getSelectedText, Network, Secrets, OAuth, Icon, Color, ActionStyle,
  Alert, Toast, environment,
} from "./api.js";
import { FlickdashError, cancelledError } from "./host.js";

// Export a deliberately small surface. Never attach properties to the shared
// compatibility components. This is an API contract, not a security sandbox.
function component(base, members = {}) {
  return Object.freeze(Object.assign((props) => createElement(base, props), members));
}

function PasteAction(props) {
  return createElement(Action, {
    title: props.title ?? "plugin.action.pasteInActiveApp",
    icon: props.icon ?? Icon.Clipboard,
    shortcut: props.shortcut,
    autoFocus: props.autoFocus,
    disabled: props.disabled,
    style: props.style,
    onAction: async () => {
      await Clipboard.paste(String(props.content ?? ""));
      props.onPaste?.(props.content);
    },
  });
}

const components = {
  List: component(List, {
    Item: component(List.Item, { Detail: component(List.Item.Detail) }),
    Section: List.Section, EmptyView: List.EmptyView, Dropdown: component(List.Dropdown, {
      Item: List.Dropdown.Item, Section: List.Dropdown.Section,
    }),
  }),
  Grid: component(Grid, {
    Item: Grid.Item,
    Section: Grid.Section,
    EmptyView: Grid.EmptyView,
    Dropdown: component(Grid.Dropdown, {
      Item: Grid.Dropdown.Item,
      Section: Grid.Dropdown.Section,
    }),
  }),
  Detail: component(Detail, { Metadata: component(Detail.Metadata, {
    Label: Detail.Metadata.Label, Link: Detail.Metadata.Link,
    Separator: Detail.Metadata.Separator, TagList: Detail.Metadata.TagList,
  }) }),
  Form: component(Form, {
    TextField: Form.TextField, PasswordField: Form.PasswordField,
    TextArea: Form.TextArea, Checkbox: Form.Checkbox,
    Dropdown: component(Form.Dropdown, { Item: Form.Dropdown.Item, Section: Form.Dropdown.Section }),
    DatePicker: Form.DatePicker, TagPicker: Form.TagPicker, FilePicker: Form.FilePicker,
    Separator: Form.Separator, Description: Form.Description,
    LinkAccessory: Form.LinkAccessory, useFormValues: Form.useFormValues,
  }),
  ActionPanel: component(ActionPanel, {
    Section: ActionPanel.Section,
    Submenu: ActionPanel.Submenu,
  }),
  Action: component(Action, {
    CopyToClipboard: Action.CopyToClipboard, OpenInBrowser: Action.OpenInBrowser,
    SubmitForm: Action.SubmitForm, Open: Action.Open, Push: Action.Push,
    Paste: PasteAction,
  }),
};

export function createFlickdashApi(getPreferenceValues, environmentOverride) {
  return Object.freeze({
    ...components, getPreferenceValues, useNavigation, closeMainWindow, popToRoot,
    showHUD, showToast, confirmAlert, open, getSelectedText,
    Network, Secrets, OAuth, Icon, Color, ActionStyle, Alert, Toast,
    environment: environmentOverride ?? environment,
    FlickdashError, cancelledError,
    Clipboard: Object.freeze({
      readText: Clipboard.readText, copy: Clipboard.copy,
      paste: Clipboard.paste, clear: Clipboard.clear,
    }),
    Storage: Object.freeze({
      getItem: LocalStorage.getItem, setItem: LocalStorage.setItem, removeItem: LocalStorage.removeItem,
    }),
  });
}
