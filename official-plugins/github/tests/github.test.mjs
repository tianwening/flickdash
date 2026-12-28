import assert from "node:assert/strict";
import { createRequire } from "node:module";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const repoRoot = path.resolve(root, "../..");
const requireFromRuntime = createRequire(path.join(repoRoot, "plugin-runtime/package.json"));
const esbuild = requireFromRuntime("esbuild");

const bundle = await esbuild.build({
  entryPoints: [path.join(root, "src/lib/github.ts")],
  bundle: true,
  write: false,
  format: "esm",
  platform: "node",
  target: "node20",
  logLevel: "silent",
});
const code = bundle.outputFiles[0].text;
const github = await import(
  `data:text/javascript;base64,${Buffer.from(code).toString("base64")}`
);

test("builds PKCE authorize URLs and token exchange requests", () => {
  const url = new URL(
    github.buildAuthorizeUrl({
      clientId: "client-123",
      state: "state-1",
      codeChallenge: "challenge-1",
    }),
  );
  assert.equal(url.origin + url.pathname, "https://github.com/login/oauth/authorize");
  assert.equal(url.searchParams.get("client_id"), "client-123");
  assert.equal(url.searchParams.get("state"), "state-1");
  assert.equal(url.searchParams.get("code_challenge"), "challenge-1");
  assert.equal(url.searchParams.get("code_challenge_method"), "S256");
  assert.equal(url.searchParams.get("redirect_uri"), "flickdash://github/oauth/callback");

  const exchange = github.buildTokenExchangeRequest({
    clientId: "client-123",
    code: "code-1",
    codeVerifier: "verifier-1",
  });
  assert.equal(exchange.url, "https://github.com/login/oauth/access_token");
  assert.equal(exchange.headers.Accept, "application/json");
  assert.match(exchange.body, /code_verifier=verifier-1/);
  assert.match(exchange.body, /grant_type=authorization_code/);
});

test("extracts codes from callback URLs or raw values", () => {
  assert.deepEqual(
    github.parseCallbackInput("flickdash://github/oauth/callback?code=abc&state=xyz"),
    { code: "abc", state: "xyz", error: undefined },
  );
  assert.deepEqual(github.parseCallbackInput("raw-code"), { code: "raw-code" });
  assert.deepEqual(
    github.parseCallbackInput("https://example.test/?error=access_denied"),
    { code: undefined, state: undefined, error: "access_denied" },
  );
});

test("parses token responses and maps GitHub failures", () => {
  assert.deepEqual(
    github.parseTokenResponse(200, JSON.stringify({ access_token: "gho_test", scope: "repo" })),
    { ok: true, accessToken: "gho_test", refreshToken: undefined, scope: "repo" },
  );
  assert.deepEqual(github.parseTokenResponse(200, "{}"), {
    ok: false,
    code: "error.github.token",
  });
  assert.deepEqual(github.parseTokenResponse(401, ""), {
    ok: false,
    code: "error.github.signIn",
  });
  assert.deepEqual(github.parseTokenResponse(403, "API rate limit exceeded"), {
    ok: false,
    code: "error.github.rateLimit",
  });
});

test("parses repo search, issue lists and Link pagination", () => {
  const search = github.parseRepoSearch(
    200,
    JSON.stringify({
      total_count: 25,
      items: [
        {
          id: 1,
          full_name: "flickdash/sample",
          description: "Synthetic",
          html_url: "https://github.com/flickdash/sample",
          language: "TypeScript",
          stargazers_count: 42,
        },
      ],
    }),
    1,
  );
  assert.equal(search.ok, true);
  assert.equal(search.items[0].title, "flickdash/sample");
  assert.equal(search.hasNext, true);
  assert.equal(github.parseRepoSearch(200, JSON.stringify({ total_count: 25, items: [] }), 2).hasNext, false);

  const headers = {
    Link: '<https://api.github.com/repos/o/r/issues?page=2>; rel="next", <...>; rel="last"',
  };
  const work = github.parseWorkItems(
    200,
    JSON.stringify([
      { id: 1, number: 7, title: "Real issue", state: "open", html_url: "https://github.com/o/r/issues/7" },
      {
        id: 2,
        number: 8,
        title: "PR item",
        state: "open",
        html_url: "https://github.com/o/r/pull/8",
        pull_request: {},
      },
    ]),
    headers,
    { excludePulls: true },
  );
  assert.equal(work.ok, true);
  assert.equal(work.items.length, 1);
  assert.equal(work.items[0].subtitle, "#7 · open");
  assert.equal(work.hasNext, true);
  assert.equal(github.withPage("https://api.github.com/x?page=1&per_page=20", 3).includes("page=3"), true);
});
