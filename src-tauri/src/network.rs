use std::collections::HashMap;
use std::fmt;
use std::io::{self, Read, Write};
use std::net::{Shutdown, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use serde_json::{json, Value};
use ureq::rustls;
use ureq::rustls::pki_types::ServerName;
use ureq::{ReadWrite, TlsConnector};

pub const CANCELLED: &str = "error.cancelled";
const MAX_RESPONSE_BYTES: usize = 2 * 1024 * 1024;

#[derive(Default)]
struct CancelState {
    cancelled: AtomicBool,
    socket: Mutex<Option<TcpStream>>,
}

/// A cancellation token shared by the runtime message handler and one host
/// network request.
#[derive(Clone, Default)]
pub struct Cancellation {
    state: Arc<CancelState>,
}

impl Cancellation {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_cancelled(&self) -> bool {
        self.state.cancelled.load(Ordering::SeqCst)
    }

    pub fn cancel(&self) {
        self.state.cancelled.store(true, Ordering::SeqCst);
        let socket = self
            .state
            .socket
            .lock()
            .ok()
            .and_then(|mut guard| guard.take());
        if let Some(socket) = socket {
            let _ = socket.shutdown(Shutdown::Both);
        }
    }

    fn attach_socket(&self, socket: &TcpStream) {
        if self.is_cancelled() {
            let _ = socket.shutdown(Shutdown::Both);
            return;
        }
        let Ok(clone) = socket.try_clone() else {
            return;
        };
        let previous = self
            .state
            .socket
            .lock()
            .ok()
            .and_then(|mut guard| guard.replace(clone));
        if let Some(previous) = previous {
            let _ = previous.shutdown(Shutdown::Both);
        }
        if self.is_cancelled() {
            let socket = self
                .state
                .socket
                .lock()
                .ok()
                .and_then(|mut guard| guard.take());
            if let Some(socket) = socket {
                let _ = socket.shutdown(Shutdown::Both);
            }
        }
    }
}

/// Tracks cancellable host network requests for the lifetime of the app.
pub struct NetworkCalls {
    in_flight: Arc<Mutex<HashMap<(String, u64), Cancellation>>>,
}

impl NetworkCalls {
    pub fn new() -> Self {
        Self {
            in_flight: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    pub fn begin(&self, session_id: &str, call_id: u64) -> InFlightCall {
        let cancellation = Cancellation::new();
        let key = (session_id.to_string(), call_id);
        if let Ok(mut map) = self.in_flight.lock() {
            if let Some(previous) = map.insert(key.clone(), cancellation.clone()) {
                previous.cancel();
            }
        }
        InFlightCall {
            in_flight: Arc::clone(&self.in_flight),
            key,
            cancellation,
        }
    }

    pub fn cancel(&self, session_id: &str, call_id: u64) -> bool {
        let key = (session_id.to_string(), call_id);
        let cancellation = self
            .in_flight
            .lock()
            .ok()
            .and_then(|mut map| map.remove(&key));
        match cancellation {
            Some(cancellation) => {
                cancellation.cancel();
                true
            }
            None => false,
        }
    }

    pub fn cancel_session(&self, session_id: &str) -> usize {
        let cancelled: Vec<Cancellation> = match self.in_flight.lock() {
            Ok(mut map) => {
                let keys: Vec<(String, u64)> = map
                    .keys()
                    .filter(|(candidate, _)| candidate == session_id)
                    .cloned()
                    .collect();
                keys.into_iter()
                    .filter_map(|key| map.remove(&key))
                    .collect()
            }
            Err(_) => Vec::new(),
        };
        let count = cancelled.len();
        for cancellation in cancelled {
            cancellation.cancel();
        }
        count
    }
}

pub struct InFlightCall {
    in_flight: Arc<Mutex<HashMap<(String, u64), Cancellation>>>,
    key: (String, u64),
    cancellation: Cancellation,
}

impl InFlightCall {
    pub fn cancellation(&self) -> Cancellation {
        self.cancellation.clone()
    }
}

impl Drop for InFlightCall {
    fn drop(&mut self) {
        if let Ok(mut map) = self.in_flight.lock() {
            if map
                .get(&self.key)
                .is_some_and(|current| Arc::ptr_eq(&current.state, &self.cancellation.state))
            {
                map.remove(&self.key);
            }
        }
    }
}

fn cancelled_io() -> io::Error {
    io::Error::new(io::ErrorKind::Interrupted, "cancelled")
}

fn request_error(cancel: &Cancellation) -> &'static str {
    if cancel.is_cancelled() {
        CANCELLED
    } else {
        "error.network.request_failed"
    }
}

fn tls_config() -> Arc<rustls::ClientConfig> {
    static CONFIG: OnceLock<Arc<rustls::ClientConfig>> = OnceLock::new();
    CONFIG
        .get_or_init(|| {
            let roots = rustls::RootCertStore {
                roots: webpki_roots::TLS_SERVER_ROOTS.to_vec(),
            };
            let config = rustls::ClientConfig::builder_with_provider(
                rustls::crypto::ring::default_provider().into(),
            )
            .with_protocol_versions(&[&rustls::version::TLS12, &rustls::version::TLS13])
            .expect("the ring provider supports TLS 1.2 and 1.3")
            .with_root_certificates(roots)
            .with_no_client_auth();
            Arc::new(config)
        })
        .clone()
}

#[derive(Clone)]
struct CancelTlsConnector {
    cancel: Cancellation,
}

impl TlsConnector for CancelTlsConnector {
    fn connect(
        &self,
        dns_name: &str,
        mut io: Box<dyn ReadWrite>,
    ) -> Result<Box<dyn ReadWrite>, ureq::Error> {
        if self.cancel.is_cancelled() {
            return Err(cancelled_io().into());
        }
        if let Some(socket) = io.socket() {
            self.cancel.attach_socket(socket);
        }
        if self.cancel.is_cancelled() {
            return Err(cancelled_io().into());
        }
        let dns_name = dns_name
            .strip_prefix('[')
            .and_then(|name| name.strip_suffix(']'))
            .unwrap_or(dns_name);
        let server_name = ServerName::try_from(dns_name)
            .map_err(|error| io::Error::other(format!("invalid dns name: {error:?}")))?
            .to_owned();
        let mut connection =
            rustls::ClientConnection::new(tls_config(), server_name).map_err(|error| {
                io::Error::other(format!("tls connection creation failed: {error}"))
            })?;
        connection.complete_io(&mut io).map_err(|error| {
            if self.cancel.is_cancelled() {
                cancelled_io()
            } else {
                io::Error::other(format!("tls connection init failed: {error}"))
            }
        })?;
        Ok(Box::new(CancelTlsStream {
            inner: rustls::StreamOwned::new(connection, io),
            cancel: self.cancel.clone(),
        }))
    }
}

struct CancelTlsStream {
    inner: rustls::StreamOwned<rustls::ClientConnection, Box<dyn ReadWrite>>,
    cancel: Cancellation,
}

impl fmt::Debug for CancelTlsStream {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("CancelTlsStream")
    }
}

impl Read for CancelTlsStream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.cancel.is_cancelled() {
            return Err(cancelled_io());
        }
        self.inner.read(buf)
    }
}

impl Write for CancelTlsStream {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if self.cancel.is_cancelled() {
            return Err(cancelled_io());
        }
        self.inner.write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

impl ReadWrite for CancelTlsStream {
    fn socket(&self) -> Option<&TcpStream> {
        self.inner.get_ref().socket()
    }
}

struct CancelReader<R> {
    inner: R,
    cancel: Cancellation,
}

impl<R: Read> Read for CancelReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.cancel.is_cancelled() {
            return Err(cancelled_io());
        }
        self.inner.read(buf)
    }
}

/// One HTTPS request performed by the host, never by the Node runtime.
///
/// On Windows a worker lets the host observe cancellation promptly.
/// Shutting the socket down interrupts a
/// blocked read on Unix, but not on Windows, where only the request
/// timeout would end the wait. The worker therefore finishes on its own
/// and its answer is dropped once the caller has returned.
#[cfg(windows)]
pub fn fetch(args: &[Value], cancel: &Cancellation) -> Result<Value, String> {
    if cancel.is_cancelled() {
        return Err(CANCELLED.to_string());
    }
    let request = args.to_vec();
    let token = cancel.clone();
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::Builder::new()
        .spawn(move || {
            let _ = sender.send(perform_fetch(&request, &token));
        })
        .map_err(|_| request_error(cancel).to_string())?;
    while !cancel.is_cancelled() {
        match receiver.recv_timeout(Duration::from_millis(50)) {
            Ok(result) if !cancel.is_cancelled() => return result,
            Ok(_) => break,
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                return Err(request_error(cancel).to_string());
            }
        }
    }
    Err(CANCELLED.to_string())
}

#[cfg(not(windows))]
pub fn fetch(args: &[Value], cancel: &Cancellation) -> Result<Value, String> {
    perform_fetch(args, cancel)
}

/// Performs the request itself. See [`fetch`] for the cancellation contract.
fn perform_fetch(args: &[Value], cancel: &Cancellation) -> Result<Value, String> {
    if cancel.is_cancelled() {
        return Err(CANCELLED.to_string());
    }
    let request = args
        .first()
        .and_then(|value| value.as_object())
        .ok_or_else(|| "error.network.invalid_url".to_string())?;
    let url = request
        .get("url")
        .and_then(|value| value.as_str())
        .ok_or_else(|| "error.network.invalid_url".to_string())?;
    let method = request
        .get("method")
        .and_then(|value| value.as_str())
        .unwrap_or("GET")
        .to_ascii_uppercase();
    let timeout_ms = request
        .get("timeoutMs")
        .and_then(|value| value.as_i64())
        .unwrap_or(15_000)
        .clamp(100, 30_000) as u64;
    let agent = ureq::AgentBuilder::new()
        // Redirects could cross an allowed host boundary. The plugin can
        // inspect a 3xx response and issue a separately authorized request.
        .redirects(0)
        .timeout(Duration::from_millis(timeout_ms))
        .tls_connector(Arc::new(CancelTlsConnector {
            cancel: cancel.clone(),
        }))
        .build();
    let mut outgoing = agent.request(&method, url);
    if let Some(headers) = request.get("headers").and_then(|value| value.as_object()) {
        for (name, value) in headers {
            if let Some(value) = value.as_str() {
                outgoing = outgoing.set(name, value);
            }
        }
    }
    let response = match request.get("body").and_then(|value| value.as_str()) {
        Some(body) => outgoing.send_string(body),
        None => outgoing.call(),
    };
    let response = match response {
        Ok(response) => response,
        Err(ureq::Error::Status(_, response)) => response,
        Err(ureq::Error::Transport(_)) => {
            return Err(request_error(cancel).to_string());
        }
    };
    if cancel.is_cancelled() {
        return Err(CANCELLED.to_string());
    }
    let status = response.status();
    let mut response_headers = serde_json::Map::new();
    for name in response.headers_names() {
        if cancel.is_cancelled() {
            return Err(CANCELLED.to_string());
        }
        if let Some(value) = response.header(&name) {
            response_headers.insert(name, Value::String(value.to_string()));
        }
    }
    let mut reader = CancelReader {
        inner: response.into_reader(),
        cancel: cancel.clone(),
    };
    let mut bytes = Vec::new();
    let mut buffer = [0u8; 16 * 1024];
    loop {
        if cancel.is_cancelled() {
            return Err(CANCELLED.to_string());
        }
        match reader.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => {
                if bytes.len() + read > MAX_RESPONSE_BYTES {
                    return Err("error.network.response_too_large".to_string());
                }
                bytes.extend_from_slice(&buffer[..read]);
            }
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => return Err(request_error(cancel).to_string()),
        }
    }
    if cancel.is_cancelled() {
        return Err(CANCELLED.to_string());
    }
    Ok(json!({
        "ok": (200..300).contains(&status),
        "status": status,
        "headers": Value::Object(response_headers),
        "body": String::from_utf8_lossy(&bytes),
        "url": url,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::sync::mpsc;
    use std::thread;
    use std::time::Instant;

    #[test]
    fn cancel_before_start_returns_cancelled() {
        let cancel = Cancellation::new();
        cancel.cancel();
        let started = Instant::now();
        let error = fetch(&[json!({"url": "https://127.0.0.1:9"})], &cancel).unwrap_err();
        assert_eq!(error, CANCELLED);
        assert!(started.elapsed() < Duration::from_millis(200));
    }

    #[test]
    fn host_cancel_unblocks_a_stalled_tls_handshake() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let (accepted_tx, accepted_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel::<()>();
        let server = thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let _ = accepted_tx.send(());
            let _ = release_rx.recv_timeout(Duration::from_secs(5));
            drop(stream);
        });
        let cancel = Cancellation::new();
        let token = cancel.clone();
        let (done_tx, done_rx) = mpsc::channel();
        let started = Instant::now();
        thread::spawn(move || {
            let result = fetch(
                &[json!({"url": format!("https://127.0.0.1:{port}/")})],
                &token,
            );
            let _ = done_tx.send(result);
        });
        accepted_rx
            .recv_timeout(Duration::from_secs(2))
            .expect("request should connect");
        thread::sleep(Duration::from_millis(50));
        cancel.cancel();
        let result = done_rx
            .recv_timeout(Duration::from_secs(1))
            .expect("fetch should return promptly after cancel");
        assert_eq!(result.unwrap_err(), CANCELLED);
        assert!(started.elapsed() < Duration::from_secs(2));
        let _ = release_tx.send(());
        server.join().unwrap();
    }

    #[test]
    fn in_flight_registry_cancels_by_call_and_session() {
        let calls = NetworkCalls::new();
        let first = calls.begin("s1", 1);
        let second = calls.begin("s1", 2);
        let third = calls.begin("s2", 1);
        assert!(calls.cancel("s1", 1));
        assert!(first.cancellation().is_cancelled());
        assert!(!second.cancellation().is_cancelled());
        assert_eq!(calls.cancel_session("s1"), 1);
        assert!(second.cancellation().is_cancelled());
        assert!(!third.cancellation().is_cancelled());
        assert_eq!(calls.cancel_session("s2"), 1);
        drop(first);

        let stale = calls.begin("s3", 7);
        let current = calls.begin("s3", 7);
        assert!(stale.cancellation().is_cancelled());
        drop(stale);
        assert!(calls.cancel("s3", 7));
        assert!(current.cancellation().is_cancelled());
    }
}
