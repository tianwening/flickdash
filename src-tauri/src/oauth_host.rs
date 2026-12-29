//! Host-side OAuth 2.0 PKCE coordinator backed by [`SecretStore`].

use flickdash_core::oauth::{AuthorizationCallback, OAuthPhase, OAuthPkceClient, TokenSet};
use flickdash_core::secrets::{SecretError, SecretNamespace, SecretStore};
use serde::{Deserialize, Serialize};
use std::time::{Duration, UNIX_EPOCH};

pub const OAUTH_ACCESS_TOKEN_KEY: &str = "oauth:access_token";
pub const OAUTH_REFRESH_TOKEN_KEY: &str = "oauth:refresh_token";

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OAuthStartResponse {
    pub state: String,
    pub code_challenge: String,
    pub code_challenge_method: String,
    /// The verifier the plugin needs to complete the token exchange.
    ///
    /// The host generates the verifier, but the exchange happens in the
    /// plugin: only the plugin knows the token endpoint of the provider.
    /// The verifier therefore travels with the answer of the authorization
    /// request, and it is a secret of the flow, so it never renders itself.
    pub code_verifier: String,
}

impl std::fmt::Debug for OAuthStartResponse {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("OAuthStartResponse")
            .field("state", &"<redacted>")
            .field("code_challenge", &self.code_challenge)
            .field("code_challenge_method", &self.code_challenge_method)
            .field("code_verifier", &"<redacted>")
            .finish()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OAuthTokenStatus {
    pub phase: String,
    pub has_access_token: bool,
    pub has_refresh_token: bool,
    pub expires_at_secs: Option<u64>,
}

pub struct OAuthHost {
    extension_id: String,
    client: OAuthPkceClient,
}

impl OAuthHost {
    pub fn new(extension_id: String, clock_skew: Duration) -> Result<Self, String> {
        SecretNamespace::new(&extension_id).map_err(|err| err.to_string())?;
        Ok(Self {
            extension_id,
            client: OAuthPkceClient::new(clock_skew),
        })
    }

    pub fn extension_id(&self) -> &str {
        &self.extension_id
    }

    pub fn phase(&self) -> OAuthPhase {
        self.client.phase()
    }

    pub fn begin_authorization(&mut self) -> Result<OAuthStartResponse, String> {
        let request = self
            .client
            .begin_authorization()
            .map_err(|err| err.to_string())?;
        Ok(OAuthStartResponse {
            state: request.state().to_owned(),
            code_challenge: request.code_challenge().to_owned(),
            code_challenge_method: request.code_challenge_method().to_owned(),
            code_verifier: request.code_verifier().to_owned(),
        })
    }

    pub fn accept_callback(&mut self, callback: AuthorizationCallback) -> Result<String, String> {
        self.client
            .accept_callback(callback)
            .map_err(|err| err.to_string())
    }

    pub fn complete_exchange(
        &mut self,
        secrets: &dyn SecretStore,
        tokens: TokenSet,
    ) -> Result<(), String> {
        secrets
            .put(
                &self.extension_id,
                OAUTH_ACCESS_TOKEN_KEY,
                tokens.access_token().expose(),
            )
            .map_err(|err| err.to_string())?;
        if let Some(refresh_token) = tokens.refresh_token() {
            secrets
                .put(
                    &self.extension_id,
                    OAUTH_REFRESH_TOKEN_KEY,
                    refresh_token.expose(),
                )
                .map_err(|err| err.to_string())?;
        } else {
            let _ = secrets.delete(&self.extension_id, OAUTH_REFRESH_TOKEN_KEY);
        }
        self.client
            .complete_exchange(tokens)
            .map_err(|err| err.to_string())
    }

    pub fn token_status(&self, secrets: &dyn SecretStore) -> OAuthTokenStatus {
        let has_access_token = !matches!(
            secrets.get(&self.extension_id, OAUTH_ACCESS_TOKEN_KEY),
            Err(SecretError::NotFound)
        ) && secrets
            .get(&self.extension_id, OAUTH_ACCESS_TOKEN_KEY)
            .is_ok();
        let has_refresh_token = secrets
            .get(&self.extension_id, OAUTH_REFRESH_TOKEN_KEY)
            .is_ok();
        let expires_at_secs = self
            .client
            .tokens()
            .and_then(|tokens| tokens.expires_at())
            .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
            .map(|duration| duration.as_secs());
        let phase = match self.client.phase() {
            OAuthPhase::Idle => "idle",
            OAuthPhase::AwaitingCallback => "awaiting_callback",
            OAuthPhase::AwaitingToken => "awaiting_token",
            OAuthPhase::Authorized => "authorized",
            OAuthPhase::Revoked => "revoked",
        }
        .to_owned();
        OAuthTokenStatus {
            phase,
            has_access_token,
            has_refresh_token,
            expires_at_secs,
        }
    }

    /// Stores a token set the plugin obtained on its own.
    ///
    /// A plugin that ran its own authorization exchange has tokens without a
    /// host side flow behind them. They are kept in the credential store like
    /// every other secret, so they are wiped with the extension.
    pub fn put_tokens(&self, secrets: &dyn SecretStore, tokens: &TokenSet) -> Result<(), String> {
        secrets
            .put(
                &self.extension_id,
                OAUTH_ACCESS_TOKEN_KEY,
                tokens.access_token().expose(),
            )
            .map_err(|err| err.to_string())?;
        match tokens.refresh_token() {
            Some(refresh_token) => secrets
                .put(
                    &self.extension_id,
                    OAUTH_REFRESH_TOKEN_KEY,
                    refresh_token.expose(),
                )
                .map_err(|err| err.to_string()),
            None => {
                let _ = secrets.delete(&self.extension_id, OAUTH_REFRESH_TOKEN_KEY);
                Ok(())
            }
        }
    }

    /// Reads the stored tokens of this extension.
    ///
    /// The values are handed to the plugin that asked for them and to nobody
    /// else: they are never logged and never written to the database.
    pub fn stored_tokens(&self, secrets: &dyn SecretStore) -> Option<TokenSet> {
        let access_token = secrets
            .get(&self.extension_id, OAUTH_ACCESS_TOKEN_KEY)
            .ok()?;
        let refresh_token = secrets
            .get(&self.extension_id, OAUTH_REFRESH_TOKEN_KEY)
            .ok();
        Some(TokenSet::new(access_token, refresh_token, None, None))
    }

    pub fn revoke(&mut self, secrets: &dyn SecretStore) -> Result<(), String> {
        self.client.revoke();
        secrets
            .delete(&self.extension_id, OAUTH_ACCESS_TOKEN_KEY)
            .map_err(|err| err.to_string())?;
        secrets
            .delete(&self.extension_id, OAUTH_REFRESH_TOKEN_KEY)
            .map_err(|err| err.to_string())?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use flickdash_core::secrets::{InMemorySecretStore, SecretValue};
    use std::time::SystemTime;

    #[test]
    fn oauth_host_completes_pkce_flow_and_revokes_secrets() {
        let secrets = InMemorySecretStore::new();
        let mut host = OAuthHost::new("ext-oauth".to_owned(), Duration::from_secs(30)).unwrap();
        let start = host.begin_authorization().unwrap();
        assert_eq!(start.code_challenge_method, "S256");
        assert_eq!(host.phase(), OAuthPhase::AwaitingCallback);

        let code = host
            .accept_callback(AuthorizationCallback {
                state: start.state,
                code: Some("auth-code".to_owned()),
                error: None,
            })
            .unwrap();
        assert_eq!(code, "auth-code");

        let tokens = TokenSet::new(
            SecretValue::new("access-token-value".to_owned()),
            Some(SecretValue::new("refresh-token-value".to_owned())),
            Some(SystemTime::now() + Duration::from_secs(3600)),
            Some("read".to_owned()),
        );
        host.complete_exchange(&secrets, tokens).unwrap();

        let status = host.token_status(&secrets);
        assert_eq!(status.phase, "authorized");
        assert!(status.has_access_token);
        assert!(status.has_refresh_token);
        assert_eq!(
            secrets
                .get("ext-oauth", OAUTH_ACCESS_TOKEN_KEY)
                .unwrap()
                .expose(),
            "access-token-value"
        );

        host.revoke(&secrets).unwrap();
        let revoked = host.token_status(&secrets);
        assert_eq!(revoked.phase, "revoked");
        assert!(!revoked.has_access_token);
        assert!(!revoked.has_refresh_token);
    }

    #[test]
    fn oauth_host_rejects_mismatched_state_and_isolates_extensions() {
        let secrets = InMemorySecretStore::new();
        let mut first = OAuthHost::new("ext-one".to_owned(), Duration::from_secs(30)).unwrap();
        let mut second = OAuthHost::new("ext-two".to_owned(), Duration::from_secs(30)).unwrap();
        let start = first.begin_authorization().unwrap();
        assert!(first
            .accept_callback(AuthorizationCallback {
                state: "wrong".to_owned(),
                code: Some("code".to_owned()),
                error: None,
            })
            .is_err());

        let _ = start;
        let s2 = second.begin_authorization().unwrap();
        second
            .accept_callback(AuthorizationCallback {
                state: s2.state,
                code: Some("code2".to_owned()),
                error: None,
            })
            .unwrap();
        second
            .complete_exchange(
                &secrets,
                TokenSet::new(SecretValue::new("two-token".to_owned()), None, None, None),
            )
            .unwrap();
        assert!(!first.token_status(&secrets).has_access_token);
        assert!(second.token_status(&secrets).has_access_token);
    }

    #[test]
    fn the_full_flow_works_against_a_fake_authorization_server() {
        use crate::test_support::{http_request, json_fields, FakeOAuthServer};
        use flickdash_core::oauth::code_challenge_for;

        let server = FakeOAuthServer::start();
        let secrets = InMemorySecretStore::new();
        let mut host = OAuthHost::new("ext-live".to_owned(), Duration::from_secs(30)).unwrap();

        // The host starts the flow and hands the plugin what it needs to
        // build the authorization URL.
        let start = host.begin_authorization().unwrap();
        let authorize_url = format!(
            "http://127.0.0.1:{}/authorize?client_id=fixture&response_type=code\
             &redirect_uri=http%3A%2F%2F127.0.0.1%2Fcallback&state={}\
             &code_challenge={}&code_challenge_method={}",
            server.port(),
            start.state,
            start.code_challenge,
            start.code_challenge_method,
        );
        let path = authorize_url
            .split_once("127.0.0.1:")
            .map(|(_, rest)| {
                rest.split_once('/')
                    .map(|(_, path)| format!("/{path}"))
                    .unwrap_or_default()
            })
            .unwrap_or_default();
        let answer = http_request(server.port(), "GET", &path, None).unwrap();
        assert_eq!(answer.status, 302);
        assert!(server.saw_request("code_challenge="));
        assert!(server.saw_request("code_challenge_method=S256"));

        // The server echoed the state and handed out a code.
        let code = answer
            .query_value("code")
            .expect("the authorization server handed out a code");
        assert_eq!(
            answer.query_value("state").as_deref(),
            Some(start.state.as_str())
        );

        // The plugin hands the callback back to the host.
        let accepted = host
            .accept_callback(AuthorizationCallback {
                state: start.state.clone(),
                code: Some(code.clone()),
                error: None,
            })
            .unwrap();
        assert_eq!(accepted, code);
        assert_eq!(host.phase(), OAuthPhase::AwaitingToken);

        // The plugin exchanges the code. It needs the verifier, so the host
        // has to hand it out with the authorization request.
        let form = format!(
            "grant_type=authorization_code&code={code}&code_verifier={}&client_id=fixture",
            start.code_verifier
        );
        let token_answer = http_request(
            server.port(),
            "POST",
            "/token",
            Some(("application/x-www-form-urlencoded", form.as_str())),
        )
        .unwrap();
        assert_eq!(token_answer.status, 200);
        assert!(server.saw_request("code_verifier="));
        let fields = json_fields(&token_answer.body);
        assert_eq!(
            fields.get("access_token").map(String::as_str),
            Some("fixture-access-token")
        );

        // The challenge the server saw is the challenge of the verifier the
        // host handed out.
        assert_eq!(
            code_challenge_for(&start.code_verifier),
            start.code_challenge
        );

        let tokens = TokenSet::new(
            SecretValue::new(fields["access_token"].clone()),
            fields
                .get("refresh_token")
                .map(|value| SecretValue::new(value.clone())),
            Some(SystemTime::now() + Duration::from_secs(3600)),
            fields.get("scope").cloned(),
        );
        host.complete_exchange(&secrets, tokens).unwrap();
        assert_eq!(host.phase(), OAuthPhase::Authorized);
        let stored = host.stored_tokens(&secrets).expect("the token was stored");
        assert_eq!(stored.access_token().expose(), "fixture-access-token");
        assert_eq!(
            stored
                .refresh_token()
                .map(|value| value.expose().to_string()),
            Some("fixture-refresh-token".to_string())
        );

        // The secret never reaches the database and never renders itself.
        assert!(!format!("{start:?}").contains(&start.code_verifier));
        assert!(!format!("{stored:?}").contains("fixture-access-token"));
    }
}
