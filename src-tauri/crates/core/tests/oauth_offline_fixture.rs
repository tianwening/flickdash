use flickdash_core::oauth::{
    code_challenge_for, constant_time_eq, AuthorizationCallback, AuthorizationRequest, OAuthError,
    OAuthPhase, OAuthPkceClient, TokenSet, CODE_CHALLENGE_METHOD, MAX_CODE_VERIFIER_LEN,
    MIN_CODE_VERIFIER_LEN,
};
use flickdash_core::secrets::SecretValue;
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, SystemTime};

const MAX_FIXTURE_ERROR_LEN: usize = 64 * 1024;

struct IssuedGrant {
    code_challenge: String,
    scope: String,
}

struct OfflineAuthServer {
    grants: Mutex<HashMap<String, IssuedGrant>>,
    refresh_tokens: Mutex<HashMap<String, String>>,
    next_id: AtomicUsize,
    refresh_calls: AtomicUsize,
}

impl OfflineAuthServer {
    fn new() -> Self {
        Self {
            grants: Mutex::new(HashMap::new()),
            refresh_tokens: Mutex::new(HashMap::new()),
            next_id: AtomicUsize::new(1),
            refresh_calls: AtomicUsize::new(0),
        }
    }

    fn authorize(&self, request: &AuthorizationRequest, scope: &str) -> AuthorizationCallback {
        assert_eq!(request.code_challenge_method(), CODE_CHALLENGE_METHOD);
        let seq = self.next_id.fetch_add(1, Ordering::SeqCst);
        let code = format!("offline-code-{seq}");
        self.grants.lock().unwrap().insert(
            code.clone(),
            IssuedGrant {
                code_challenge: request.code_challenge().to_owned(),
                scope: scope.to_owned(),
            },
        );
        AuthorizationCallback {
            state: request.state().to_owned(),
            code: Some(code),
            error: None,
        }
    }

    fn exchange_code(
        &self,
        code: &str,
        code_verifier: &str,
        expires_in: Duration,
        issue_refresh: bool,
    ) -> Result<TokenSet, OAuthError> {
        let grant = self
            .grants
            .lock()
            .unwrap()
            .remove(code)
            .ok_or(OAuthError::InvalidPhase)?;
        let actual_challenge = code_challenge_for(code_verifier);
        if !constant_time_eq(actual_challenge.as_bytes(), grant.code_challenge.as_bytes()) {
            return Err(OAuthError::AuthorizationDenied("invalid_grant".to_owned()));
        }
        let seq = self.next_id.fetch_add(1, Ordering::SeqCst);
        let access = format!("offline-access-{seq}");
        let refresh = issue_refresh.then(|| {
            let value = format!("offline-refresh-{seq}");
            self.refresh_tokens
                .lock()
                .unwrap()
                .insert(value.clone(), grant.scope.clone());
            SecretValue::new(value)
        });
        Ok(TokenSet::new(
            SecretValue::new(access),
            refresh,
            Some(SystemTime::now() + expires_in),
            Some(grant.scope),
        ))
    }

    fn refresh(
        &self,
        refresh_token: &SecretValue,
        delay: Duration,
    ) -> Result<TokenSet, OAuthError> {
        self.refresh_calls.fetch_add(1, Ordering::SeqCst);
        if !delay.is_zero() {
            thread::sleep(delay);
        }
        let scope = self
            .refresh_tokens
            .lock()
            .unwrap()
            .get(refresh_token.expose())
            .cloned()
            .ok_or_else(|| OAuthError::RefreshFailed("invalid_grant".to_owned()))?;
        let seq = self.next_id.fetch_add(1, Ordering::SeqCst);
        Ok(TokenSet::new(
            SecretValue::new(format!("offline-refreshed-access-{seq}")),
            Some(refresh_token.clone()),
            Some(SystemTime::now() + Duration::from_secs(3600)),
            Some(scope),
        ))
    }

    fn refresh_call_count(&self) -> usize {
        self.refresh_calls.load(Ordering::SeqCst)
    }
}

#[test]
fn full_pkce_flow_verifies_state_and_redacts_secrets() {
    let server = OfflineAuthServer::new();
    let mut client = OAuthPkceClient::new(Duration::from_secs(30));
    assert_eq!(client.phase(), OAuthPhase::Idle);

    let request = client.begin_authorization().unwrap();
    assert_eq!(client.phase(), OAuthPhase::AwaitingCallback);
    assert!(request.code_verifier().len() >= MIN_CODE_VERIFIER_LEN);
    assert!(request.code_verifier().len() <= MAX_CODE_VERIFIER_LEN);
    assert_eq!(request.code_challenge_method(), "S256");
    assert_eq!(
        request.code_challenge(),
        code_challenge_for(request.code_verifier())
    );

    let request_debug = format!("{request:?}");
    assert!(!request_debug.contains(request.state()));
    assert!(!request_debug.contains(request.code_verifier()));
    assert!(request_debug.contains(request.code_challenge()));

    assert_eq!(
        client.verify_state("wrong-state").unwrap_err(),
        OAuthError::StateMismatch
    );
    assert!(client.verify_state(request.state()).is_ok());

    let callback = server.authorize(&request, "read write");
    let expected_code = callback.code.clone().unwrap();
    let accepted_code = client.accept_callback(callback).unwrap();
    assert_eq!(accepted_code, expected_code);
    assert_eq!(client.phase(), OAuthPhase::AwaitingToken);
    assert_eq!(client.pending_code(), Some(expected_code.as_str()));

    let tokens = server
        .exchange_code(
            &accepted_code,
            request.code_verifier(),
            Duration::from_secs(3600),
            true,
        )
        .unwrap();
    let access_plain = tokens.access_token().expose_owned();
    let refresh_plain = tokens.refresh_token().unwrap().expose_owned();

    let tokens_debug = format!("{tokens:?}");
    assert!(!tokens_debug.contains(&access_plain));
    assert!(!tokens_debug.contains(&refresh_plain));
    assert!(tokens_debug.contains("<redacted>"));

    client.complete_exchange(tokens).unwrap();
    assert_eq!(client.phase(), OAuthPhase::Authorized);
    assert_eq!(client.access_token().unwrap().expose(), access_plain);
    assert!(!client.needs_refresh(SystemTime::now()));
}

#[test]
fn wrong_state_callback_is_rejected_and_resets_phase() {
    let server = OfflineAuthServer::new();
    let mut client = OAuthPkceClient::default();
    let request = client.begin_authorization().unwrap();
    let mut forged = server.authorize(&request, "read");
    forged.state = "forged-state-value".to_owned();

    let err = client.accept_callback(forged).unwrap_err();
    assert_eq!(err, OAuthError::StateMismatch);
    assert_eq!(client.phase(), OAuthPhase::Idle);
    assert!(client.pending_state().is_none());
    assert!(client.pending_code().is_none());
}

#[test]
fn expired_token_collapses_concurrent_refreshes_and_revoke_clears_state() {
    let server = Arc::new(OfflineAuthServer::new());
    let mut client = OAuthPkceClient::new(Duration::from_secs(30));
    let request = client.begin_authorization().unwrap();
    let callback = server.authorize(&request, "read");
    let code = client.accept_callback(callback).unwrap();
    let initial = server
        .exchange_code(&code, request.code_verifier(), Duration::from_secs(5), true)
        .unwrap();
    client.complete_exchange(initial).unwrap();

    assert!(client.needs_refresh(SystemTime::now()));

    let shared_client = Arc::new(client);
    let mut handles = Vec::new();
    for _ in 0..8 {
        let client_ref = Arc::clone(&shared_client);
        let server_ref = Arc::clone(&server);
        handles.push(thread::spawn(move || {
            client_ref
                .refresh_access_token(|refresh_token| {
                    server_ref.refresh(refresh_token, Duration::from_millis(40))
                })
                .unwrap()
                .access_token()
                .expose_owned()
        }));
    }

    let results: Vec<String> = handles.into_iter().map(|h| h.join().unwrap()).collect();
    assert_eq!(server.refresh_call_count(), 1);
    let first = &results[0];
    assert!(first.starts_with("offline-refreshed-access-"));
    assert!(results.iter().all(|value| value == first));

    let mut client = Arc::try_unwrap(shared_client).ok().unwrap();
    client.revoke();
    assert_eq!(client.phase(), OAuthPhase::Revoked);
    assert!(client.tokens().is_none());
    assert!(client.access_token().is_none());
    assert_eq!(
        client
            .refresh_access_token(|refresh| server.refresh(refresh, Duration::ZERO))
            .unwrap_err(),
        OAuthError::NoRefreshToken
    );
}

#[test]
fn missing_refresh_token_returns_error() {
    let server = OfflineAuthServer::new();
    let mut client = OAuthPkceClient::new(Duration::from_secs(30));
    let request = client.begin_authorization().unwrap();
    let callback = server.authorize(&request, "read");
    let code = client.accept_callback(callback).unwrap();
    let tokens = server
        .exchange_code(
            &code,
            request.code_verifier(),
            Duration::from_secs(1),
            false,
        )
        .unwrap();
    client.complete_exchange(tokens).unwrap();

    let err = client
        .refresh_access_token(|refresh| server.refresh(refresh, Duration::ZERO))
        .unwrap_err();
    assert_eq!(err, OAuthError::NoRefreshToken);
    assert_eq!(server.refresh_call_count(), 0);
}

#[test]
fn malformed_callbacks_and_oversized_responses_are_handled() {
    let mut client = OAuthPkceClient::default();

    let request = client.begin_authorization().unwrap();
    let err = client
        .accept_callback(AuthorizationCallback {
            state: request.state().to_owned(),
            code: None,
            error: None,
        })
        .unwrap_err();
    assert_eq!(err, OAuthError::InvalidPhase);
    assert_eq!(client.phase(), OAuthPhase::Idle);

    let request = client.begin_authorization().unwrap();
    let err = client
        .accept_callback(AuthorizationCallback {
            state: request.state().to_owned(),
            code: Some(String::new()),
            error: None,
        })
        .unwrap_err();
    assert_eq!(err, OAuthError::InvalidPhase);
    assert_eq!(client.phase(), OAuthPhase::Idle);

    let request = client.begin_authorization().unwrap();
    let err = client
        .accept_callback(AuthorizationCallback {
            state: request.state().to_owned(),
            code: None,
            error: Some("access_denied".to_owned()),
        })
        .unwrap_err();
    assert_eq!(
        err,
        OAuthError::AuthorizationDenied("access_denied".to_owned())
    );
    assert_eq!(client.phase(), OAuthPhase::Idle);

    let request = client.begin_authorization().unwrap();
    let oversized_error = "x".repeat(MAX_FIXTURE_ERROR_LEN);
    let err = client
        .accept_callback(AuthorizationCallback {
            state: request.state().to_owned(),
            code: None,
            error: Some(oversized_error.clone()),
        })
        .unwrap_err();
    assert_eq!(err, OAuthError::AuthorizationDenied(oversized_error));
    assert_eq!(client.phase(), OAuthPhase::Idle);
}
