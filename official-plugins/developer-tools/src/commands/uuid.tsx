import { useState } from "react";
import { Action, ActionPanel, Detail } from "@flickdash/api";
import { generateUuid } from "../lib/conversions";
import { t } from "../lib/i18n";

export default function UuidCommand() {
  const [value, setValue] = useState(() => generateUuid());

  return (
    <Detail
      navigationTitle={t("uuid.title")}
      markdown={`# ${t("uuid.title")}\n\n\`\`\`\n${value}\n\`\`\``}
      actions={
        <ActionPanel>
          <Action.CopyToClipboard title={t("action.copyUuid")} content={value} autoFocus />
          <Action title={t("action.generateAnother")} onAction={() => setValue(generateUuid())} />
        </ActionPanel>
      }
    />
  );
}
