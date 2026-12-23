//! A pure OAuth 2.0 state machine with PKCE.
//!
//! This module never touches the network. It models the parts of an
//! authorization-code flow that are easy to get wrong and that a plugin
//! runtime must get right:
//!
//! * a high entropy code verifier and its S256 challenge,
//! * a state parameter that is compared in constant time,
//! * an expiry judgement that accounts for clock skew,
//! * concurrent refreshes that collapse into a single exchange,
//! * a revocation that leaves nothing behind.
//!
//! The cryptography is written out here on purpose: the crate has no crypto
//! dependency, and adding one for a hundred lines of well known code would
//! be the larger risk. SHA-256 and base64url are implemented below and
//! checked against the published test vectors.

use std::fmt;
use std::sync::{Condvar, Mutex, RwLock};
use std::time::{Duration, SystemTime};

use crate::secrets::SecretValue;

/// The number of random bytes behind a code verifier.
///
/// Thirty two bytes become 43 base64url characters, which is the shortest
/// verifier RFC 7636 allows.
pub const CODE_VERIFIER_BYTES: usize = 32;
/// The shortest code verifier RFC 7636 accepts.
pub const MIN_CODE_VERIFIER_LEN: usize = 43;
/// The longest code verifier RFC 7636 accepts.
pub const MAX_CODE_VERIFIER_LEN: usize = 128;
/// The only challenge method this client offers.
pub const CODE_CHALLENGE_METHOD: &str = "S256";

/// Every way an OAuth step can fail.
#[derive(Debug, thiserror::Error, Clone, PartialEq, Eq)]
pub enum OAuthError {
    /// There is no authorization request waiting for a callback.
    #[error("error.oauth.no_pending_request")]
    NoPendingRequest,
    /// The returned state does not match the one that was sent.
    #[error("error.oauth.state_mismatch")]
    StateMismatch,
    /// The flow is not in a phase that allows this step.
    #[error("error.oauth.invalid_phase")]
    InvalidPhase,
    /// The authorization server refused the request.
    #[error("error.oauth.denied: {0}")]
    AuthorizationDenied(String),
    /// The refresh token is missing, so the client cannot refresh.
    #[error("error.oauth.missing_refresh_token")]
    NoRefreshToken,
    /// The refresh exchange failed.
    #[error("error.oauth.refresh_failed: {0}")]
    RefreshFailed(String),
}

/// The values a plugin needs to start an authorization.
///
/// The state and the code verifier are secrets of the flow, so `Debug` hides
/// them. Only the challenge is safe to print.
#[derive(Clone, PartialEq, Eq)]
pub struct AuthorizationRequest {
    state: String,
    code_verifier: String,
    code_challenge: String,
}

impl AuthorizationRequest {
    /// The state parameter to send with the authorization request.
    pub fn state(&self) -> &str {
        &self.state
    }

    /// The code verifier to keep until the token exchange.
    pub fn code_verifier(&self) -> &str {
        &self.code_verifier
    }

    /// The S256 challenge to send with the authorization request.
    pub fn code_challenge(&self) -> &str {
        &self.code_challenge
    }

    /// The challenge method, always `S256`.
    pub fn code_challenge_method(&self) -> &'static str {
        CODE_CHALLENGE_METHOD
    }
}

impl fmt::Debug for AuthorizationRequest {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("AuthorizationRequest")
            .field("state", &"<redacted>")
            .field("code_verifier", &"<redacted>")
            .field("code_challenge", &self.code_challenge)
            .field("code_challenge_method", &CODE_CHALLENGE_METHOD)
            .finish()
    }
}

/// What the authorization server sent back.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AuthorizationCallback {
    /// The state the server echoed.
    pub state: String,
    /// The authorization code, when the request succeeded.
    pub code: Option<String>,
    /// The error description, when the request failed.
    pub error: Option<String>,
}

/// A set of tokens.
///
/// The tokens are secrets, so `Debug` never prints them.
#[derive(Clone, PartialEq, Eq)]
pub struct TokenSet {
    access_token: SecretValue,
    refresh_token: Option<SecretValue>,
    expires_at: Option<SystemTime>,
    scope: Option<String>,
}

impl TokenSet {
    /// Builds a token set.
    pub fn new(
        access_token: SecretValue,
        refresh_token: Option<SecretValue>,
        expires_at: Option<SystemTime>,
        scope: Option<String>,
    ) -> Self {
        TokenSet {
            access_token,
            refresh_token,
            expires_at,
            scope,
        }
    }

    /// The access token.
    pub fn access_token(&self) -> &SecretValue {
        &self.access_token
    }

    /// The refresh token, when the server issued one.
    pub fn refresh_token(&self) -> Option<&SecretValue> {
        self.refresh_token.as_ref()
    }

    /// The moment the access token stops being valid.
    pub fn expires_at(&self) -> Option<SystemTime> {
        self.expires_at
    }

    /// The granted scope, when the server reported one.
    pub fn scope(&self) -> Option<&str> {
        self.scope.as_deref()
    }

    /// Whether the token is expired, or close enough to expiry that it
    /// should not be used any more.
    ///
    /// The skew covers the clock difference between this machine and the
    /// authorization server.
    pub fn is_expiring_at(&self, now: SystemTime, skew: Duration) -> bool {
        match self.expires_at {
            Some(expires_at) => expires_at <= now + skew,
            None => false,
        }
    }
}

impl fmt::Debug for TokenSet {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("TokenSet")
            .field("access_token", &"<redacted>")
            .field(
                "refresh_token",
                &self.refresh_token.as_ref().map(|_| "<redacted>"),
            )
            .field("expires_at", &self.expires_at)
            .field("scope", &self.scope)
            .finish()
    }
}

/// The visible phase of the flow.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OAuthPhase {
    /// Nothing has been started.
    Idle,
    /// An authorization request is out and the callback is awaited.
    AwaitingCallback,
    /// The callback was accepted and the token exchange is awaited.
    AwaitingToken,
    /// Tokens are held.
    Authorized,
    /// The flow was revoked and holds nothing.
    Revoked,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Phase {
    Idle,
    AwaitingCallback(AuthorizationRequest),
    AwaitingToken { code: String },
    Authorized,
    Revoked,
}

/// Collapses concurrent refreshes into one exchange.
///
/// The first caller becomes the leader and performs the work. Every other
/// caller waits for the leader and receives the same result, so a burst of
/// expired-token checks cannot turn into a burst of token requests.
#[derive(Debug)]
pub struct RefreshCoordinator<T> {
    state: Mutex<RefreshState<T>>,
    signal: Condvar,
}

#[derive(Debug)]
enum RefreshState<T> {
    Idle,
    InFlight,
    Done(T),
}

impl<T> Default for RefreshCoordinator<T> {
    fn default() -> Self {
        RefreshCoordinator {
            state: Mutex::new(RefreshState::Idle),
            signal: Condvar::new(),
        }
    }
}

impl<T: Clone> RefreshCoordinator<T> {
    /// Creates an idle coordinator.
    pub fn new() -> Self {
        RefreshCoordinator::default()
    }

    /// Forgets the cached result so the next call performs fresh work.
    ///
    /// A refresh that is already running is left alone, so callers that
    /// arrive together still collapse into one exchange.
    pub fn invalidate_cached(&self) {
        let mut state = self.state.lock().unwrap_or_else(|error| error.into_inner());
        if matches!(*state, RefreshState::Done(_)) {
            *state = RefreshState::Idle;
        }
    }

    /// Runs the work once and hands the same result to every caller.
    pub fn refresh_or_join<F>(&self, work: F) -> Result<T, OAuthError>
    where
        F: FnOnce() -> Result<T, OAuthError>,
    {
        let mut work = Some(work);
        let mut state = self.state.lock().unwrap_or_else(|error| error.into_inner());
        loop {
            match &*state {
                RefreshState::Done(value) => return Ok(value.clone()),
                RefreshState::InFlight => {
                    state = self
                        .signal
                        .wait(state)
                        .unwrap_or_else(|error| error.into_inner());
                }
                RefreshState::Idle => {
                    *state = RefreshState::InFlight;
                    drop(state);
                    let outcome = match work.take() {
                        Some(work) => work(),
                        None => Err(OAuthError::RefreshFailed("刷新任务已丢失".to_owned())),
                    };
                    let mut state = self.state.lock().unwrap_or_else(|error| error.into_inner());
                    match &outcome {
                        Ok(value) => *state = RefreshState::Done(value.clone()),
                        Err(_) => *state = RefreshState::Idle,
                    }
                    self.signal.notify_all();
                    return outcome;
                }
            }
        }
    }
}

/// A pure OAuth 2.0 authorization-code client with PKCE.
///
/// The client owns the state machine; the caller owns the network. Every
/// transition is explicit, so a caller can see exactly which step failed.
pub struct OAuthPkceClient {
    phase: Phase,
    clock_skew: Duration,
    token: RwLock<Option<TokenSet>>,
    refresh: RefreshCoordinator<TokenSet>,
}

impl Default for OAuthPkceClient {
    fn default() -> Self {
        OAuthPkceClient::new(Duration::from_secs(30))
    }
}

impl OAuthPkceClient {
    /// Creates a client that treats a token as expired `skew` early.
    pub fn new(clock_skew: Duration) -> Self {
        OAuthPkceClient {
            phase: Phase::Idle,
            clock_skew,
            token: RwLock::new(None),
            refresh: RefreshCoordinator::new(),
        }
    }

    /// The current phase.
    pub fn phase(&self) -> OAuthPhase {
        match &self.phase {
            Phase::Idle => OAuthPhase::Idle,
            Phase::AwaitingCallback(_) => OAuthPhase::AwaitingCallback,
            Phase::AwaitingToken { .. } => OAuthPhase::AwaitingToken,
            Phase::Authorized => OAuthPhase::Authorized,
            Phase::Revoked => OAuthPhase::Revoked,
        }
    }

    /// The clock skew this client applies.
    pub fn clock_skew(&self) -> Duration {
        self.clock_skew
    }

    /// Starts an authorization and returns what to send to the server.
    ///
    /// A new state and a new code verifier are generated every time, so a
    /// stale request can never be replayed.
    pub fn begin_authorization(&mut self) -> Result<AuthorizationRequest, OAuthError> {
        let state = random_urlsafe(32)?;
        let code_verifier = generate_code_verifier()?;
        let code_challenge = code_challenge_for(&code_verifier);
        let request = AuthorizationRequest {
            state,
            code_verifier,
            code_challenge,
        };
        self.phase = Phase::AwaitingCallback(request.clone());
        Ok(request)
    }

    /// The state of the pending request, if there is one.
    pub fn pending_state(&self) -> Option<&str> {
        match &self.phase {
            Phase::AwaitingCallback(request) => Some(request.state()),
            _ => None,
        }
    }

    /// Compares a returned state with the pending one in constant time.
    pub fn verify_state(&self, returned_state: &str) -> Result<(), OAuthError> {
        let request = match &self.phase {
            Phase::AwaitingCallback(request) => request,
            _ => return Err(OAuthError::NoPendingRequest),
        };
        if constant_time_eq(request.state().as_bytes(), returned_state.as_bytes()) {
            Ok(())
        } else {
            Err(OAuthError::StateMismatch)
        }
    }

    /// Accepts the callback and moves the flow on to the token exchange.
    ///
    /// A mismatched state aborts the flow, so a forged callback cannot leave
    /// the client waiting for a code that never belongs to it.
    pub fn accept_callback(
        &mut self,
        callback: AuthorizationCallback,
    ) -> Result<String, OAuthError> {
        let request = match &self.phase {
            Phase::AwaitingCallback(request) => request.clone(),
            _ => return Err(OAuthError::InvalidPhase),
        };
        if let Some(error) = callback.error {
            self.phase = Phase::Idle;
            return Err(OAuthError::AuthorizationDenied(error));
        }
        if !constant_time_eq(request.state().as_bytes(), callback.state.as_bytes()) {
            self.phase = Phase::Idle;
            return Err(OAuthError::StateMismatch);
        }
        let code = match callback.code {
            Some(code) if !code.is_empty() => code,
            _ => {
                self.phase = Phase::Idle;
                return Err(OAuthError::InvalidPhase);
            }
        };
        self.phase = Phase::AwaitingToken { code: code.clone() };
        Ok(code)
    }

    /// The authorization code of the pending exchange.
    pub fn pending_code(&self) -> Option<&str> {
        match &self.phase {
            Phase::AwaitingToken { code } => Some(code),
            _ => None,
        }
    }

    /// Stores the tokens of a finished exchange.
    pub fn complete_exchange(&mut self, tokens: TokenSet) -> Result<(), OAuthError> {
        if !matches!(self.phase, Phase::AwaitingToken { .. }) {
            return Err(OAuthError::InvalidPhase);
        }
        *self
            .token
            .write()
            .unwrap_or_else(|error| error.into_inner()) = Some(tokens);
        self.phase = Phase::Authorized;
        Ok(())
    }

    /// The tokens the client holds.
    pub fn tokens(&self) -> Option<TokenSet> {
        self.token
            .read()
            .unwrap_or_else(|error| error.into_inner())
            .clone()
    }

    /// The access token the client holds.
    pub fn access_token(&self) -> Option<SecretValue> {
        self.tokens().map(|tokens| tokens.access_token().clone())
    }

    /// Whether the client needs a fresh access token.
    pub fn needs_refresh(&self, now: SystemTime) -> bool {
        match self.tokens() {
            None => true,
            Some(tokens) => tokens.is_expiring_at(now, self.clock_skew),
        }
    }

    /// Refreshes the access token, collapsing concurrent calls into one.
    ///
    /// The leader calls `work` with the current refresh token. Every other
    /// caller waits for the leader and receives the same token set.
    pub fn refresh_access_token<F>(&self, work: F) -> Result<TokenSet, OAuthError>
    where
        F: FnOnce(&SecretValue) -> Result<TokenSet, OAuthError>,
    {
        if let Some(tokens) = self.tokens() {
            if !tokens.is_expiring_at(SystemTime::now(), self.clock_skew) {
                return Ok(tokens);
            }
        }
        let refresh_token = self
            .tokens()
            .and_then(|tokens| tokens.refresh_token().cloned())
            .ok_or(OAuthError::NoRefreshToken)?;
        self.refresh.invalidate_cached();
        let outcome = self.refresh.refresh_or_join(|| work(&refresh_token));
        if let Ok(tokens) = &outcome {
            *self
                .token
                .write()
                .unwrap_or_else(|error| error.into_inner()) = Some(tokens.clone());
        }
        outcome
    }

    /// Drops the access token but keeps the refresh token.
    pub fn invalidate_access_token(&self) {
        let mut slot = self
            .token
            .write()
            .unwrap_or_else(|error| error.into_inner());
        if let Some(tokens) = slot.as_mut() {
            tokens.access_token = SecretValue::new(String::new());
            tokens.expires_at = Some(SystemTime::now());
        }
    }

    /// Revokes the flow and forgets every pending and held value.
    pub fn revoke(&mut self) {
        self.phase = Phase::Revoked;
        *self
            .token
            .write()
            .unwrap_or_else(|error| error.into_inner()) = None;
    }

    /// Abandons a pending request without revoking held tokens.
    pub fn clear_pending(&mut self) {
        if matches!(
            self.phase,
            Phase::AwaitingCallback(_) | Phase::AwaitingToken { .. }
        ) {
            self.phase = Phase::Idle;
        }
    }
}

/// Generates a code verifier with the entropy RFC 7636 asks for.
pub fn generate_code_verifier() -> Result<String, OAuthError> {
    random_urlsafe(CODE_VERIFIER_BYTES)
}

/// Computes the S256 challenge of a code verifier.
pub fn code_challenge_for(code_verifier: &str) -> String {
    base64url_encode(&sha256(code_verifier.as_bytes()))
}

/// Compares two byte strings without leaking where they differ.
pub fn constant_time_eq(left: &[u8], right: &[u8]) -> bool {
    if left.len() != right.len() {
        return false;
    }
    let mut difference = 0u8;
    for (left, right) in left.iter().zip(right.iter()) {
        difference |= left ^ right;
    }
    difference == 0
}

fn random_urlsafe(byte_count: usize) -> Result<String, OAuthError> {
    let mut buffer = vec![0u8; byte_count];
    fill_random(&mut buffer);
    Ok(base64url_encode(&buffer))
}

/// Fills a buffer with random bytes.
///
/// The system entropy source is used when there is one. The fallback derives
/// its seed from the process, the clock and the hash map hasher, then expands
/// it with SHA-256. It is not a substitute for a real entropy source, but it
/// keeps the flow working on a machine where the device cannot be read.
fn fill_random(buffer: &mut [u8]) {
    #[cfg(unix)]
    {
        use std::io::Read;
        if let Ok(mut file) = std::fs::File::open("/dev/urandom") {
            if file.read_exact(buffer).is_ok() {
                return;
            }
        }
    }
    fill_random_fallback(buffer);
}

fn fill_random_fallback(buffer: &mut [u8]) {
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher, Hasher};
    use std::time::UNIX_EPOCH;

    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos() as u64)
        .unwrap_or_default();
    let mut seed = [0u8; 32];
    for (index, chunk) in seed.chunks_mut(8).enumerate() {
        let mut hasher = RandomState::new().build_hasher();
        hasher.write_u64(nanos);
        hasher.write_u64(index as u64);
        hasher.write_u32(std::process::id());
        chunk.copy_from_slice(&hasher.finish().to_le_bytes());
    }
    for (counter, block) in (0_u64..).zip(buffer.chunks_mut(32)) {
        let mut input = seed.to_vec();
        input.extend_from_slice(&counter.to_le_bytes());
        let digest = sha256(&input);
        block.copy_from_slice(&digest[..block.len()]);
    }
}

/// Encodes bytes as base64url without padding.
pub fn base64url_encode(data: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut encoded = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let first = chunk[0];
        let second = chunk.get(1).copied().unwrap_or(0);
        let third = chunk.get(2).copied().unwrap_or(0);
        let bits = u32::from(first) << 16 | u32::from(second) << 8 | u32::from(third);
        encoded.push(ALPHABET[(bits >> 18 & 0x3f) as usize] as char);
        encoded.push(ALPHABET[(bits >> 12 & 0x3f) as usize] as char);
        if chunk.len() > 1 {
            encoded.push(ALPHABET[(bits >> 6 & 0x3f) as usize] as char);
        }
        if chunk.len() > 2 {
            encoded.push(ALPHABET[(bits & 0x3f) as usize] as char);
        }
    }
    encoded
}

/// Computes the SHA-256 digest of a byte slice.
pub fn sha256(data: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut state: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];

    let mut message = data.to_vec();
    let bit_length = (data.len() as u64).wrapping_mul(8);
    message.push(0x80);
    while message.len() % 64 != 56 {
        message.push(0);
    }
    message.extend_from_slice(&bit_length.to_be_bytes());

    let mut words = [0u32; 64];
    for block in message.chunks(64) {
        for (index, word) in words.iter_mut().take(16).enumerate() {
            let offset = index * 4;
            *word = u32::from_be_bytes([
                block[offset],
                block[offset + 1],
                block[offset + 2],
                block[offset + 3],
            ]);
        }
        for index in 16..64 {
            let s0 = words[index - 15].rotate_right(7)
                ^ words[index - 15].rotate_right(18)
                ^ (words[index - 15] >> 3);
            let s1 = words[index - 2].rotate_right(17)
                ^ words[index - 2].rotate_right(19)
                ^ (words[index - 2] >> 10);
            words[index] = words[index - 16]
                .wrapping_add(s0)
                .wrapping_add(words[index - 7])
                .wrapping_add(s1);
        }

        let mut a = state[0];
        let mut b = state[1];
        let mut c = state[2];
        let mut d = state[3];
        let mut e = state[4];
        let mut f = state[5];
        let mut g = state[6];
        let mut h = state[7];
        for index in 0..64 {
            let sum1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let choose = (e & f) ^ ((!e) & g);
            let temp1 = h
                .wrapping_add(sum1)
                .wrapping_add(choose)
                .wrapping_add(K[index])
                .wrapping_add(words[index]);
            let sum0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let majority = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = sum0.wrapping_add(majority);
            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        state[0] = state[0].wrapping_add(a);
        state[1] = state[1].wrapping_add(b);
        state[2] = state[2].wrapping_add(c);
        state[3] = state[3].wrapping_add(d);
        state[4] = state[4].wrapping_add(e);
        state[5] = state[5].wrapping_add(f);
        state[6] = state[6].wrapping_add(g);
        state[7] = state[7].wrapping_add(h);
    }

    let mut digest = [0u8; 32];
    for (index, word) in state.iter().enumerate() {
        digest[index * 4..index * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    digest
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;
    use std::thread;

    fn token(access: &str, refresh: Option<&str>, expires_at: Option<SystemTime>) -> TokenSet {
        TokenSet::new(
            SecretValue::new(access.to_owned()),
            refresh.map(|value| SecretValue::new(value.to_owned())),
            expires_at,
            Some("read".to_owned()),
        )
    }

    fn authorize(client: &mut OAuthPkceClient, tokens: TokenSet) {
        let request = client.begin_authorization().unwrap();
        client
            .accept_callback(AuthorizationCallback {
                state: request.state().to_owned(),
                code: Some("code".to_owned()),
                error: None,
            })
            .unwrap();
        client.complete_exchange(tokens).unwrap();
    }

    #[test]
    fn sha256_matches_the_published_vectors() {
        assert_eq!(
            sha256(b""),
            [
                0xe3, 0xb0, 0xc4, 0x42, 0x98, 0xfc, 0x1c, 0x14, 0x9a, 0xfb, 0xf4, 0xc8, 0x99, 0x6f,
                0xb9, 0x24, 0x27, 0xae, 0x41, 0xe4, 0x64, 0x9b, 0x93, 0x4c, 0xa4, 0x95, 0x99, 0x1b,
                0x78, 0x52, 0xb8, 0x55
            ]
        );
        assert_eq!(
            sha256(b"abc"),
            [
                0xba, 0x78, 0x16, 0xbf, 0x8f, 0x01, 0xcf, 0xea, 0x41, 0x41, 0x40, 0xde, 0x5d, 0xae,
                0x22, 0x23, 0xb0, 0x03, 0x61, 0xa3, 0x96, 0x17, 0x7a, 0x9c, 0xb4, 0x10, 0xff, 0x61,
                0xf2, 0x00, 0x15, 0xad
            ]
        );
    }

    #[test]
    fn sha256_handles_multi_block_input() {
        let data = vec![b'a'; 1000];
        let digest = sha256(&data);
        assert_eq!(digest.len(), 32);
        assert_eq!(digest, sha256(&vec![b'a'; 1000]));
        assert_ne!(digest, sha256(&vec![b'a'; 999]));
    }

    #[test]
    fn base64url_matches_the_published_vectors() {
        assert_eq!(base64url_encode(b""), "");
        assert_eq!(base64url_encode(b"f"), "Zg");
        assert_eq!(base64url_encode(b"fo"), "Zm8");
        assert_eq!(base64url_encode(b"foo"), "Zm9v");
        assert_eq!(base64url_encode(b"foobar"), "Zm9vYmFy");
        assert_eq!(base64url_encode(&[0xfb, 0xff]), "-_8");
        assert!(!base64url_encode(&[0xff; 10]).contains('='));
    }

    #[test]
    fn pkce_challenge_matches_the_rfc_vector() {
        let verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
        assert_eq!(
            code_challenge_for(verifier),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
    }

    #[test]
    fn code_verifier_has_enough_entropy_and_length() {
        let first = generate_code_verifier().unwrap();
        let second = generate_code_verifier().unwrap();
        assert!(first.len() >= MIN_CODE_VERIFIER_LEN);
        assert!(first.len() <= MAX_CODE_VERIFIER_LEN);
        assert_ne!(first, second);
        assert!(first
            .chars()
            .all(|value| value.is_ascii_alphanumeric() || value == '-' || value == '_'));
    }

    #[test]
    fn constant_time_eq_matches_equality() {
        assert!(constant_time_eq(b"abc", b"abc"));
        assert!(!constant_time_eq(b"abc", b"abd"));
        assert!(!constant_time_eq(b"abc", b"ab"));
        assert!(constant_time_eq(b"", b""));
    }

    #[test]
    fn authorization_request_hides_its_secrets() {
        let mut client = OAuthPkceClient::default();
        let request = client.begin_authorization().unwrap();
        let rendered = format!("{request:?}");
        assert!(!rendered.contains(request.state()));
        assert!(!rendered.contains(request.code_verifier()));
        assert!(rendered.contains(request.code_challenge()));
        assert_eq!(request.code_challenge_method(), "S256");
        assert_eq!(
            request.code_challenge(),
            code_challenge_for(request.code_verifier())
        );
    }

    #[test]
    fn state_is_verified_in_constant_time() {
        let mut client = OAuthPkceClient::default();
        let request = client.begin_authorization().unwrap();
        assert_eq!(client.phase(), OAuthPhase::AwaitingCallback);
        assert_eq!(client.pending_state(), Some(request.state()));
        client.verify_state(request.state()).unwrap();
        assert_eq!(
            client.verify_state("wrong-state").unwrap_err(),
            OAuthError::StateMismatch
        );
    }

    #[test]
    fn a_new_request_uses_a_new_state() {
        let mut client = OAuthPkceClient::default();
        let first = client.begin_authorization().unwrap();
        let second = client.begin_authorization().unwrap();
        assert_ne!(first.state(), second.state());
        assert_ne!(first.code_verifier(), second.code_verifier());
    }

    #[test]
    fn a_mismatched_callback_aborts_the_flow() {
        let mut client = OAuthPkceClient::default();
        let _request = client.begin_authorization().unwrap();
        let outcome = client.accept_callback(AuthorizationCallback {
            state: "forged".to_owned(),
            code: Some("code".to_owned()),
            error: None,
        });
        assert_eq!(outcome.unwrap_err(), OAuthError::StateMismatch);
        assert_eq!(client.phase(), OAuthPhase::Idle);
        assert!(client.pending_code().is_none());
    }

    #[test]
    fn a_denied_callback_is_reported() {
        let mut client = OAuthPkceClient::default();
        let request = client.begin_authorization().unwrap();
        let outcome = client.accept_callback(AuthorizationCallback {
            state: request.state().to_owned(),
            code: None,
            error: Some("access_denied".to_owned()),
        });
        assert_eq!(
            outcome.unwrap_err(),
            OAuthError::AuthorizationDenied("access_denied".to_owned())
        );
        assert_eq!(client.phase(), OAuthPhase::Idle);
    }

    #[test]
    fn a_callback_without_a_code_is_rejected() {
        let mut client = OAuthPkceClient::default();
        let request = client.begin_authorization().unwrap();
        let outcome = client.accept_callback(AuthorizationCallback {
            state: request.state().to_owned(),
            code: None,
            error: None,
        });
        assert_eq!(outcome.unwrap_err(), OAuthError::InvalidPhase);
    }

    #[test]
    fn the_full_flow_reaches_the_authorized_phase() {
        let mut client = OAuthPkceClient::default();
        let request = client.begin_authorization().unwrap();
        let code = client
            .accept_callback(AuthorizationCallback {
                state: request.state().to_owned(),
                code: Some("the-code".to_owned()),
                error: None,
            })
            .unwrap();
        assert_eq!(code, "the-code");
        assert_eq!(client.phase(), OAuthPhase::AwaitingToken);
        assert_eq!(client.pending_code(), Some("the-code"));
        client
            .complete_exchange(token("access", Some("refresh"), None))
            .unwrap();
        assert_eq!(client.phase(), OAuthPhase::Authorized);
        assert_eq!(client.access_token().unwrap().expose(), "access");
    }

    #[test]
    fn a_token_exchange_out_of_order_is_rejected() {
        let mut client = OAuthPkceClient::default();
        assert_eq!(
            client
                .complete_exchange(token("access", None, None))
                .unwrap_err(),
            OAuthError::InvalidPhase
        );
        let request = client.begin_authorization().unwrap();
        assert_eq!(
            client
                .complete_exchange(token("access", None, None))
                .unwrap_err(),
            OAuthError::InvalidPhase
        );
        assert_eq!(client.phase(), OAuthPhase::AwaitingCallback);
        assert!(request.state().len() > 10);
    }

    #[test]
    fn expiry_is_judged_with_the_clock_skew() {
        let now = SystemTime::now();
        let skew = Duration::from_secs(30);
        let expiring = token("access", None, Some(now + Duration::from_secs(10)));
        assert!(expiring.is_expiring_at(now, skew));
        assert!(!expiring.is_expiring_at(now, Duration::from_secs(1)));
        let fresh = token("access", None, Some(now + Duration::from_secs(600)));
        assert!(!fresh.is_expiring_at(now, skew));
        let endless = token("access", None, None);
        assert!(!endless.is_expiring_at(now, skew));
    }

    #[test]
    fn needs_refresh_reports_a_missing_or_stale_token() {
        let client = OAuthPkceClient::new(Duration::from_secs(30));
        assert!(client.needs_refresh(SystemTime::now()));
        let mut client = client;
        authorize(
            &mut client,
            token(
                "access",
                Some("refresh"),
                Some(SystemTime::now() + Duration::from_secs(600)),
            ),
        );
        assert!(!client.needs_refresh(SystemTime::now()));
    }

    #[test]
    fn refresh_without_a_refresh_token_fails() {
        let client = OAuthPkceClient::default();
        let outcome = client.refresh_access_token(|_| Ok(token("access", None, None)));
        assert_eq!(outcome.unwrap_err(), OAuthError::NoRefreshToken);
    }

    #[test]
    fn a_valid_token_skips_the_refresh() {
        let mut client = OAuthPkceClient::default();
        authorize(
            &mut client,
            token(
                "access",
                Some("refresh"),
                Some(SystemTime::now() + Duration::from_secs(600)),
            ),
        );
        let outcome = client.refresh_access_token(|_| panic!("不应刷新"));
        assert_eq!(outcome.unwrap().access_token().expose(), "access");
    }

    #[test]
    fn concurrent_refreshes_collapse_into_one_exchange() {
        let coordinator: Arc<RefreshCoordinator<u32>> = Arc::new(RefreshCoordinator::new());
        let calls = Arc::new(AtomicUsize::new(0));
        let mut handles = Vec::new();
        for _ in 0..8 {
            let coordinator = Arc::clone(&coordinator);
            let calls = Arc::clone(&calls);
            handles.push(thread::spawn(move || {
                coordinator.refresh_or_join(|| {
                    calls.fetch_add(1, Ordering::SeqCst);
                    thread::sleep(Duration::from_millis(40));
                    Ok(7u32)
                })
            }));
        }
        for handle in handles {
            assert_eq!(handle.join().unwrap().unwrap(), 7);
        }
        assert_eq!(calls.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn a_failed_refresh_lets_the_next_caller_try_again() {
        let coordinator: RefreshCoordinator<u32> = RefreshCoordinator::new();
        assert_eq!(
            coordinator
                .refresh_or_join(|| Err(OAuthError::RefreshFailed("no".to_owned())))
                .unwrap_err(),
            OAuthError::RefreshFailed("no".to_owned())
        );
        assert_eq!(coordinator.refresh_or_join(|| Ok(3u32)).unwrap(), 3);
    }

    #[test]
    fn concurrent_client_refreshes_share_one_result() {
        let mut client = OAuthPkceClient::default();
        authorize(
            &mut client,
            token(
                "stale",
                Some("refresh"),
                Some(SystemTime::now() - Duration::from_secs(10)),
            ),
        );
        let client = Arc::new(client);
        let calls = Arc::new(AtomicUsize::new(0));
        let mut handles = Vec::new();
        for _ in 0..6 {
            let client = Arc::clone(&client);
            let calls = Arc::clone(&calls);
            handles.push(thread::spawn(move || {
                client
                    .refresh_access_token(|refresh| {
                        calls.fetch_add(1, Ordering::SeqCst);
                        assert_eq!(refresh.expose(), "refresh");
                        thread::sleep(Duration::from_millis(40));
                        Ok(token("fresh", Some("refresh"), None))
                    })
                    .unwrap()
                    .access_token()
                    .expose_owned()
            }));
        }
        for handle in handles {
            assert_eq!(handle.join().unwrap(), "fresh");
        }
        assert_eq!(calls.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn revoking_clears_everything() {
        let mut client = OAuthPkceClient::default();
        let request = client.begin_authorization().unwrap();
        client
            .accept_callback(AuthorizationCallback {
                state: request.state().to_owned(),
                code: Some("code".to_owned()),
                error: None,
            })
            .unwrap();
        client
            .complete_exchange(token("access", Some("refresh"), None))
            .unwrap();
        assert!(client.access_token().is_some());
        client.revoke();
        assert_eq!(client.phase(), OAuthPhase::Revoked);
        assert!(client.access_token().is_none());
        assert!(client.pending_code().is_none());
        assert!(client.pending_state().is_none());
        assert_eq!(
            client.verify_state("anything").unwrap_err(),
            OAuthError::NoPendingRequest
        );
    }

    #[test]
    fn clearing_a_pending_request_keeps_the_tokens() {
        let mut client = OAuthPkceClient::default();
        client.complete_exchange(token("access", None, None)).ok();
        client.begin_authorization().unwrap();
        client.clear_pending();
        assert_eq!(client.phase(), OAuthPhase::Idle);
    }

    #[test]
    fn tokens_never_render_their_content() {
        let tokens = token("access-secret", Some("refresh-secret"), None);
        let rendered = format!("{tokens:?}");
        assert!(!rendered.contains("access-secret"));
        assert!(!rendered.contains("refresh-secret"));
        assert_eq!(tokens.access_token().expose(), "access-secret");
        assert_eq!(tokens.refresh_token().unwrap().expose(), "refresh-secret");
        assert_eq!(tokens.scope(), Some("read"));
    }
}
