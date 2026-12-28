import { useEffect, useMemo, useState } from "react";
import { OAuth } from "@flickdash/api";

export type GitHubTokenState =
  | { status: "loading" }
  | { status: "ready"; token: string }
  | { status: "error"; code: string };

export function createGitHubClient() {
  return new OAuth.PKCEClient({
    providerName: "GitHub",
    providerId: "github",
    redirectMethod: OAuth.RedirectMethod.Web,
    description: "GitHub repositories, issues and pull requests",
  });
}

export function useGitHubToken(): GitHubTokenState {
  const client = useMemo(() => createGitHubClient(), []);
  const [state, setState] = useState<GitHubTokenState>({ status: "loading" });

  useEffect(() => {
    let active = true;
    client
      .getTokens()
      .then((tokens) => {
        if (!active) return;
        const token =
          tokens && typeof tokens.accessToken === "string" ? tokens.accessToken : "";
        setState(
          token
            ? { status: "ready", token }
            : { status: "error", code: "error.github.signIn" },
        );
      })
      .catch(() => {
        if (active) setState({ status: "error", code: "error.github.signIn" });
      });
    return () => {
      active = false;
    };
  }, [client]);

  return state;
}
