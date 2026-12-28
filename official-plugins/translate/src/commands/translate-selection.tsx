import { useEffect, useState } from "react";
import { Action, ActionPanel, Detail, Form, getSelectedText } from "@flickdash/api";
import { useTranslation } from "../hooks/useTranslation";
import { SOURCE_LANGUAGES, TARGET_LANGUAGES, normalizeTarget } from "../lib/deepl";
import { t } from "../lib/i18n";

export default function TranslateSelectionCommand() {
  const { busy, error, setError, cancel, translate, forgetKey, preferences } =
    useTranslation();
  const [selection, setSelection] = useState<string | null>(null);
  const [selectionError, setSelectionError] = useState<string | undefined>();

  useEffect(() => {
    let active = true;
    getSelectedText()
      .then((text) => {
        if (!active) return;
        setSelection(text ?? "");
      })
      .catch(() => {
        if (!active) return;
        setSelection("");
        setSelectionError(t("error.translate.selection"));
      });
    return () => {
      active = false;
    };
  }, []);

  if (selection === null) {
    return <Detail isLoading markdown={t("selection.loading")} />;
  }

  const visibleError = selectionError ?? error;
  return (
    <Form
      isLoading={busy}
      actions={
        <ActionPanel>
          <Action.SubmitForm
            title={t("action.translate")}
            onSubmit={translate}
            disabled={busy}
            autoFocus
          />
          <Action title={t("action.cancel")} onAction={cancel} disabled={!busy} />
          <Action
            title={t("action.forgetKey")}
            onAction={() => void forgetKey()}
            disabled={busy}
          />
        </ActionPanel>
      }
    >
      <Form.TextArea
        id="text"
        title={t("field.text")}
        placeholder={t("text.placeholder")}
        defaultValue={selection}
        error={visibleError}
        onChange={() => {
          setSelectionError(undefined);
          setError(undefined);
        }}
        required
      />
      <Form.Dropdown id="source" title={t("field.source")} defaultValue="">
        {SOURCE_LANGUAGES.map((language) => (
          <Form.Dropdown.Item
            key={language.value || "auto"}
            value={language.value}
            title={t(language.key)}
          />
        ))}
      </Form.Dropdown>
      <Form.Dropdown
        id="target"
        title={t("field.target")}
        defaultValue={normalizeTarget(preferences.defaultTarget)}
      >
        {TARGET_LANGUAGES.map((language) => (
          <Form.Dropdown.Item
            key={language.value}
            value={language.value}
            title={t(language.key)}
          />
        ))}
      </Form.Dropdown>
      <Form.PasswordField
        id="apiKey"
        title={t("field.apiKey")}
        placeholder={t("field.apiKeyPlaceholder")}
      />
    </Form>
  );
}
