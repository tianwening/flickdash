import { useState } from "react";
import { Action, ActionPanel, Detail, Form, showToast, useNavigation } from "@flickdash/api";
import { convertTimestamp, type TimestampUnit } from "../lib/conversions";
import { t } from "../lib/i18n";

function TimestampDetail({
  iso,
  utc,
  local,
  unixSeconds,
  unixMilliseconds,
}: {
  iso: string;
  utc: string;
  local: string;
  unixSeconds: string;
  unixMilliseconds: string;
}) {
  return (
    <Detail
      navigationTitle={t("timestamp.title")}
      markdown={`# ${t("timestamp.title")}\n\n\`\`\`\n${iso}\n\`\`\``}
      metadata={
        <Detail.Metadata>
          <Detail.Metadata.Label title={t("timestamp.iso")} text={iso} />
          <Detail.Metadata.Label title={t("timestamp.utc")} text={utc} />
          <Detail.Metadata.Label title={t("timestamp.local")} text={local} />
          <Detail.Metadata.Label title={t("timestamp.seconds")} text={unixSeconds} />
          <Detail.Metadata.Label title={t("timestamp.milliseconds")} text={unixMilliseconds} />
        </Detail.Metadata>
      }
      actions={
        <ActionPanel>
          <Action.CopyToClipboard title={t("action.copyIso")} content={iso} autoFocus />
          <Action.CopyToClipboard title={t("action.copySeconds")} content={unixSeconds} />
          <Action.CopyToClipboard title={t("action.copyMilliseconds")} content={unixMilliseconds} />
        </ActionPanel>
      }
    />
  );
}

export default function TimestampCommand() {
  const { push } = useNavigation();
  const [error, setError] = useState<string | undefined>();

  const submit = (values: Record<string, unknown>) => {
    const unit = String(values.unit ?? "auto") as TimestampUnit;
    const result = convertTimestamp(String(values.timestamp ?? ""), { unit });
    if (!result.ok) {
      const message = t(result.code);
      setError(message);
      void showToast({ style: "error", title: message });
      return;
    }
    setError(undefined);
    push(
      <TimestampDetail
        iso={result.iso}
        utc={result.utc}
        local={result.local}
        unixSeconds={result.unixSeconds}
        unixMilliseconds={result.unixMilliseconds}
      />,
    );
  };

  return (
    <Form
      actions={
        <ActionPanel>
          <Action.SubmitForm title={t("action.convert")} onSubmit={submit} autoFocus />
        </ActionPanel>
      }
    >
      <Form.TextField
        id="timestamp"
        title={t("field.timestamp")}
        placeholder={t("timestamp.placeholder")}
        error={error}
        onChange={() => setError(undefined)}
      />
      <Form.Dropdown id="unit" title={t("field.unit")} defaultValue="auto">
        <Form.Dropdown.Item value="auto" title={t("timestamp.unit.auto")} />
        <Form.Dropdown.Item value="seconds" title={t("timestamp.unit.seconds")} />
        <Form.Dropdown.Item value="milliseconds" title={t("timestamp.unit.milliseconds")} />
      </Form.Dropdown>
    </Form>
  );
}
