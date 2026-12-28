import type { ReactNode } from "react";
import { Action, ActionPanel, Detail } from "@flickdash/api";
import { t } from "../lib/i18n";

const PREVIEW_LIMIT = 16_000;

function codeBlock(value: string): string {
  const fence = value.includes("```") ? "````" : "```";
  return `${fence}\n${value}\n${fence}`;
}

export function ResultDetail({
  title,
  value,
  extraActions,
}: {
  title: string;
  value: string;
  extraActions?: ReactNode;
}) {
  const truncated = value.length > PREVIEW_LIMIT;
  const preview = truncated ? `${value.slice(0, PREVIEW_LIMIT)}…` : value;
  const markdown = `# ${title}\n\n${codeBlock(preview)}${truncated ? `\n\n_${t("result.truncated")}_` : ""}`;
  return (
    <Detail
      navigationTitle={title}
      markdown={markdown}
      actions={
        <ActionPanel>
          <Action.CopyToClipboard title={t("action.copyResult")} content={value} autoFocus />
          {extraActions}
        </ActionPanel>
      }
    />
  );
}
