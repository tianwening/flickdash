import { useState } from "react";
import { Action, ActionPanel, Form, showToast, useNavigation } from "@flickdash/api";
import { ResultDetail } from "../components/ResultDetail";
import { formatJson } from "../lib/conversions";
import { t } from "../lib/i18n";

export default function JsonCommand() {
  const { push } = useNavigation();
  const [error, setError] = useState<string | undefined>();

  const submit = (values: Record<string, unknown>) => {
    const mode = values.mode === "minify" ? "minify" : "pretty";
    const result = formatJson(String(values.input ?? ""), mode);
    if (!result.ok) {
      const message = t(result.code);
      setError(message);
      void showToast({ style: "error", title: message });
      return;
    }
    setError(undefined);
    push(
      <ResultDetail
        title={t(mode === "minify" ? "json.title.minify" : "json.title.pretty")}
        value={result.value}
      />,
    );
  };

  return (
    <Form
      actions={
        <ActionPanel>
          <Action.SubmitForm title={t("action.format")} onSubmit={submit} autoFocus />
        </ActionPanel>
      }
    >
      <Form.TextArea
        id="input"
        title={t("field.input")}
        placeholder={t("json.placeholder")}
        error={error}
        maxLength={1_000_000}
        required
        onChange={() => setError(undefined)}
      />
      <Form.Dropdown id="mode" title={t("field.mode")} defaultValue="pretty">
        <Form.Dropdown.Item value="pretty" title={t("json.mode.pretty")} />
        <Form.Dropdown.Item value="minify" title={t("json.mode.minify")} />
      </Form.Dropdown>
    </Form>
  );
}
