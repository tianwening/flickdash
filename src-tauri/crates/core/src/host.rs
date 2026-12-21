use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::capabilities;
use crate::model::PluginMode;
use crate::protocol::{BootConfig, HostMessage, RuntimeMessage};
use crate::tree;

pub type MessageSink = Arc<dyn Fn(RuntimeMessage) + Send + Sync>;

const MAX_LINE_BYTES: usize = 4 * 1024 * 1024;
const WATCHDOG_INTERVAL: Duration = Duration::from_millis(250);

#[derive(Debug, thiserror::Error)]
pub enum HostError {
    #[error("plugin runtime is not running")]
    NotRunning,
    #[error("failed to start plugin runtime: {0}")]
    Spawn(#[source] std::io::Error),
    #[error("failed to start plugin runtime: {0}")]
    SpawnDetail(String),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("serialization error: {0}")]
    Serialization(#[from] serde_json::Error),
    #[error("unknown session: {0}")]
    UnknownSession(String),
    #[error("invalid handler id: {0}")]
    InvalidHandler(String),
}

#[derive(Debug, Clone)]
pub struct HostConfig {
    pub node_path: PathBuf,
    pub runtime_path: PathBuf,
    pub session_timeout: Duration,
    pub boot: BootConfig,
}

struct Process {
    child: Child,
    stdin: ChildStdin,
    generation: u64,
}

struct Session {
    deadline: Instant,
    extension: String,
}

struct Inner {
    config: HostConfig,
    process: Mutex<Option<Process>>,
    sessions: Mutex<HashMap<String, Session>>,
    sink: Mutex<Option<MessageSink>>,
    generation: AtomicU64,
    session_counter: AtomicU64,
}

impl Drop for Inner {
    fn drop(&mut self) {
        // The Node runtime is a child process: it must not outlive the host
        // when the app quits or crashes, otherwise plugin sessions leak.
        if let Ok(mut guard) = self.process.lock() {
            if let Some(process) = guard.as_mut() {
                let _ = process.child.kill();
                let _ = process.child.wait();
            }
            *guard = None;
        }
    }
}

#[derive(Clone)]
pub struct PluginHost {
    inner: Arc<Inner>,
}

impl Inner {
    fn current_generation(&self) -> u64 {
        self.generation.load(Ordering::SeqCst)
    }

    fn emit(&self, message: RuntimeMessage) {
        let sink = self
            .sink
            .lock()
            .ok()
            .and_then(|guard| guard.as_ref().cloned());
        if let Some(sink) = sink {
            sink(message);
        }
    }

    fn session_alive(&self, session_id: &str) -> bool {
        self.sessions
            .lock()
            .map(|sessions| sessions.contains_key(session_id))
            .unwrap_or(false)
    }

    fn remove_session(&self, session_id: &str) {
        if let Ok(mut sessions) = self.sessions.lock() {
            sessions.remove(session_id);
        }
    }

    fn send(&self, message: &HostMessage) -> Result<(), HostError> {
        let mut guard = self.process.lock().map_err(|_| HostError::NotRunning)?;
        let Some(process) = guard.as_mut() else {
            return Err(HostError::NotRunning);
        };
        if process.generation != self.current_generation() {
            return Err(HostError::NotRunning);
        }
        let mut line = serde_json::to_string(message)?;
        line.push('\n');
        process.stdin.write_all(line.as_bytes())?;
        process.stdin.flush()?;
        Ok(())
    }

    fn process_alive(&self) -> bool {
        let mut guard = match self.process.lock() {
            Ok(guard) => guard,
            Err(_) => return false,
        };
        match guard.as_mut() {
            Some(process) => matches!(process.child.try_wait(), Ok(None)),
            None => false,
        }
    }

    fn ensure_process(self: &Arc<Self>) -> Result<(), HostError> {
        let mut guard = self.process.lock().map_err(|_| HostError::NotRunning)?;
        if let Some(process) = guard.as_mut() {
            if matches!(process.child.try_wait(), Ok(None)) {
                return Ok(());
            }
            let _ = process.child.kill();
            let _ = process.child.wait();
            *guard = None;
        }

        let mut child = Command::new(&self.config.node_path)
            .arg(&self.config.runtime_path)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|error| {
                // Name both parts so the user can tell a missing interpreter
                // apart from a missing runtime bundle.
                HostError::SpawnDetail(format!(
                    "{} (node: {}, runtime: {})",
                    error,
                    self.config.node_path.display(),
                    self.config.runtime_path.display()
                ))
            })?;
        let stdin = child.stdin.take().ok_or(HostError::NotRunning)?;
        let stdout = child.stdout.take().ok_or(HostError::NotRunning)?;
        let stderr = child.stderr.take().ok_or(HostError::NotRunning)?;
        let generation = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
        *guard = Some(Process {
            child,
            stdin,
            generation,
        });
        drop(guard);

        spawn_stdout_reader(Arc::clone(self), stdout, generation);
        spawn_stderr_reader(Arc::clone(self), stderr, generation);
        spawn_watchdog(Arc::clone(self), generation);

        self.send(&HostMessage::Boot {
            config: self.config.boot.clone(),
        })
    }

    fn handle_message(&self, generation: u64, message: RuntimeMessage) {
        if generation != self.current_generation() {
            return;
        }
        match message {
            RuntimeMessage::Ready { .. } | RuntimeMessage::Log { .. } => self.emit(message),
            RuntimeMessage::Render { session_id, tree } => {
                if !self.session_alive(&session_id) {
                    return;
                }
                match tree::validate(&tree) {
                    Ok(()) => self.emit(RuntimeMessage::Render { session_id, tree }),
                    Err(error) => self.emit(RuntimeMessage::Failed {
                        session_id,
                        message: format!("invalid render tree: {error}"),
                    }),
                }
            }
            RuntimeMessage::HostCall {
                session_id,
                call_id,
                api,
                method,
                args,
            } => {
                if !self.session_alive(&session_id) {
                    return;
                }
                let allowed = capabilities::resolve(&api, &method).and_then(|capability| {
                    capabilities::validate_args(capability, &args).map(|_| capability)
                });
                match allowed {
                    Ok(_) => self.emit(RuntimeMessage::HostCall {
                        session_id,
                        call_id,
                        api,
                        method,
                        args,
                    }),
                    Err(error) => {
                        let _ = self.send(&HostMessage::HostResult {
                            call_id,
                            ok: false,
                            value: None,
                            error: Some(error.to_string()),
                        });
                    }
                }
            }
            RuntimeMessage::Finished { session_id } => {
                self.remove_session(&session_id);
                self.emit(RuntimeMessage::Finished { session_id });
            }
            RuntimeMessage::Failed {
                session_id,
                message,
            } => {
                self.remove_session(&session_id);
                self.emit(RuntimeMessage::Failed {
                    session_id,
                    message,
                });
            }
        }
    }

    fn process_exited(&self, generation: u64) {
        if generation != self.current_generation() {
            return;
        }
        if let Ok(mut guard) = self.process.lock() {
            if let Some(process) = guard.as_mut() {
                if process.generation == generation {
                    let _ = process.child.kill();
                    let _ = process.child.wait();
                    *guard = None;
                }
            }
        }
        let abandoned: Vec<String> = match self.sessions.lock() {
            Ok(mut sessions) => {
                let ids = sessions.keys().cloned().collect();
                sessions.clear();
                ids
            }
            Err(_) => Vec::new(),
        };
        // A crashed runtime must not leave the web view stuck on a render tree
        // that can no longer receive actions.
        for session_id in abandoned {
            self.emit(RuntimeMessage::Failed {
                session_id,
                message: "plugin runtime exited unexpectedly".into(),
            });
        }
        self.emit(RuntimeMessage::Log {
            level: "info".into(),
            message: "plugin runtime exited".into(),
        });
    }

    fn expired_sessions(&self) -> Vec<String> {
        let now = Instant::now();
        match self.sessions.lock() {
            Ok(sessions) => sessions
                .iter()
                .filter(|(_, session)| session.deadline <= now)
                .map(|(id, _)| id.clone())
                .collect(),
            Err(_) => Vec::new(),
        }
    }
}

fn spawn_stdout_reader(inner: Arc<Inner>, stdout: impl Read + Send + 'static, generation: u64) {
    let _ = std::thread::Builder::new()
        .name("plugin-runtime-stdout".into())
        .spawn(move || {
            let mut reader = BufReader::new(stdout);
            let mut buffer = Vec::new();
            loop {
                buffer.clear();
                match reader.read_until(b'\n', &mut buffer) {
                    Ok(0) => break,
                    Ok(_) => {}
                    Err(_) => break,
                }
                if buffer.len() > MAX_LINE_BYTES {
                    while !buffer.ends_with(b"\n") {
                        buffer.clear();
                        match reader.read_until(b'\n', &mut buffer) {
                            Ok(0) => break,
                            Ok(_) => {}
                            Err(_) => break,
                        }
                    }
                    inner.emit(RuntimeMessage::Log {
                        level: "error".into(),
                        message: "dropped an oversized runtime message".into(),
                    });
                    continue;
                }
                if inner.current_generation() != generation {
                    break;
                }
                let line = String::from_utf8_lossy(&buffer);
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    continue;
                }
                match serde_json::from_str::<RuntimeMessage>(trimmed) {
                    Ok(message) => inner.handle_message(generation, message),
                    Err(_) => inner.emit(RuntimeMessage::Log {
                        level: "error".into(),
                        message: format!(
                            "ignored an unparseable runtime message of {} bytes",
                            trimmed.len()
                        ),
                    }),
                }
            }
            inner.process_exited(generation);
        });
}

fn spawn_stderr_reader(inner: Arc<Inner>, stderr: impl Read + Send + 'static, generation: u64) {
    let _ = std::thread::Builder::new()
        .name("plugin-runtime-stderr".into())
        .spawn(move || {
            let reader = BufReader::new(stderr);
            for line in reader.lines() {
                let Ok(line) = line else { break };
                if inner.current_generation() != generation {
                    break;
                }
                let truncated: String = line.chars().take(500).collect();
                inner.emit(RuntimeMessage::Log {
                    level: "stderr".into(),
                    message: truncated,
                });
            }
        });
}

fn spawn_watchdog(inner: Arc<Inner>, generation: u64) {
    let _ = std::thread::Builder::new()
        .name("plugin-runtime-watchdog".into())
        .spawn(move || loop {
            std::thread::sleep(WATCHDOG_INTERVAL);
            if inner.current_generation() != generation {
                break;
            }
            for session_id in inner.expired_sessions() {
                let _ = inner.send(&HostMessage::Stop {
                    session_id: session_id.clone(),
                });
                inner.remove_session(&session_id);
                inner.emit(RuntimeMessage::Failed {
                    session_id,
                    message: "plugin session timed out".into(),
                });
            }
            if !inner.process_alive() {
                break;
            }
        });
}

impl PluginHost {
    pub fn new(config: HostConfig) -> Self {
        PluginHost {
            inner: Arc::new(Inner {
                config,
                process: Mutex::new(None),
                sessions: Mutex::new(HashMap::new()),
                sink: Mutex::new(None),
                generation: AtomicU64::new(0),
                session_counter: AtomicU64::new(0),
            }),
        }
    }

    pub fn set_sink(&self, sink: MessageSink) {
        if let Ok(mut guard) = self.inner.sink.lock() {
            *guard = Some(sink);
        }
    }

    pub fn is_running(&self) -> bool {
        self.inner.process_alive()
    }

    pub fn has_session(&self, session_id: &str) -> bool {
        self.inner.session_alive(session_id)
    }

    pub fn session_extension(&self, session_id: &str) -> Option<String> {
        self.inner.sessions.lock().ok().and_then(|sessions| {
            sessions
                .get(session_id)
                .map(|session| session.extension.clone())
        })
    }

    pub fn start_session(
        &self,
        extension: &str,
        entry: &str,
        mode: PluginMode,
        context: Value,
    ) -> Result<String, HostError> {
        self.inner.ensure_process()?;
        let session_id = format!(
            "s{}",
            self.inner.session_counter.fetch_add(1, Ordering::SeqCst) + 1
        );
        if let Ok(mut sessions) = self.inner.sessions.lock() {
            sessions.insert(
                session_id.clone(),
                Session {
                    deadline: Instant::now() + self.inner.config.session_timeout,
                    extension: extension.to_string(),
                },
            );
        }
        if let Err(error) = self.inner.send(&HostMessage::Start {
            session_id: session_id.clone(),
            entry: entry.to_string(),
            mode,
            context,
        }) {
            self.inner.remove_session(&session_id);
            return Err(error);
        }
        Ok(session_id)
    }

    pub fn dispatch(
        &self,
        session_id: &str,
        handler_id: &str,
        args: Vec<Value>,
    ) -> Result<(), HostError> {
        if !tree::is_valid_handler_id(handler_id) {
            return Err(HostError::InvalidHandler(handler_id.to_string()));
        }
        if !self.inner.session_alive(session_id) {
            return Err(HostError::UnknownSession(session_id.to_string()));
        }
        self.inner.send(&HostMessage::Dispatch {
            session_id: session_id.to_string(),
            handler_id: handler_id.to_string(),
            args,
        })
    }

    pub fn pop_navigation(&self, session_id: &str) -> Result<(), HostError> {
        if !self.inner.session_alive(session_id) {
            return Err(HostError::UnknownSession(session_id.to_string()));
        }
        self.inner.send(&HostMessage::PopNavigation {
            session_id: session_id.to_string(),
        })
    }

    pub fn stop_session(&self, session_id: &str) -> Result<(), HostError> {
        if !self.inner.session_alive(session_id) {
            return Ok(());
        }
        self.inner.remove_session(session_id);
        self.inner.send(&HostMessage::Stop {
            session_id: session_id.to_string(),
        })
    }

    pub fn respond(
        &self,
        call_id: u64,
        ok: bool,
        value: Option<Value>,
        error: Option<String>,
    ) -> Result<(), HostError> {
        self.inner.send(&HostMessage::HostResult {
            call_id,
            ok,
            value,
            error,
        })
    }

    pub fn shutdown(&self) {
        if let Ok(mut guard) = self.inner.process.lock() {
            if let Some(process) = guard.as_mut() {
                let _ = process.child.kill();
                let _ = process.child.wait();
            }
            *guard = None;
        }
        if let Ok(mut sessions) = self.inner.sessions.lock() {
            sessions.clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FAKE_RUNTIME: &str = r#"
const readline = require("readline");
const lines = readline.createInterface({ input: process.stdin });
const send = (message) => process.stdout.write(JSON.stringify(message) + "\n");
lines.on("line", (line) => {
  const message = JSON.parse(line);
  if (message.type === "boot") {
    send({ type: "ready", nodeVersion: "test" });
  } else if (message.type === "start") {
    send({
      type: "render",
      sessionId: message.sessionId,
      tree: { children: [{ id: 1, type: "List", props: {}, children: [
        { id: 2, type: "List.Item", props: { title: "Hello" }, children: [] }
      ] }] },
    });
    send({ type: "hostCall", sessionId: message.sessionId, callId: 1, api: "Clipboard", method: "copy", args: [{ text: "hi" }] });
    send({ type: "hostCall", sessionId: message.sessionId, callId: 2, api: "System", method: "exec", args: [{ cmd: "whoami" }] });
    send({ type: "render", sessionId: message.sessionId, tree: { children: [{ id: 3, type: "Evil", props: {}, children: [] }] } });
    send({ type: "hostCall", sessionId: "other", callId: 3, api: "Clipboard", method: "readText", args: [] });
  } else if (message.type === "hostResult") {
    send({ type: "log", level: "info", message: `hostResult:${message.callId}:${message.ok}` });
  } else if (message.type === "stop") {
    send({ type: "finished", sessionId: message.sessionId });
  }
});
"#;

    type Collected = Arc<Mutex<Vec<RuntimeMessage>>>;

    fn node_path() -> Option<PathBuf> {
        let path = std::env::var("PATH").ok()?;
        path.split(':')
            .map(|directory| PathBuf::from(directory).join("node"))
            .find(|candidate| candidate.is_file())
    }

    fn host_with_fake_runtime() -> Option<(PluginHost, Collected, tempfile::TempDir)> {
        let node = node_path()?;
        let directory = crate::fixture_dir();
        let runtime = directory.path().join("runtime.cjs");
        std::fs::write(&runtime, FAKE_RUNTIME).ok()?;
        let host = PluginHost::new(HostConfig {
            node_path: node,
            runtime_path: runtime,
            session_timeout: Duration::from_secs(30),
            boot: BootConfig::default(),
        });
        let collected: Collected = Arc::new(Mutex::new(Vec::new()));
        let sink_target = Arc::clone(&collected);
        host.set_sink(Arc::new(move |message| {
            if let Ok(mut messages) = sink_target.lock() {
                messages.push(message);
            }
        }));
        Some((host, collected, directory))
    }

    fn wait_for(
        collected: &Collected,
        predicate: impl Fn(&RuntimeMessage) -> bool,
    ) -> Option<RuntimeMessage> {
        let deadline = Instant::now() + Duration::from_secs(10);
        while Instant::now() < deadline {
            if let Ok(messages) = collected.lock() {
                if let Some(message) = messages.iter().find(|message| predicate(message)) {
                    return Some(message.clone());
                }
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        None
    }

    #[test]
    fn runs_a_session_and_validates_messages() {
        let Some((host, collected, _directory)) = host_with_fake_runtime() else {
            eprintln!("node not available, skipping");
            return;
        };

        let session = host
            .start_session(
                "hello",
                "/plugins/hello/greet.js",
                PluginMode::View,
                Value::Null,
            )
            .expect("session");
        assert!(host.has_session(&session));
        assert_eq!(host.session_extension(&session).as_deref(), Some("hello"));

        assert!(wait_for(&collected, |message| matches!(
            message,
            RuntimeMessage::Ready { .. }
        ))
        .is_some());

        let render = wait_for(&collected, |message| {
            matches!(message, RuntimeMessage::Render { .. })
        })
        .expect("render");
        match render {
            RuntimeMessage::Render { tree, .. } => {
                assert_eq!(tree.children[0].kind, "List");
            }
            other => panic!("unexpected: {other:?}"),
        }

        let host_call = wait_for(&collected, |message| {
            matches!(message, RuntimeMessage::HostCall { .. })
        })
        .expect("host call");
        match host_call {
            RuntimeMessage::HostCall {
                api,
                method,
                call_id,
                ..
            } => {
                assert_eq!(api, "Clipboard");
                assert_eq!(method, "copy");
                assert_eq!(call_id, 1);
            }
            other => panic!("unexpected: {other:?}"),
        }

        let denied = wait_for(
            &collected,
            |message| matches!(message, RuntimeMessage::Log { message, .. } if message.contains("hostResult:2:false")),
        );
        assert!(denied.is_some(), "denied capability should be answered");

        let failed = wait_for(&collected, |message| {
            matches!(message, RuntimeMessage::Failed { .. })
        })
        .expect("invalid tree is reported");
        match failed {
            RuntimeMessage::Failed { message, .. } => {
                assert!(message.contains("invalid render tree"));
            }
            other => panic!("unexpected: {other:?}"),
        }

        host.stop_session(&session).expect("stop");
        assert!(wait_for(&collected, |message| matches!(
            message,
            RuntimeMessage::Finished { .. }
        ))
        .is_some());
        assert!(!host.has_session(&session));

        let messages = collected.lock().expect("collected").clone();
        assert!(
            !messages
                .iter()
                .any(|message| matches!(message, RuntimeMessage::HostCall { call_id: 3, .. })),
            "host calls for unknown sessions must be dropped"
        );
        assert!(
            !messages
                .iter()
                .any(|message| matches!(message, RuntimeMessage::HostCall { call_id: 2, .. })),
            "denied capabilities must not reach the host"
        );
        host.shutdown();
    }

    #[test]
    fn rejects_invalid_handler_ids_and_unknown_sessions() {
        let Some((host, _collected, _directory)) = host_with_fake_runtime() else {
            eprintln!("node not available, skipping");
            return;
        };
        assert!(matches!(
            host.dispatch("s1", "bad-handle", Vec::new()),
            Err(HostError::InvalidHandler(_))
        ));
        assert!(matches!(
            host.dispatch("missing", "1:onAction", Vec::new()),
            Err(HostError::UnknownSession(_))
        ));
        host.shutdown();
    }

    #[test]
    fn a_crashed_runtime_reports_active_sessions_as_failed() {
        const CRASHING_RUNTIME: &str = r#"
const readline = require("readline");
const lines = readline.createInterface({ input: process.stdin });
lines.on("line", (line) => {
  const message = JSON.parse(line);
  if (message.type === "start") {
    process.exit(7);
  }
});
"#;
        let Some(node) = node_path() else {
            eprintln!("node not available, skipping");
            return;
        };
        let directory = crate::fixture_dir();
        let runtime = directory.path().join("runtime.cjs");
        std::fs::write(&runtime, CRASHING_RUNTIME).expect("write runtime");
        let host = PluginHost::new(HostConfig {
            node_path: node,
            runtime_path: runtime,
            session_timeout: Duration::from_secs(30),
            boot: BootConfig::default(),
        });
        let collected: Collected = Arc::new(Mutex::new(Vec::new()));
        let sink_target = Arc::clone(&collected);
        host.set_sink(Arc::new(move |message| {
            if let Ok(mut messages) = sink_target.lock() {
                messages.push(message);
            }
        }));
        let session = host
            .start_session(
                "hello",
                "/plugins/hello/crash.js",
                PluginMode::View,
                Value::Null,
            )
            .expect("session");
        let failed = wait_for(&collected, |message| {
            matches!(message, RuntimeMessage::Failed { session_id, .. } if session_id == &session)
        })
        .expect("a crashed runtime must fail its sessions");
        match failed {
            RuntimeMessage::Failed { message, .. } => {
                assert!(message.contains("exited"));
            }
            other => panic!("unexpected: {other:?}"),
        }
        assert!(!host.has_session(&session));
        host.shutdown();
    }
}
