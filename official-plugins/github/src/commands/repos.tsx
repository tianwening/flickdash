import { useState } from "react";
import {
  Action,
  ActionPanel,
  Detail,
  Form,
  Network,
  showToast,
  useNavigation,
} from "@flickdash/api";
import { GitHubList } from "../components/GitHubList";
import { useGitHubToken } from "../hooks/useGitHubToken";
import { apiHeaders, parseRepoSearch, searchReposUrl } from "../lib/github";
import { t, type MessageKey } from "../lib/i18n";

export default function RepositoriesCommand() {
  const tokenState = useGitHubToken();
  const { push } = useNavigation();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | undefined>();

  if (tokenState.status === "loading") {
    return <Detail isLoading markdown={t("auth.checking")} />;
  }
  if (tokenState.status === "error") {
    return <Detail markdown={t(tokenState.code as MessageKey)} />;
  }
  const token = tokenState.token;

  const submit = async (values: Record<string, unknown>) => {
    if (busy) return;
    const query = String(values.query ?? "").trim();
    if (query === "") {
      setError(t("error.github.query"));
      return;
    }
    setBusy(true);
    setError(undefined);
    try {
      const response = await Network.fetch({
        url: searchReposUrl(query, 1),
        headers: apiHeaders(token),
      });
      const parsed = parseRepoSearch(response.status, response.body, 1);
      if (!parsed.ok) {
        const message = t(parsed.code as MessageKey);
        setError(message);
        void showToast({ style: "error", title: message });
        return;
      }
      push(
        <GitHubList
          title={t("results.repos")}
          token={token}
          urlForPage={(page) => searchReposUrl(query, page)}
          initialItems={parsed.items}
          initialHasNext={parsed.hasNext}
          parsePage={(status, body, _headers, page) =>
            parseRepoSearch(status, body, page)
          }
        />,
      );
    } catch {
      const message = t("error.github.network");
      setError(message);
      void showToast({ style: "error", title: message });
    } finally {
      setBusy(false);
    }
  };

  return (
    <Form
      isLoading={busy}
      actions={
        <ActionPanel>
          <Action.SubmitForm
            title={t("action.search")}
            onSubmit={submit}
            disabled={busy}
            autoFocus
          />
        </ActionPanel>
      }
    >
      <Form.TextField
        id="query"
        title={t("field.query")}
        error={error}
        onChange={() => setError(undefined)}
        required
      />
    </Form>
  );
}
