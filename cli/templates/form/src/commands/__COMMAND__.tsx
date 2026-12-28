import { Action, ActionPanel, Detail, Form, useNavigation } from "@flickdash/api";

interface Values {
  text?: string;
}

export default function Command() {
  const { push } = useNavigation();
  const submit = (values: Record<string, unknown>) => {
    const text = String((values as Values).text ?? "");
    push(
      <Detail
        markdown={`# __TITLE__\n\n${text}`}
        actions={
          <ActionPanel>
            <Action.CopyToClipboard title="Copy result" content={text} />
          </ActionPanel>
        }
      />,
    );
  };
  return (
    <Form
      actions={
        <ActionPanel>
          <Action.SubmitForm title="Submit" onSubmit={submit} />
        </ActionPanel>
      }
    >
      <Form.TextField id="text" title="Input" placeholder="Enter text" required />
    </Form>
  );
}
