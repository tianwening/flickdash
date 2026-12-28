export const API_BASE = "https://api.github.com";
export const AUTHORIZE_ENDPOINT = "https://github.com/login/oauth/authorize";
export const TOKEN_ENDPOINT = "https://github.com/login/oauth/access_token";
export const REDIRECT_URI = "flickdash://github/oauth/callback";
export const PER_PAGE = 20;

export interface RepoItem {
  id: string;
  title: string;
  subtitle: string;
  url: string;
}

export interface WorkItem {
  id: string;
  title: string;
  subtitle: string;
  url: string;
}

export interface RequestSpec {
  url: string;
  headers: Record<string, string>;
  body?: string;
}

export function apiHeaders(token: string): Record<string, string> {
  return {
    Accept: "application/vnd.github+json",
    Authorization: `Bearer ${token}`,
    "X-GitHub-Api-Version": "2022-11-28",
  };
}

export function buildAuthorizeUrl(input: {
  clientId: string;
  state: string;
  codeChallenge: string;
  scope?: string;
  redirectUri?: string;
}): string {
  const params = new URLSearchParams({
    client_id: input.clientId,
    redirect_uri: input.redirectUri ?? REDIRECT_URI,
    scope: input.scope ?? "repo read:user",
    state: input.state,
    code_challenge: input.codeChallenge,
    code_challenge_method: "S256",
  });
  return `${AUTHORIZE_ENDPOINT}?${params.toString()}`;
}

export function parseCallbackInput(input: string): {
  code?: string;
  state?: string;
  error?: string;
} {
  const trimmed = input.trim();
  if (trimmed === "") return {};
  let query = "";
  if (trimmed.includes("?")) {
    query = trimmed.slice(trimmed.indexOf("?") + 1).split("#")[0];
  } else if (trimmed.startsWith("code=") || trimmed.startsWith("state=") || trimmed.startsWith("error=")) {
    query = trimmed;
  }
  if (query !== "") {
    const params = new URLSearchParams(query);
    const code = params.get("code") ?? undefined;
    const state = params.get("state") ?? undefined;
    const error = params.get("error") ?? undefined;
    if (code || state || error) return { code, state, error };
  }
  return { code: trimmed };
}

export function buildTokenExchangeRequest(input: {
  clientId: string;
  code: string;
  codeVerifier: string;
  redirectUri?: string;
}): RequestSpec {
  const body = new URLSearchParams({
    client_id: input.clientId,
    code: input.code,
    code_verifier: input.codeVerifier,
    redirect_uri: input.redirectUri ?? REDIRECT_URI,
    grant_type: "authorization_code",
  });
  return {
    url: TOKEN_ENDPOINT,
    headers: {
      Accept: "application/json",
      "Content-Type": "application/x-www-form-urlencoded",
    },
    body: body.toString(),
  };
}

export type TokenResult =
  | { ok: true; accessToken: string; refreshToken?: string; scope?: string }
  | { ok: false; code: string };

function statusError(status: number, body: string): string | null {
  if (status === 401) return "error.github.signIn";
  if (status === 403) {
    return body.toLowerCase().includes("rate limit")
      ? "error.github.rateLimit"
      : "error.github.signIn";
  }
  if (status === 429) return "error.github.rateLimit";
  if (status < 200 || status >= 300) return "error.github.http";
  return null;
}

export function parseTokenResponse(status: number, body: string): TokenResult {
  const statusFailure = statusError(status, body);
  let parsed: Record<string, unknown>;
  try {
    parsed = JSON.parse(body) as Record<string, unknown>;
  } catch {
    return { ok: false, code: statusFailure ?? "error.github.response" };
  }
  if (statusFailure) return { ok: false, code: statusFailure };
  const accessToken = parsed.access_token;
  if (typeof accessToken !== "string" || accessToken === "") {
    return { ok: false, code: "error.github.token" };
  }
  return {
    ok: true,
    accessToken,
    refreshToken:
      typeof parsed.refresh_token === "string" ? parsed.refresh_token : undefined,
    scope: typeof parsed.scope === "string" ? parsed.scope : undefined,
  };
}

function queryUrl(path: string, params: Record<string, string>): string {
  const search = new URLSearchParams(params);
  return `${API_BASE}${path}?${search.toString()}`;
}

export function searchReposUrl(query: string, page: number): string {
  return queryUrl("/search/repositories", {
    q: query,
    per_page: String(PER_PAGE),
    page: String(page),
  });
}

export function repoIssuesUrl(
  owner: string,
  repo: string,
  state: string,
  page: number,
): string {
  return queryUrl(
    `/repos/${encodeURIComponent(owner)}/${encodeURIComponent(repo)}/issues`,
    { state, per_page: String(PER_PAGE), page: String(page) },
  );
}

export function repoPullsUrl(
  owner: string,
  repo: string,
  state: string,
  page: number,
): string {
  return queryUrl(
    `/repos/${encodeURIComponent(owner)}/${encodeURIComponent(repo)}/pulls`,
    { state, per_page: String(PER_PAGE), page: String(page) },
  );
}

export function withPage(url: string, page: number): string {
  const parsed = new URL(url);
  parsed.searchParams.set("page", String(page));
  return parsed.toString();
}

function headerValue(headers: Record<string, string> | undefined, name: string): string {
  if (!headers) return "";
  const wanted = name.toLowerCase();
  for (const [key, value] of Object.entries(headers)) {
    if (key.toLowerCase() === wanted) return String(value);
  }
  return "";
}

export function hasNextLink(headers: Record<string, string> | undefined): boolean {
  return /rel="next"/.test(headerValue(headers, "link"));
}

export type RepoSearchResult =
  | { ok: true; items: RepoItem[]; hasNext: boolean }
  | { ok: false; code: string };

export function parseRepoSearch(
  status: number,
  body: string,
  page = 1,
): RepoSearchResult {
  const statusFailure = statusError(status, body);
  if (statusFailure) return { ok: false, code: statusFailure };
  let parsed: { total_count?: unknown; items?: unknown };
  try {
    parsed = JSON.parse(body) as { total_count?: unknown; items?: unknown };
  } catch {
    return { ok: false, code: "error.github.response" };
  }
  if (!Array.isArray(parsed.items)) return { ok: false, code: "error.github.response" };
  const items: RepoItem[] = [];
  for (const raw of parsed.items) {
    if (!raw || typeof raw !== "object") continue;
    const repo = raw as Record<string, unknown>;
    if (typeof repo.full_name !== "string" || typeof repo.html_url !== "string") continue;
    const description = typeof repo.description === "string" ? repo.description : "";
    const language = typeof repo.language === "string" ? repo.language : "";
    const stars =
      typeof repo.stargazers_count === "number" ? `${repo.stargazers_count}★` : "";
    items.push({
      id: String(repo.id ?? repo.full_name),
      title: repo.full_name,
      subtitle: [description || language, stars].filter(Boolean).join(" · "),
      url: repo.html_url,
    });
  }
  const total = typeof parsed.total_count === "number" ? parsed.total_count : items.length;
  return { ok: true, items, hasNext: page * PER_PAGE < total };
}

export type WorkResult =
  | { ok: true; items: WorkItem[]; hasNext: boolean }
  | { ok: false; code: string };

export function parseWorkItems(
  status: number,
  body: string,
  headers?: Record<string, string>,
  options: { excludePulls?: boolean } = {},
): WorkResult {
  const statusFailure = statusError(status, body);
  if (statusFailure) return { ok: false, code: statusFailure };
  let parsed: unknown;
  try {
    parsed = JSON.parse(body);
  } catch {
    return { ok: false, code: "error.github.response" };
  }
  if (!Array.isArray(parsed)) return { ok: false, code: "error.github.response" };
  const items: WorkItem[] = [];
  for (const raw of parsed) {
    if (!raw || typeof raw !== "object") continue;
    const issue = raw as Record<string, unknown>;
    if (options.excludePulls && issue.pull_request) continue;
    if (typeof issue.title !== "string" || typeof issue.html_url !== "string") continue;
    const number = typeof issue.number === "number" ? issue.number : 0;
    const state = typeof issue.state === "string" ? issue.state : "";
    const draft = issue.draft === true ? "draft" : "";
    items.push({
      id: String(issue.id ?? `${number}-${issue.title}`),
      title: issue.title,
      subtitle: [`#${number}`, state, draft].filter(Boolean).join(" · "),
      url: issue.html_url,
    });
  }
  return { ok: true, items, hasNext: hasNextLink(headers) };
}
