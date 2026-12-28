import assert from "node:assert/strict";
import path from "node:path";
import test from "node:test";
import {
  actionsOf,
  activeActionHandler,
  activeScreen,
  handlerOf,
  itemActionHandler,
  navigationDepth,
  rootComponent,
  startRuntime,
} from "../../../plugin-runtime/test/helpers/runtime-harness.mjs";

const root = process.cwd();
const entry = (name) => path.join(root, "dist", `${name}.js`);

async function start(t, command, context = {}) {
  const host = await startRuntime();
  t.after(() => host.close());
  await host.startView({
    sessionId: command,
    entry: entry(command),
    context: { locale: "en-US", commandName: command, ...context },
  });
  return host;
}

async function respondTokens(host, sessionId, token) {
  const call = await host.waitFor(
    (message) =>
      message.type === "hostCall" &&
      message.sessionId === sessionId &&
      message.api === "OAuth" &&
      message.method === "getTokens",
    "token lookup",
  );
  host.respond(call.callId, { value: token });
  return call;
}

async function submitForm(host, sessionId, values) {
  const mark = host.mark();
  const tree = host.lastRender(sessionId);
  const form = rootComponent(activeScreen(tree));
  assert.equal(form.type, "Form");
  const action = actionsOf(form).find((candidate) => candidate.props.submitForm === true);
  assert.ok(action, "form exposes a submit action");
  host.dispatch(sessionId, handlerOf(action, "onAction"), [values]);
  return mark;
}

test("OAuth sign-in exchanges the PKCE code, stores tokens and signs out", async (t) => {
  const host = await start(t, "auth", { preferences: { clientId: "client-123" } });
  await respondTokens(host, "auth", null);
  const formTree = await host.renderWhen(
    "auth",
    (candidate) => {
      const screen = activeScreen(candidate);
      return rootComponent(screen)?.type === "Form";
    },
    "sign-in form",
  );
  const signIn = activeActionHandler(formTree, "Sign in with GitHub");
  assert.ok(signIn);
  host.dispatch("auth", signIn);
  const request = await host.waitFor(
    (message) => message.type === "hostCall" && message.api === "OAuth" && message.method === "authorizationRequest",
    "authorization request",
  );
  host.respond(request.callId, {
    value: {
      state: "state-1",
      codeChallenge: "challenge-1",
      codeChallengeMethod: "S256",
      codeVerifier: "verifier-1",
    },
  });
  const opened = await host.waitFor(
    (message) => message.type === "hostCall" && message.api === "System" && message.method === "open",
    "browser open",
  );
  const authorizeUrl = new URL(opened.args[0].target);
  assert.equal(authorizeUrl.origin + authorizeUrl.pathname, "https://github.com/login/oauth/authorize");
  assert.equal(authorizeUrl.searchParams.get("client_id"), "client-123");
  assert.equal(authorizeUrl.searchParams.get("state"), "state-1");
  host.respond(opened.callId);
  const hint = await host.waitFor(
    (message) => message.type === "hostCall" && message.method === "showToast",
    "authorize hint",
  );
  host.respond(hint.callId);
  const callbackTree = await host.renderWhen(
    "auth",
    (candidate) => {
      const screen = activeScreen(candidate);
      const rootNode = rootComponent(screen);
      return rootNode?.type === "Form" && JSON.stringify(rootNode).includes("Callback");
    },
    "callback form",
  );
  assert.ok(callbackTree);
  const submit = actionsOf(rootComponent(activeScreen(callbackTree))).find(
    (candidate) => candidate.props.submitForm === true,
  );
  host.dispatch("auth", handlerOf(submit, "onAction"), [
    { callback: "flickdash://github/oauth/callback?code=code-1&state=state-1" },
  ]);
  const authorize = await host.waitFor(
    (message) => message.type === "hostCall" && message.api === "OAuth" && message.method === "authorize",
    "authorize callback",
  );
  assert.equal(authorize.args[0].state, "state-1");
  assert.equal(authorize.args[0].code, "code-1");
  host.respond(authorize.callId, { value: { code: "code-1" } });
  const exchange = await host.waitFor(
    (message) => message.type === "hostCall" && message.api === "Network",
    "token exchange",
  );
  assert.equal(exchange.args[0].url, "https://github.com/login/oauth/access_token");
  assert.equal(exchange.args[0].method, "POST");
  assert.match(exchange.args[0].body, /code=code-1/);
  assert.match(exchange.args[0].body, /code_verifier=verifier-1/);
  host.respond(exchange.callId, {
    value: {
      ok: true,
      status: 200,
      headers: { "content-type": "application/json" },
      url: exchange.args[0].url,
      body: JSON.stringify({ access_token: "gho_test", scope: "repo" }),
    },
  });
  const stored = await host.waitFor(
    (message) => message.type === "hostCall" && message.api === "OAuth" && message.method === "setTokens",
    "token storage",
  );
  assert.deepEqual(stored.args[0], {
    providerId: "github",
    tokens: { accessToken: "gho_test", scope: "repo" },
  });
  const signedInMark = host.mark();
  host.respond(stored.callId);
  const signedInToast = await host.waitFor(
    (message) => message.type === "hostCall" && message.method === "showToast",
    "signed-in toast",
  );
  host.respond(signedInToast.callId);
  const signedInTree = await host.renderWhen(
    "auth",
    (candidate) => JSON.stringify(candidate).includes("Signed in to GitHub"),
    "signed-in screen",
    signedInMark,
  );
  assert.ok(signedInTree);
  const signOut = activeActionHandler(signedInTree, "Sign out");
  assert.ok(signOut);
  host.dispatch("auth", signOut);
  const removed = await host.waitFor(
    (message) => message.type === "hostCall" && message.api === "OAuth" && message.method === "removeTokens",
    "token removal",
  );
  host.respond(removed.callId);
  const outToast = await host.waitFor(
    (message) =>
      message.type === "hostCall" &&
      message.method === "showToast" &&
      message.args?.[0]?.title === "Signed out of GitHub",
    "signed-out toast",
  );
  host.respond(outToast.callId);
  await host.waitForQuiet((message) => message.type === "failed", 80, "session failure");
});

test("repository search renders results, paginates and opens in the browser", async (t) => {
  const host = await start(t, "repos");
  await respondTokens(host, "repos", { accessToken: "gho_token" });
  await host.renderWhen(
    "repos",
    (candidate) => rootComponent(activeScreen(candidate))?.type === "Form",
    "search form",
  );
  const mark = await submitForm(host, "repos", { query: "flickdash" });
  const first = await host.waitFor(
    (message) => message.type === "hostCall" && message.api === "Network",
    "first search page",
    10000,
    mark,
  );
  assert.equal(
    first.args[0].url,
    "https://api.github.com/search/repositories?q=flickdash&per_page=20&page=1",
  );
  assert.equal(first.args[0].headers.Authorization, "Bearer gho_token");
  host.respond(first.callId, {
    value: {
      ok: true,
      status: 200,
      headers: { "content-type": "application/json" },
      url: first.args[0].url,
      body: JSON.stringify({
        total_count: 25,
        items: [
          {
            id: 1,
            full_name: "flickdash/sample",
            description: "Synthetic repo",
            html_url: "https://github.com/flickdash/sample",
            language: "TypeScript",
            stargazers_count: 42,
          },
        ],
      }),
    },
  });
  const listMark = host.mark();
  const listTree = await host.renderWhen(
    "repos",
    (candidate) => JSON.stringify(candidate).includes("flickdash/sample"),
    "repository list",
    listMark,
  );
  const next = activeActionHandler(listTree, "Next page");
  assert.ok(next);
  const pageMark = host.mark();
  host.dispatch("repos", next);
  const second = await host.waitFor(
    (message) => message.type === "hostCall" && message.api === "Network",
    "second search page",
    10000,
    pageMark,
  );
  assert.match(second.args[0].url, /page=2/);
  host.respond(second.callId, {
    value: {
      ok: true,
      status: 200,
      headers: {},
      url: second.args[0].url,
      body: JSON.stringify({
        total_count: 25,
        items: [
          {
            id: 2,
            full_name: "flickdash/page-two",
            description: "Second page",
            html_url: "https://github.com/flickdash/page-two",
          },
        ],
      }),
    },
  });
  const pageTree = await host.renderWhen(
    "repos",
    (candidate) => JSON.stringify(candidate).includes("flickdash/page-two"),
    "second page list",
    pageMark,
  );
  const openItem = itemActionHandler(pageTree, "flickdash/page-two", "Open in Browser");
  assert.ok(openItem);
  host.dispatch("repos", openItem);
  const opened = await host.waitFor(
    (message) => message.type === "hostCall" && message.api === "System" && message.method === "open",
    "open repository",
  );
  assert.equal(opened.args[0].target, "https://github.com/flickdash/page-two");
  host.respond(opened.callId);
});

test("issues filter pull requests and follow Link pagination; pulls list separately", async (t) => {
  const host = await start(t, "issues", {
    preferences: { defaultOwner: "octo", defaultRepo: "demo" },
  });
  await respondTokens(host, "issues", { accessToken: "gho_token" });
  await host.renderWhen(
    "issues",
    (candidate) => rootComponent(activeScreen(candidate))?.type === "Form",
    "issue form",
  );
  const mark = await submitForm(host, "issues", {
    owner: "octo",
    repo: "demo",
    state: "open",
  });
  const first = await host.waitFor(
    (message) => message.type === "hostCall" && message.api === "Network",
    "issues request",
    10000,
    mark,
  );
  assert.equal(
    first.args[0].url,
    "https://api.github.com/repos/octo/demo/issues?state=open&per_page=20&page=1",
  );
  host.respond(first.callId, {
    value: {
      ok: true,
      status: 200,
      headers: {
        link: '<https://api.github.com/repos/octo/demo/issues?page=2>; rel="next"',
      },
      url: first.args[0].url,
      body: JSON.stringify([
        {
          id: 10,
          number: 1,
          title: "Synthetic issue",
          state: "open",
          html_url: "https://github.com/octo/demo/issues/1",
        },
        {
          id: 11,
          number: 2,
          title: "Pull request item",
          state: "open",
          html_url: "https://github.com/octo/demo/pull/2",
          pull_request: {},
        },
      ]),
    },
  });
  const listMark = host.mark();
  const listTree = await host.renderWhen(
    "issues",
    (candidate) => JSON.stringify(candidate).includes("Synthetic issue"),
    "issue list",
    listMark,
  );
  assert.ok(!JSON.stringify(listTree).includes("Pull request item"));
  const next = activeActionHandler(listTree, "Next page");
  assert.ok(next);
  const nextMark = host.mark();
  host.dispatch("issues", next);
  const second = await host.waitFor(
    (message) => message.type === "hostCall" && message.api === "Network",
    "issues page 2",
    10000,
    nextMark,
  );
  assert.match(second.args[0].url, /page=2/);
  host.respond(second.callId, {
    value: {
      ok: true,
      status: 200,
      headers: {},
      url: second.args[0].url,
      body: JSON.stringify([
        {
          id: 12,
          number: 3,
          title: "Page two issue",
          state: "open",
          html_url: "https://github.com/octo/demo/issues/3",
        },
      ]),
    },
  });
  await host.renderWhen(
    "issues",
    (candidate) => JSON.stringify(candidate).includes("Page two issue"),
    "second issue page",
    nextMark,
  );

  await host.startView({
    sessionId: "pulls",
    entry: entry("pulls"),
    context: {
      locale: "en-US",
      commandName: "pulls",
      preferences: { defaultOwner: "octo", defaultRepo: "demo" },
    },
  });
  await respondTokens(host, "pulls", { accessToken: "gho_token" });
  await host.renderWhen(
    "pulls",
    (candidate) => rootComponent(activeScreen(candidate))?.type === "Form",
    "pull form",
  );
  const pullMark = await submitForm(host, "pulls", {
    owner: "octo",
    repo: "demo",
    state: "open",
  });
  const pullsCall = await host.waitFor(
    (message) => message.type === "hostCall" && message.sessionId === "pulls" && message.api === "Network",
    "pulls request",
    10000,
    pullMark,
  );
  assert.equal(
    pullsCall.args[0].url,
    "https://api.github.com/repos/octo/demo/pulls?state=open&per_page=20&page=1",
  );
  host.respond(pullsCall.callId, {
    value: {
      ok: true,
      status: 200,
      headers: {},
      url: pullsCall.args[0].url,
      body: JSON.stringify([
        {
          id: 20,
          number: 5,
          title: "Synthetic pull request",
          state: "open",
          html_url: "https://github.com/octo/demo/pull/5",
        },
      ]),
    },
  });
  await host.renderWhen(
    "pulls",
    (candidate) => JSON.stringify(candidate).includes("Synthetic pull request"),
    "pull list",
    pullMark,
  );
});
