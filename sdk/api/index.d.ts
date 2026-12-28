import type {
  FunctionComponent as Component,
  ReactElement,
  ReactNode,
} from "react";

/**
 * @flickdash/api 1.0 preview.
 *
 * The host renders every visual tree. Plugins never receive HTML, CSS, DOM or
 * Tauri objects; they describe intent and the launcher owns layout, theme,
 * focus, keyboard navigation and scrolling.
 */

export type Icon =
  | string
  | {
      source: string;
      tintColor?: string;
      mask?: "circle" | "roundedRectangle";
    };

/** Canonical icon names accepted by the host. */
export const Icon: Readonly<Record<string, Icon>>;

export const Color: Readonly<Record<string, string>>;

export type ShortcutKey =
  | string
  | {
      modifiers: Array<"cmd" | "ctrl" | "alt" | "shift">;
      key: string;
    };

export const ActionStyle: Readonly<{
  Regular: "regular";
  Destructive: "destructive";
}>;

export const Alert: Readonly<{
  ActionStyle: Readonly<{
    Default: "default";
    Cancel: "cancel";
    Destructive: "destructive";
  }>;
}>;

export const Toast: Readonly<{
  Style: Readonly<{
    Success: "success";
    Info: "info";
    Warning: "warning";
    Failure: "error";
    Error: "error";
  }>;
}>;

interface Children {
  children?: ReactNode;
}

interface Actions {
  actions?: ReactElement;
}

interface DropdownItemProps {
  value: string;
  title: string;
  icon?: Icon;
}

interface DropdownSectionProps extends Children {
  title?: string;
}

export interface DropdownProps extends Children {
  id?: string;
  title?: string;
  tooltip?: string;
  placeholder?: string;
  defaultValue?: string;
  value?: string;
  onChange?: (value: string) => void;
  error?: string;
  info?: string;
  disabled?: boolean;
}

interface DropdownComponent extends Component<DropdownProps> {
  Item: Component<DropdownItemProps>;
  Section: Component<DropdownSectionProps>;
}

interface CollectionProps extends Children, Actions {
  isLoading?: boolean;
  searchBarPlaceholder?: string;
  onSearchTextChange?: (text: string) => void;
  filtering?: boolean;
  searchBarAccessory?: ReactElement;
}

export interface ListProps extends CollectionProps {
  isShowingDetail?: boolean;
  navigationTitle?: string;
}

export interface ListItemProps extends Actions {
  id: string;
  title: string;
  subtitle?: string;
  icon?: Icon;
  detail?: ReactElement;
}

export interface ListItemDetailProps extends Actions {
  markdown?: string;
  metadata?: ReactElement;
  isLoading?: boolean;
}

export interface DetailProps extends Actions {
  navigationTitle?: string;
  markdown?: string;
  metadata?: ReactElement;
  isLoading?: boolean;
}

export type GridItemProps = ListItemProps & {
  content?: Icon;
};

export interface GridProps extends CollectionProps {
  columns?: number;
  aspectRatio?: "1" | "3/2" | "2/3" | "4/3" | "3/4" | "16/9" | "9/16";
  inset?: "none" | "small" | "medium" | "large";
  itemSize?: "small" | "medium" | "large";
}

type SectionProps = Children & { title?: string };
type Section = Component<SectionProps>;
type EmptyViewProps = { title: string; description?: string; actions?: ReactElement };

export const List: Component<ListProps> & {
  Item: Component<ListItemProps> & { Detail: Component<ListItemDetailProps> };
  Section: Section;
  EmptyView: Component<EmptyViewProps>;
  Dropdown: DropdownComponent;
};

export const Grid: Component<GridProps> & {
  Item: Component<GridItemProps>;
  Section: Section;
  EmptyView: Component<EmptyViewProps>;
  Dropdown: DropdownComponent;
};

export const Detail: Component<DetailProps> & {
  Metadata: Component<Children> & {
    Label: Component<{ title: string; text?: string; icon?: Icon }>;
    Link: Component<{ title: string; target: string; text?: string }>;
    Separator: Component<Record<string, never>>;
    TagList: Component<{ title?: string }> & {
      Item: Component<{ text: string; color?: string }>;
    };
  };
};

interface FieldBase<T> {
  id: string;
  title?: string;
  defaultValue?: T;
  value?: T;
  placeholder?: string;
  info?: string;
  error?: string;
  required?: boolean;
  disabled?: boolean;
  autoFocus?: boolean;
  onChange?: (value: T) => void;
}

export const Form: Component<Children & Actions & { isLoading?: boolean }> & {
  TextField: Component<FieldBase<string> & { minLength?: number; maxLength?: number }>;
  PasswordField: Component<FieldBase<string> & { minLength?: number; maxLength?: number }>;
  TextArea: Component<FieldBase<string> & { minLength?: number; maxLength?: number }>;
  Checkbox: Component<FieldBase<boolean> & { label?: string }>;
  Dropdown: DropdownComponent;
  DatePicker: Component<FieldBase<string | Date> & { min?: string; max?: string }>;
  TagPicker: Component<FieldBase<string[]> & Children> & {
    Item: Component<{ value: string; title: string }>;
  };
  FilePicker: Component<
    FieldBase<string[]> & { allowMultipleSelection?: boolean; canChooseDirectories?: boolean }
  >;
  Separator: Component<Record<string, never>>;
  Description: Component<{ title?: string; text: string }>;
  LinkAccessory: Component<{ target: string; text?: string; title?: string }>;
  useFormValues(): Record<string, unknown>;
};

export interface ActionProps {
  title: string;
  subtitle?: string;
  icon?: Icon;
  onAction: () => void | Promise<void>;
  disabled?: boolean;
  style?: "regular" | "destructive";
  shortcut?: ShortcutKey;
  autoFocus?: boolean;
}

export interface ConvenienceActionProps {
  title?: string;
  icon?: Icon;
  shortcut?: ShortcutKey;
  autoFocus?: boolean;
  disabled?: boolean;
  style?: "regular" | "destructive";
}

export const ActionPanel: Component<Children> & {
  Section: Section;
  Submenu: Component<Children & { title?: string }>;
};

export const Action: Component<ActionProps> & {
  CopyToClipboard: Component<
    ConvenienceActionProps & {
      content: string;
      onCopy?: (content: string) => void;
    }
  >;
  Paste: Component<
    ConvenienceActionProps & {
      content: string;
      onPaste?: (content: string) => void;
    }
  >;
  OpenInBrowser: Component<
    ConvenienceActionProps & {
      url: string;
      onOpen?: (url: string) => void;
    }
  >;
  Open: Component<
    ConvenienceActionProps & {
      target: string;
      onOpen?: (target: string) => void;
    }
  >;
  SubmitForm: Component<
    ConvenienceActionProps & {
      onSubmit: (values: Record<string, unknown>) => void | Promise<void>;
    }
  >;
  Push: Component<
    ConvenienceActionProps & {
      target: ReactElement;
      onPush?: () => void;
    }
  >;
};

export interface StorageApi {
  getItem(key: string): Promise<string | undefined>;
  setItem(key: string, value: string): Promise<void>;
  removeItem(key: string): Promise<void>;
}

export interface ClipboardApi {
  readText(options?: { signal?: AbortSignal }): Promise<string>;
  copy(text: string): Promise<void>;
  paste(text: string): Promise<void>;
  clear(): Promise<void>;
}

export const Clipboard: ClipboardApi;
export const Storage: StorageApi;

export function getSelectedText(options?: { signal?: AbortSignal }): Promise<string | null>;
export function getPreferenceValues<
  T extends object = Record<string, unknown>,
>(): T;

export interface NavigationApi {
  push(element: ReactElement): void;
  pop(): void;
}

export function useNavigation(): NavigationApi;
export function popToRoot(options?: { clearSearchBar?: boolean }): Promise<void>;
export function closeMainWindow(): Promise<void>;
export function showHUD(title: string): Promise<void>;
export function showToast(options: {
  title: string;
  message?: string;
  style?: "success" | "error" | "info" | "warning";
}): Promise<void>;
export function confirmAlert(options: {
  title: string;
  message?: string;
  primaryAction?: {
    title?: string;
    style?: "default" | "destructive";
  };
  dismissAction?: { title?: string };
}): Promise<boolean>;
export function open(target: string): Promise<void>;

export interface NetworkRequestOptions {
  method?: "GET" | "POST" | "PUT" | "PATCH" | "DELETE" | "HEAD" | string;
  headers?: Record<string, string>;
  body?: string;
  timeoutMs?: number;
  signal?: AbortSignal;
}

export interface NetworkResponse {
  readonly ok: boolean;
  readonly status: number;
  readonly headers: Readonly<Record<string, string>>;
  readonly url: string;
  readonly body: string;
  text(): Promise<string>;
  json<T = unknown>(): Promise<T>;
}

export const Network: Readonly<{
  fetch(
    input: string | ({ url: string } & NetworkRequestOptions),
    init?: NetworkRequestOptions,
  ): Promise<NetworkResponse>;
}>;

export const Secrets: Readonly<{
  get(key: string): Promise<string | null>;
  set(key: string, value: string): Promise<void>;
  delete(key: string): Promise<void>;
  list(): Promise<string[]>;
}>;

export interface OAuthTokenSet {
  accessToken: string;
  refreshToken?: string;
  scope?: string;
  expiresAt?: number;
}

export interface OAuthClientOptions {
  providerName?: string;
  providerId?: string;
  providerIcon?: Icon;
  redirectMethod?: "web" | "app" | "appURI" | "clientIdMetadataDocument";
  description?: string;
}

export interface OAuthClient {
  authorizationRequest(options?: {
    endpoint?: string;
    clientId?: string;
    scope?: string;
    extraParameters?: Record<string, string>;
  }): Promise<Record<string, unknown>>;
  authorize(options?: Record<string, unknown>): Promise<Record<string, unknown>>;
  getTokens(): Promise<OAuthTokenSet | undefined>;
  setTokens(tokens: OAuthTokenSet): Promise<void>;
  removeTokens(): Promise<void>;
}

/** @deprecated use `OAuthClient`; the runtime class is `OAuth.PKCEClient`. */
export type OAuthPkceClient = OAuthClient;

export const OAuth: Readonly<{
  RedirectMethod: Readonly<{
    Web: "web";
    App: "app";
    AppURI: "appURI";
    ClientIdMetadataDocument: "clientIdMetadataDocument";
  }>;
  PKCEClient: new (options?: OAuthClientOptions) => OAuthClient;
}>;

export const environment: Readonly<{
  platform: "macOS" | "windows" | string;
  isDevelopment: boolean;
  launchType: string;
  commandName: string;
  commandMode: string;
  extensionName: string;
  extensionVersion: string;
  theme: "light" | "dark";
  appearance?: "light" | "dark";
  textColor: string;
  locale: string;
  assetsPath: string;
  extensionPath: string;
  supportPath: string;
}>;

/**
 * Error shape thrown by a host call. `code` is a stable identifier such as
 * `error.permission.denied`, `error.cancelled` or `error.plugin.session_stopped`.
 * Diagnostic text after `: ` may change and must not be parsed.
 */
export class FlickdashError extends Error {
  readonly code: string;
  constructor(code: string, detail?: string);
}

export const cancelledError: () => FlickdashError;
