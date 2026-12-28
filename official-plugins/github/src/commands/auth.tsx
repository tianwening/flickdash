import { useEffect, useMemo, useRef, useState } from "react";
import {
  Action,
  ActionPanel,
  Detail,
  Form,
  Network,
  getPreferenceValues,
  open,
  showToast,
} from "@flickdash/api";
import {
  AUTHORIZE_ENDPOINT,
  buildAuthorizeUrl,
  buildTokenExchangeRequest,
  parseCallbackInput,
  parseTokenResponse,
} from "../lib/github";
import { t, type MessageKey } from "../lib/i18n";
import { createGitHubClient } from "../hooks/useGitHubToken";

type Phase = "loading" | "signed_out" | "awaiting_callback" | "signed_in";

interface PendingAuthorization {
  clientId: string;
  state: string;
  codeVerifier: string;
}

export default function GitHubAuthCommand() {
  const client = useMemo(() => createGitHubClient(), []);
  const preferences = useMemo(
    () => getPreferenceValues<{ clientId?: string }>(),
    [],
  );
  const [clientId, setClientId] = useState(String(preferences.clientId ?? ""));
  const [phase, setPhase] = useState<Phase>("loading");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | undefined>();
  const pendingRef = useRef<PendingAuthorization | null>(null);

  useEffect(() => {
    let active = true;
    client
      .getTokens()
      .then((tokens) => {
        if (!active) return;
        setPhase(tokens?.accessToken ? "signed_in" : "signed_out");
      })
      .catch(() => {
        if (active) setPhase("signed_out");
      });
    return () => {
      active = false;
    };
  }, [client]);

  const fail = (code: MessageKey) => {
    setError(t(code));
    void showToast({ style: "error", title: t(code) });
  };

  const startSignIn = async () => {
    if (busy) return;
    const trimmed = clientId.trim();
    if (trimmed === "") {
      fail("error.github.clientId");
      return;
    }
    setBusy(true);
    setError(undefined);
    try {
      const request = await client.authorizationRequest({
        endpoint: AUTHORIZE_ENDPOINT,
        clientId: trimmed,
        scope: "repo read:user",
      });
      const state = String(request.state ?? "");
      const codeChallenge = String(request.codeChallenge ?? "");
      const codeVerifier = String(request.codeVerifier ?? "");
      if (state === "" || codeChallenge === "" || codeVerifier === "") {
        fail("error.github.oauth");
        return;
      }
      pendingRef.current = { clientId: trimmed, state, codeVerifier };
      await open(buildAuthorizeUrl({ clientId: trimmed, state, codeChallenge }));
      setPhase("awaiting_callback");
      void showToast({ style: "info", title: t("auth.authorizeHint") });
    } catch {
      fail("error.github.oauth");
    } finally {
      setBusy(false);
    }
  };

  const finishSignIn = async (values: Record<string, unknown>) => {
    if (busy) return;
    const pending = pendingRef.current;
    if (!pending) {
      fail("error.github.oauth");
      return;
    }
    const parsed = parseCallbackInput(String(values.callback ?? ""));
    if (parsed.error || !parsed.code) {
      fail("error.github.oauth");
      return;
    }
    if (parsed.state && parsed.state !== pending.state) {
      fail("error.github.oauth");
      return;
    }
    setBusy(true);
    setError(undefined);
    try {
      await client.authorize({ state: pending.state, code: parsed.code });
      const request = buildTokenExchangeRequest({
        clientId: pending.clientId,
        code: parsed.code,
        codeVerifier: pending.codeVerifier,
      });
      const response = await Network.fetch({
        url: request.url,
        method: "POST",
        headers: request.headers,
        body: request.body,
      });
      const token = parseTokenResponse(response.status, response.body);
      if (!token.ok) {
        fail(token.code as MessageKey);
        return;
      }
      await client.setTokens({
        accessToken: token.accessToken,
        refreshToken: token.refreshToken,
        scope: token.scope,
      });
      pendingRef.current = null;
      setPhase("signed_in");
      void showToast({ style: "success", title: t("toast.signedIn") });
    } catch (exchangeError) {
      const code =
        exchangeError && typeof exchangeError === "object" && "code" in exchangeError
          ? String((exchangeError as { code?: unknown }).code)
          : "";
      fail(
        code === "error.cancelled"
          ? "error.github.oauth"
          : (code as MessageKey) || "error.github.network",
      );
    } finally {
      setBusy(false);
    }
  };

  const signOut = async () => {
    setBusy(true);
    try {
      await client.removeTokens();
      setPhase("signed_out");
      void showToast({ style: "success", title: t("toast.signedOut") });
    } catch {
      fail("error.github.oauth");
    } finally {
      setBusy(false);
    }
  };

  if (phase === "loading") {
    return <Detail isLoading markdown={t("auth.checking")} />;
  }
  if (phase === "signed_in") {
    return (
      <Detail
        navigationTitle={t("auth.signedInTitle")}
        markdown={`# ${t("auth.signedInTitle")}\n\n${t("auth.signedInBody")}`}
        actions={
          <ActionPanel>
            <Action
              title={t("action.signOut")}
              onAction={() => void signOut()}
              disabled={busy}
              autoFocus
            />
          </ActionPanel>
        }
      />
    );
  }
  if (phase === "awaiting_callback") {
    return (
      <Form
        isLoading={busy}
        actions={
          <ActionPanel>
            <Action.SubmitForm
              title={t("action.finishSignIn")}
              onSubmit={finishSignIn}
              disabled={busy}
              autoFocus
            />
            <Action
              title={t("action.cancel")}
              onAction={() => {
                pendingRef.current = null;
                setError(undefined);
                setPhase("signed_out");
              }}
              disabled={busy}
            />
          </ActionPanel>
        }
      >
        <Form.Description
          title={t("auth.awaitingTitle")}
          text={t("auth.awaitingBody")}
        />
        <Form.TextField
          id="callback"
          title={t("field.callback")}
          error={error}
          onChange={() => setError(undefined)}
          required
        />
      </Form>
    );
  }
  return (
    <Form
      isLoading={busy}
      actions={
        <ActionPanel>
          <Action
            title={t("action.signIn")}
            onAction={() => void startSignIn()}
            disabled={busy}
            autoFocus
          />
        </ActionPanel>
      }
    >
      <Form.TextField
        id="clientId"
        title={t("field.clientId")}
        value={clientId}
        error={error}
        onChange={(value) => {
          setClientId(String(value ?? ""));
          setError(undefined);
        }}
      />
    </Form>
  );
}
