import { useState } from "react";
import {
  Action,
  ActionPanel,
  Detail,
  Form,
  Network,
  getPreferenceValues,
  showToast,
  useNavigation,
} from "@flickdash/api";
import { GitHubList } from "../components/GitHubList";
import { useGitHubToken } from "../hooks/useGitHubToken";
import { apiHeaders, parseWorkItems, repoIssuesUrl } from "../lib/github";
import { t, type MessageKey } from "../lib/i18n";

interface RepositoryPreferences {
  defaultOwner?: string;
  defaultRepo?: string;
}

export default function IssuesCommand() {
  const tokenState = useGitHubToken();
  const { push } = useNavigation();
  const [preferences] = useState<RepositoryPreferences>(() =>
    getPreferenceValues<RepositoryPreferences>(),
  );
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
    const owner = String(values.owner ?? "").trim();
    const repo = String(values.repo ?? "").trim();
    const state = values.state === "closed" ? "closed" : "open";
    if (owner === "" || repo === "") {
      setError(t("error.github.repo"));
      return;
    }
    setBusy(true);
    setError(undefined);
    try {
      const response = await Network.fetch({
        url: repoIssuesUrl(owner, repo, state, 1),
        headers: apiHeaders(token),
      });
      const parsed = parseWorkItems(response.status, response.body, response.headers, {
        excludePulls: true,
      });
      if (!parsed.ok) {
        const message = t(parsed.code as MessageKey);
        setError(message);
        void showToast({ style: "error", title: message });
        return;
      }
      push(
        <GitHubList
          title={t("results.issues")}
          token={token}
          urlForPage={(page) => repoIssuesUrl(owner, repo, state, page)}
          initialItems={parsed.items}
          initialHasNext={parsed.hasNext}
          parsePage={(status, body, headers) =>
            parseWorkItems(status, body, headers, { excludePulls: true })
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
            title={t("action.loadIssues")}
            onSubmit={submit}
            disabled={busy}
            autoFocus
          />
        </ActionPanel>
      }
    >
      <Form.TextField
        id="owner"
        title={t("field.owner")}
        defaultValue={preferences.defaultOwner ?? ""}
        error={error}
        onChange={() => setError(undefined)}
        required
      />
      <Form.TextField
        id="repo"
        title={t("field.repo")}
        defaultValue={preferences.defaultRepo ?? ""}
        onChange={() => setError(undefined)}
        required
      />
      <Form.Dropdown id="state" title={t("field.state")} defaultValue="open">
        <Form.Dropdown.Item value="open" title={t("state.open")} />
        <Form.Dropdown.Item value="closed" title={t("state.closed")} />
      </Form.Dropdown>
    </Form>
  );
}
