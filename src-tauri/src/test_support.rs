//! Test-only helpers.
//!
//! The helpers here are only compiled for the tests. They run on the
//! loopback interface and never leave the machine: the fake authorization
//! server binds to `127.0.0.1` on a port the operating system picks, and
//! the HTTP client speaks plain HTTP to it.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

/// The answer of one HTTP exchange.
#[derive(Debug, Clone)]
pub struct HttpResponse {
    pub status: u16,
    pub headers: BTreeMap<String, String>,
    pub body: String,
}

impl HttpResponse {
    /// The value of a header, looked up without regard to its case.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .get(&name.to_lowercase())
            .map(|value| value.as_str())
    }

    /// The value of a query parameter of the answer.
    pub fn query_value(&self, name: &str) -> Option<String> {
        let location = self.header("location")?;
        let query = location.split_once('?').map(|(_, query)| query)?;
        for pair in query.split('&') {
            if let Some((key, value)) = pair.split_once('=') {
                if key == name {
                    return Some(percent_decode(value));
                }
            }
        }
        None
    }
}

fn percent_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'%' if index + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[index + 1..index + 3]).unwrap_or("");
                match u8::from_str_radix(hex, 16) {
                    Ok(byte) => {
                        out.push(byte);
                        index += 3;
                    }
                    Err(_) => {
                        out.push(bytes[index]);
                        index += 1;
                    }
                }
            }
            b'+' => {
                out.push(b' ');
                index += 1;
            }
            byte => {
                out.push(byte);
                index += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Sends one request to the loopback interface and reads the answer.
pub fn http_request(
    port: u16,
    method: &str,
    path: &str,
    body: Option<(&str, &str)>,
) -> Result<HttpResponse, String> {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).map_err(|err| err.to_string())?;
    let mut request = format!(
        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n"
    );
    if let Some((content_type, content)) = body {
        request.push_str(&format!("Content-Type: {content_type}\r\n"));
        request.push_str(&format!("Content-Length: {}\r\n", content.len()));
    }
    request.push_str("\r\n");
    if let Some((_, content)) = body {
        request.push_str(content);
    }
    stream
        .write_all(request.as_bytes())
        .map_err(|err| err.to_string())?;
    stream.flush().map_err(|err| err.to_string())?;

    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).map_err(|err| err.to_string())?;
    let text = String::from_utf8_lossy(&raw).into_owned();
    let (head, body) = text.split_once("\r\n\r\n").unwrap_or((text.as_str(), ""));
    let mut lines = head.split("\r\n");
    let status_line = lines.next().unwrap_or_default();
    let status = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|code| code.parse::<u16>().ok())
        .unwrap_or(0);
    let mut headers = BTreeMap::new();
    for line in lines {
        if let Some((name, value)) = line.split_once(':') {
            headers.insert(name.trim().to_lowercase(), value.trim().to_string());
        }
    }
    Ok(HttpResponse {
        status,
        headers,
        body: body.to_string(),
    })
}

/// A fake OAuth 2.0 authorization server on the loopback interface.
///
/// It answers the authorization request with a redirect that carries a code
/// and the state, and it answers the token request with a token set. Every
/// request is recorded so a test can check what the client actually sent.
pub struct FakeOAuthServer {
    port: u16,
    requests: Arc<Mutex<Vec<String>>>,
    running: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}

impl FakeOAuthServer {
    /// Starts the server on a port the operating system picks.
    pub fn start() -> Self {
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("loopback listener");
        let port = listener.local_addr().expect("listener address").port();
        listener
            .set_nonblocking(true)
            .expect("non blocking listener");
        let requests: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        let running = Arc::new(AtomicBool::new(true));
        let worker_requests = Arc::clone(&requests);
        let worker_running = Arc::clone(&running);
        let worker = std::thread::spawn(move || {
            while worker_running.load(Ordering::Relaxed) {
                let stream = match listener.accept() {
                    Ok((stream, _)) => stream,
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(std::time::Duration::from_millis(10));
                        continue;
                    }
                    Err(_) => break,
                };
                if !worker_running.load(Ordering::Relaxed) {
                    break;
                }
                let recorded = Arc::clone(&worker_requests);
                serve_one(stream, recorded);
            }
        });
        Self {
            port,
            requests,
            running,
            worker: Some(worker),
        }
    }

    /// The port the server listens on.
    pub fn port(&self) -> u16 {
        self.port
    }

    /// The request lines the server received.
    pub fn requests(&self) -> Vec<String> {
        self.requests
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_default()
    }

    /// Whether a request matches the needle.
    pub fn saw_request(&self, needle: &str) -> bool {
        self.requests()
            .iter()
            .any(|line| line.contains(needle))
    }
}

impl Drop for FakeOAuthServer {
    fn drop(&mut self) {
        self.running.store(false, Ordering::Relaxed);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

fn serve_one(mut stream: TcpStream, requests: Arc<Mutex<Vec<String>>>) {
    let mut reader = BufReader::new(match stream.try_clone() {
        Ok(clone) => clone,
        Err(_) => return,
    });
    let mut request_line = String::new();
    if reader.read_line(&mut request_line).is_err() {
        return;
    }
    let mut content_length = 0usize;
    loop {
        let mut header = String::new();
        match reader.read_line(&mut header) {
            Ok(0) => break,
            Ok(_) => {}
            Err(_) => return,
        }
        let trimmed = header.trim_end();
        if trimmed.is_empty() {
            break;
        }
        if let Some((name, value)) = trimmed.split_once(':') {
            if name.trim().eq_ignore_ascii_case("content-length") {
                content_length = value.trim().parse().unwrap_or(0);
            }
        }
    }
    let mut body = vec![0u8; content_length];
    if content_length > 0 && reader.read_exact(&mut body).is_err() {
        return;
    }
    let body = String::from_utf8_lossy(&body).into_owned();
    if let Ok(mut guard) = requests.lock() {
        guard.push(format!("{request_line}{body}"));
    }

    let path = request_line.split_whitespace().nth(1).unwrap_or_default();
    if path.starts_with("/authorize") {
        let query = path.split_once('?').map(|(_, query)| query).unwrap_or("");
        let mut state = String::new();
        let mut redirect = "http://127.0.0.1/callback".to_string();
        for pair in query.split('&') {
            if let Some((key, value)) = pair.split_once('=') {
                match key {
                    "state" => state = percent_decode(value),
                    "redirect_uri" => redirect = percent_decode(value),
                    _ => {}
                }
            }
        }
        let separator = if redirect.contains('?') { '&' } else { '?' };
        let location = format!("{redirect}{separator}code=fixture-authorization-code&state={state}");
        let response = format!(
            "HTTP/1.1 302 Found\r\nLocation: {location}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
        );
        let _ = stream.write_all(response.as_bytes());
        let _ = stream.flush();
        return;
    }
    if path.starts_with("/token") {
        let payload = "{\"access_token\":\"fixture-access-token\",\"refresh_token\":\"fixture-refresh-token\",\"token_type\":\"Bearer\",\"expires_in\":3600,\"scope\":\"read\"}";
        let response = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{payload}",
            payload.len()
        );
        let _ = stream.write_all(response.as_bytes());
        let _ = stream.flush();
        return;
    }
    let response = "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
    let _ = stream.write_all(response.as_bytes());
    let _ = stream.flush();
}

/// Parses a flat JSON object into its fields.
pub fn json_fields(body: &str) -> BTreeMap<String, String> {
    let mut fields = BTreeMap::new();
    let trimmed = body.trim().trim_start_matches('{').trim_end_matches('}');
    for pair in trimmed.split(',') {
        if let Some((key, value)) = pair.split_once(':') {
            let key = key.trim().trim_matches('"').to_string();
            let value = value.trim().trim_matches('"').to_string();
            fields.insert(key, value);
        }
    }
    fields
}
