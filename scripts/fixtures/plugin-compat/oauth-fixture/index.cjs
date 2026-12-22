const { OAuth, showToast, Toast } = require("@raycast/api");

module.exports = async function OAuthFixture() {
  const client = new OAuth.PKCEClient({
    redirectMethod: OAuth.RedirectMethod.Web,
    providerName: "CompatProvider",
    providerId: "compat-provider",
  });

  await client.authorize({
    endpoint: "https://example.invalid/oauth/authorize",
    clientId: "compat-client-id",
    scope: "read",
  });
  await client.setTokens({ accessToken: "synthetic-token-1", refreshToken: "synthetic-refresh-1" });
  await client.getTokens();
  await client.removeTokens();

  await showToast({
    style: Toast.Style.Success,
    title: "OAuth lifecycle complete",
  });
};
