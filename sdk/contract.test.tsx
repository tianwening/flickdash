import {
  Action,
  ActionPanel,
  Alert,
  Clipboard,
  Color,
  Detail,
  Form,
  Grid,
  Icon,
  List,
  Network,
  OAuth,
  Secrets,
  Storage,
  Toast,
  confirmAlert,
  environment,
  getPreferenceValues,
  getSelectedText,
  showToast,
} from "@flickdash/api";

// Enforced positives.
<List isShowingDetail searchBarPlaceholder="Search" filtering={false}>
  <List.Dropdown defaultValue="all">
    <List.Dropdown.Item value="all" title="All" />
  </List.Dropdown>
  <List.Item
    id="demo"
    title="Demo"
    subtitle="Stable item"
    icon={Icon.Globe}
    detail={<List.Item.Detail markdown="**preview**" />}
  />
</List>;
<Grid columns={3} aspectRatio="16/9">
  <Grid.Item id="tile" title="Tile" content={Icon.Document} />
</Grid>;
<Detail markdown="body" metadata={<Detail.Metadata><Detail.Metadata.Label title="Key" text="Value" /></Detail.Metadata>} />;
<Form>
  <Form.TextField id="input" title="Input" />
  <Form.PasswordField id="secret" title="Key" />
  <Form.Dropdown id="mode" title="Mode" defaultValue="json">
    <Form.Dropdown.Item value="json" title="JSON" />
  </Form.Dropdown>
  <Form.DatePicker id="date" title="Date" />
  <Form.TagPicker id="tags" title="Tags">
    <Form.TagPicker.Item value="one" title="One" />
  </Form.TagPicker>
  <Form.FilePicker id="files" title="Files" allowMultipleSelection />
  <Form.Separator />
  <Form.Description text="Helpful text" />
  <Form.LinkAccessory target="https://example.com" text="Docs" />
</Form>;
<ActionPanel>
  <Action.CopyToClipboard content="text" autoFocus />
  <Action.Paste content="text" />
  <Action.OpenInBrowser url="https://example.com" />
  <Action.Open target="https://example.com" />
  <Action.SubmitForm title="Run" onSubmit={() => undefined} />
  <ActionPanel.Submenu title="More">
    <Action title="Nested" onAction={() => undefined} />
  </ActionPanel.Submenu>
</ActionPanel>;

void Clipboard.readText({ signal: new AbortController().signal });
void Clipboard.copy("text");
void Clipboard.paste("text");
void Clipboard.clear();
void Storage.setItem("key", "value");
void showToast({ title: "Saved", style: Toast.Style.Warning });
void confirmAlert({
  title: "Delete?",
  primaryAction: { title: "Delete", style: Alert.ActionStyle.Destructive },
  dismissAction: { title: "Cancel" },
});
void Network.fetch("https://example.invalid", {
  method: "POST",
  headers: { "content-type": "application/json" },
  body: "{}",
  timeoutMs: 5000,
});
void Secrets.set("token", "value");
void Secrets.get("token");
void Secrets.delete("token");
void Secrets.list();
const oauth = new OAuth.PKCEClient({
  providerName: "Example",
  redirectMethod: OAuth.RedirectMethod.Web,
});
void oauth.authorizationRequest({ scope: "read" });
void oauth.getTokens();
void oauth.removeTokens();
void environment.locale.startsWith("zh");

interface ContractPreferences {
  label: string;
  retries?: number;
}
const contractPreferences = getPreferenceValues<ContractPreferences>();
void contractPreferences.label;
// @ts-expect-error Preference types must describe an object.
void getPreferenceValues<number>();
void Color.Red;

// Enforced negatives.
// @ts-expect-error Stable target identity is required.
<List.Item title="demo" />;
// @ts-expect-error Styling belongs to the host.
<List className="demo" />;
// @ts-expect-error The clipboard contract accepts text.
void Clipboard.copy(42);
// @ts-expect-error Stored values must be strings.
void Storage.setItem("demo", {});
// @ts-expect-error A detail needs markdown text, not a component.
<Detail markdown={<span>unsafe</span>} />;
// @ts-expect-error Every form field needs a stable string id.
<Form.TextField title="Missing id" />;
// @ts-expect-error DatePicker needs a stable string id.
<Form.DatePicker title="Missing id" />;
// @ts-expect-error Dropdown items need a value.
<List.Dropdown.Item title="No value" />;
// @ts-expect-error SubmitForm needs a handler.
<Action.SubmitForm title="Submit" />;
// @ts-expect-error Header values must be strings.
void Network.fetch("https://example.invalid", { headers: { authorization: 42 } });
// @ts-expect-error A secret is always a string.
void Secrets.set("token", { value: "raw" });
// @ts-expect-error Selection reads accept only a cancellation signal.
void getSelectedText({ timeout: 100 });
// @ts-expect-error Unknown toast style.
void showToast({ title: "Oops", style: "fatal" });
// @ts-expect-error Unknown OAuth redirect method.
void new OAuth.PKCEClient({ redirectMethod: "implicit" });
// @ts-expect-error Environment is read-only.
void (environment.locale = "other");
