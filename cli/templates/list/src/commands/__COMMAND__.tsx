import { Action, ActionPanel, List } from "@flickdash/api";

const items = [
  { id: "first", title: "__TITLE__", value: "Synthetic example" },
];

export default function Command() {
  return (
    <List searchBarPlaceholder="Search __TITLE__">
      {items.map((item) => (
        <List.Item
          key={item.id}
          id={item.id}
          title={item.title}
          subtitle={item.value}
          actions={
            <ActionPanel>
              <Action.CopyToClipboard title="Copy value" content={item.value} />
            </ActionPanel>
          }
        />
      ))}
    </List>
  );
}
