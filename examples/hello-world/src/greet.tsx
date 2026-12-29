import {
  Action,
  ActionPanel,
  Clipboard,
  Icon,
  List,
  LocalStorage,
  showToast,
} from "@raycast/api";
import { useEffect, useState } from "react";

export default function Greet() {
  const [count, setCount] = useState("0");

  useEffect(() => {
    let cancelled = false;
    LocalStorage.getItem("greet-count").then((value) => {
      if (!cancelled) setCount(value ?? "0");
    });
    return () => {
      cancelled = true;
    };
  }, []);

  async function increment() {
    const next = String(Number(count) + 1);
    setCount(next);
    await LocalStorage.setItem("greet-count", next);
    await showToast({ title: "Counter updated", message: `Now ${next}` });
  }

  return (
    <List searchBarPlaceholder="Search greetings">
      <List.Item
        title="Hello"
        subtitle={`counter: ${count}`}
        actions={
          <ActionPanel>
            <Action
              title="Copy Greeting"
              icon={Icon.CopyClipboard}
              onAction={async () => {
                await Clipboard.copy(`Hello from Flickdash (${count})`);
                await showToast({ title: "Copied to clipboard" });
              }}
            />
            <Action title="Increment Counter" icon={Icon.Plus} onAction={increment} />
            <Action.OpenInBrowser
              title="Open Raycast Docs"
              url="https://developers.raycast.com"
            />
          </ActionPanel>
        }
      />
      <List.Item
        title="Goodbye"
        subtitle="say farewell"
        actions={
          <ActionPanel>
            <Action
              title="Copy Farewell"
              onAction={() => Clipboard.copy("Goodbye from Flickdash")}
            />
          </ActionPanel>
        }
      />
    </List>
  );
}
