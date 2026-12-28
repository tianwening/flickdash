import { Action, ActionPanel, List, getPreferenceValues } from "@flickdash/api";

export default function ListCommand() {
  const { label, copyTitle } = getPreferenceValues();
  return (
    <List>
      <List.Item id="demo" title={String(label ?? "Flickdash")} actions={
        <ActionPanel>
          <Action.CopyToClipboard title={typeof copyTitle === "string" ? copyTitle : undefined} content={String(label ?? "Flickdash")} />
        </ActionPanel>
      } />
    </List>
  );
}
