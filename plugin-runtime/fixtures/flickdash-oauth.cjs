const React = require("react");
const { Action, ActionPanel, List, OAuth, showHUD } = require("@flickdash/api");

module.exports = function OAuthFixture() {
  const run = async () => {
    const client = new OAuth.PKCEClient({
      providerName: "Example",
      providerId: "example",
      redirectMethod: OAuth.RedirectMethod.Web,
    });
    const authorization = await client.authorizationRequest({
      endpoint: "https://auth.example.test/authorize",
      clientId: "client-id",
      scope: "repo",
    });
    await client.authorize({ state: authorization.state, code: "synthetic-code" });
    await client.setTokens({ accessToken: "access", refreshToken: "refresh", scope: "repo" });
    const tokens = await client.getTokens();
    await client.removeTokens();
    await showHUD(`${authorization.state}:${tokens.accessToken}`);
  };
  return React.createElement(
    List,
    null,
    React.createElement(List.Item, {
      id: "oauth",
      title: "OAuth",
      actions: React.createElement(
        ActionPanel,
        null,
        React.createElement(Action, { title: "Run", onAction: run }),
      ),
    }),
  );
};
