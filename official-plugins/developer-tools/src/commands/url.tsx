import { useState } from "react";
import { Action, ActionPanel, Form, showToast, useNavigation } from "@flickdash/api";
import { ResultDetail } from "../components/ResultDetail";
import { transformUrl } from "../lib/conversions";
import { t } from "../lib/i18n";

export default function UrlCommand() {
  const { push } = useNavigation();
  const [error, setError] = useState<string | undefined>();

  const submit = (values: Record<string, unknown>) => {
    const mode = values.mode === "decode" ? "decode" : "encode";
    const result = transformUrl(String(values.input ?? ""), mode);
    if (!result.ok) {
      const message = t(result.code);
      setError(message);
      void showToast({ style: "error", title: message });
      return;
    }
    setError(undefined);
    push(
      <ResultDetail
        title={t(mode === "decode" ? "url.title.decode" : "url.title.encode")}
        value={result.value}
      />,
    );
  };

  return (
    <Form
      actions={
        <ActionPanel>
          <Action.SubmitForm title={t("action.encode")} onSubmit={submit} autoFocus />
        </ActionPanel>
      }
    >
      <Form.TextArea
        id="input"
        title={t("field.input")}
        placeholder={t("url.placeholder")}
        error={error}
        maxLength={1_000_000}
        required
        onChange={() => setError(undefined)}
      />
      <Form.Dropdown id="mode" title={t("field.mode")} defaultValue="encode">
        <Form.Dropdown.Item value="encode" title={t("url.mode.encode")} />
        <Form.Dropdown.Item value="decode" title={t("url.mode.decode")} />
      </Form.Dropdown>
    </Form>
  );
}
