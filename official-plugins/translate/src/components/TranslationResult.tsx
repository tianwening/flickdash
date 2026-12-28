import { Action, ActionPanel, Detail } from "@flickdash/api";
import { t } from "../lib/i18n";

export function TranslationResult({
  original,
  translated,
  detected,
}: {
  original: string;
  translated: string;
  detected?: string;
}) {
  const markdown = [
    `# ${t("result.title")}`,
    "",
    translated,
    ...(detected ? ["", t("result.detected", { language: detected })] : []),
  ].join("\n");
  return (
    <Detail
      navigationTitle={t("result.title")}
      markdown={markdown}
      actions={
        <ActionPanel>
          <Action.CopyToClipboard
            title={t("action.copyTranslation")}
            content={translated}
            autoFocus
          />
          <Action.CopyToClipboard title={t("action.copySource")} content={original} />
        </ActionPanel>
      }
    />
  );
}
