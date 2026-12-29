use std::any::Any;
use std::collections::HashMap;
use std::ffi::OsString;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::capabilities;
use crate::model::PluginMode;
use crate::protocol::{BootConfig, HostMessage, RuntimeMessage};
use crate::tree;

pub type MessageSink = Arc<dyn Fn(RuntimeMessage) + Send + Sync>;

/// A runtime process created by the core or by a platform-specific sandbox.
pub trait RuntimeChild: Send {
    fn take_stdin(&mut self) -> Option<Box<dyn Write + Send>>;
    fn take_stdout(&mut self) -> Option<Box<dyn Read + Send>>;
    fn take_stderr(&mut self) -> Option<Box<dyn Read + Send>>;
    fn kill(&mut self) -> io::Result<()>;
    fn wait(&mut self) -> io::Result<()>;
    fn try_wait(&mut self) -> io::Result<Option<()>>;
}

impl RuntimeChild for Child {
    fn take_stdin(&mut self) -> Option<Box<dyn Write + Send>> {
        self.stdin
            .take()
            .map(|stdin| Box::new(stdin) as Box<dyn Write + Send>)
    }

    fn take_stdout(&mut self) -> Option<Box<dyn Read + Send>> {
        self.stdout
            .take()
            .map(|stdout| Box::new(stdout) as Box<dyn Read + Send>)
    }

    fn take_stderr(&mut self) -> Option<Box<dyn Read + Send>> {
        self.stderr
            .take()
            .map(|stderr| Box::new(stderr) as Box<dyn Read + Send>)
    }

    fn kill(&mut self) -> io::Result<()> {
        Child::kill(self)
    }

    fn wait(&mut self) -> io::Result<()> {
        Child::wait(self).map(|_| ())
    }

    fn try_wait(&mut self) -> io::Result<Option<()>> {
        Child::try_wait(self).map(|status| status.map(|_| ()))
    }
}

/// Operating-system containment hook attached to a freshly spawned runtime.
///
/// It returns an opaque guard that releases the containment when dropped, or a
/// technical detail when the runtime cannot be contained.
pub type RuntimeContainment = fn(&Child) -> Result<Box<dyn Any + Send>, String>;

/// Creates a runtime process inside a platform-specific sandbox.
///
/// The returned child owns its containment for as long as it lives. An error
/// aborts startup instead of falling back to an uncontained process.
pub type RuntimeSpawner = fn(&RuntimeLauncher) -> Result<Box<dyn RuntimeChild>, String>;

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
    #[error("error.plugin.sandbox_unavailable: {0}")]
    SandboxUnavailable(String),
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
pub struct RuntimeLauncher {
    pub program: PathBuf,
    pub args: Vec<OsString>,
    pub read_roots: Vec<PathBuf>,
    /// The isolated directory the runtime reports as `LOCALAPPDATA`.
    ///
    /// Windows builds the low-box token of an AppContainer from that
    /// variable and refuses to start the process when it is missing, so the
    /// runtime needs an isolated path here instead of the profile of the
    /// user.
    #[cfg(windows)]
    pub local_app_data: PathBuf,
}

#[derive(Debug, Clone)]
pub struct HostConfig {
    pub node_path: PathBuf,
    pub runtime_path: PathBuf,
    pub session_timeout: Duration,
    pub boot: BootConfig,
    /// Optional operating-system sandbox wrapper around the Node runtime.
    pub launcher: Option<RuntimeLauncher>,
    /// Operating-system containment attached to a freshly spawned runtime.
    ///
    /// The returned guard is kept for as long as the process runs. A failure
    /// aborts the spawn instead of running the runtime uncontained.
    pub containment: Option<RuntimeContainment>,
    /// Platform-specific spawn path that creates the process already inside
    /// its operating-system sandbox. When set, `containment` is not called.
    pub spawner: Option<RuntimeSpawner>,
}

struct Process {
    child: Box<dyn RuntimeChild>,
    stdin: Box<dyn Write + Send>,
    generation: u64,
    /// Opaque OS containment handle; dropping it releases the containment.
    _containment: Option<Box<dyn Any + Send>>,
}

struct Session {
    deadline: Instant,
    extension: String,
    entry: String,
    generation: u64,
    stopping: bool,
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
        self.generation.fetch_add(1, Ordering::SeqCst);
        if let Ok(mut guard) = self.process.lock() {
            reap_process(&mut guard);
        }
    }
}

fn reap_process(guard: &mut Option<Process>) {
    if let Some(process) = guard.as_mut() {
        let _ = process.child.kill();
        let _ = process.child.wait();
    }
    *guard = None;
}

fn watchdog_interval(session_timeout: Duration) -> Duration {
    let quarter = session_timeout / 4;
    quarter
        .max(Duration::from_millis(10))
        .min(WATCHDOG_INTERVAL)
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
            .map(|sessions| {
                sessions
                    .get(session_id)
                    .is_some_and(|session| !session.stopping)
            })
            .unwrap_or(false)
    }

    fn session_generation(&self, session_id: &str) -> Option<u64> {
        self.sessions.lock().ok().and_then(|sessions| {
            sessions
                .get(session_id)
                .filter(|session| !session.stopping)
                .map(|session| session.generation)
        })
    }

    fn mark_session_stopping(&self, session_id: &str) -> Option<u64> {
        self.sessions.lock().ok().and_then(|mut sessions| {
            let session = sessions.get_mut(session_id)?;
            if session.stopping {
                return None;
            }
            session.stopping = true;
            Some(session.generation)
        })
    }

    fn session_alive_in_generation(&self, session_id: &str, generation: u64) -> bool {
        self.sessions
            .lock()
            .map(|sessions| {
                sessions
                    .get(session_id)
                    .is_some_and(|session| session.generation == generation && !session.stopping)
            })
            .unwrap_or(false)
    }

    fn take_session_in_generation(&self, session_id: &str, generation: u64) -> bool {
        self.sessions
            .lock()
            .map(|mut sessions| {
                let matches = sessions
                    .get(session_id)
                    .is_some_and(|session| session.generation == generation);
                if matches {
                    sessions.remove(session_id);
                }
                matches
            })
            .unwrap_or(false)
    }

    fn remove_session(&self, session_id: &str) {
        if let Ok(mut sessions) = self.sessions.lock() {
            sessions.remove(session_id);
        }
    }

    fn abandon_generation_sessions(&self, generation: u64, reason: &str) {
        let abandoned: Vec<String> = match self.sessions.lock() {
            Ok(mut sessions) => {
                let ids: Vec<String> = sessions
                    .iter()
                    .filter(|(_, session)| session.generation == generation)
                    .map(|(session_id, _)| session_id.clone())
                    .collect();
                let mut active_ids = Vec::new();
                for session_id in ids {
                    let stopping = sessions
                        .remove(&session_id)
                        .is_some_and(|session| session.stopping);
                    if !stopping {
                        active_ids.push(session_id);
                    }
                }
                active_ids
            }
            Err(_) => Vec::new(),
        };
        for session_id in abandoned {
            self.emit(RuntimeMessage::Failed {
                session_id,
                message: reason.into(),
            });
        }
    }

    fn send_for_generation(&self, generation: u64, message: &HostMessage) -> Result<(), HostError> {
        let mut guard = self.process.lock().map_err(|_| HostError::NotRunning)?;
        let Some(process) = guard.as_mut() else {
            return Err(HostError::NotRunning);
        };
        if process.generation != generation || process.generation != self.current_generation() {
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
            Some(process) => {
                process.generation == self.current_generation()
                    && matches!(process.child.try_wait(), Ok(None))
            }
            None => false,
        }
    }

    fn ensure_process(self: &Arc<Self>) -> Result<u64, HostError> {
        let mut guard = self.process.lock().map_err(|_| HostError::NotRunning)?;
        let mut dead_generation = None;
        if let Some(process) = guard.as_mut() {
            if process.generation == self.current_generation()
                && matches!(process.child.try_wait(), Ok(None))
            {
                return Ok(process.generation);
            }
            dead_generation = Some(process.generation);
            self.generation.fetch_add(1, Ordering::SeqCst);
            reap_process(&mut guard);
        }

        let (mut child, containment): (Box<dyn RuntimeChild>, _) =
            if let Some(spawner) = self.config.spawner {
                let launcher = self.config.launcher.as_ref().ok_or_else(|| {
                    HostError::SandboxUnavailable(
                        "platform spawner requires a runtime launcher".into(),
                    )
                })?;
                let child = spawner(launcher).map_err(HostError::SandboxUnavailable)?;
                (child, None)
            } else {
                let mut command = match &self.config.launcher {
                    Some(launcher) => {
                        let mut command = Command::new(&launcher.program);
                        command.args(&launcher.args);
                        command
                    }
                    None => {
                        let mut command = Command::new(&self.config.node_path);
                        command.arg(&self.config.runtime_path);
                        command
                    }
                };
                // The runtime never needs the launcher's environment. Clearing it keeps
                // user tokens and paths out of an escaped VM context; on Windows Node
                // still receives the two non-secret variables its loader uses.
                command.env_clear();
                #[cfg(target_os = "windows")]
                for key in ["SystemRoot", "WINDIR"] {
                    if let Some(value) = std::env::var_os(key) {
                        command.env(key, value);
                    }
                }
                #[cfg(target_os = "windows")]
                {
                    use std::os::windows::process::CommandExt;
                    // Flickdash is a GUI-subsystem process; without this flag Windows
                    // would create a console window for the console-subsystem Node.
                    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
                    command.creation_flags(CREATE_NO_WINDOW);
                }
                let mut child = command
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
                let containment = match self.config.containment {
                    Some(adopt) => match adopt(&child) {
                        Ok(guard) => Some(guard),
                        Err(detail) => {
                            let _ = child.kill();
                            let _ = child.wait();
                            return Err(HostError::SandboxUnavailable(detail));
                        }
                    },
                    None => None,
                };
                (Box::new(child) as Box<dyn RuntimeChild>, containment)
            };
        let mut stdin = match child.take_stdin() {
            Some(stdin) => stdin,
            None => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(HostError::NotRunning);
            }
        };
        let stdout = match child.take_stdout() {
            Some(stdout) => stdout,
            None => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(HostError::NotRunning);
            }
        };
        let stderr = match child.take_stderr() {
            Some(stderr) => stderr,
            None => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(HostError::NotRunning);
            }
        };

        let boot_result = serde_json::to_string(&HostMessage::Boot {
            config: self.config.boot.clone(),
        })
        .map_err(HostError::Serialization)
        .and_then(|mut line| {
            line.push('\n');
            stdin.write_all(line.as_bytes())?;
            stdin.flush()?;
            Ok(())
        });
        if let Err(error) = boot_result {
            let _ = child.kill();
            let _ = child.wait();
            drop(guard);
            if let Some(previous) = dead_generation {
                self.abandon_generation_sessions(previous, "plugin runtime exited unexpectedly");
                self.emit(RuntimeMessage::Log {
                    level: "info".into(),
                    message: "plugin runtime exited".into(),
                });
            }
            return Err(error);
        }

        let generation = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
        *guard = Some(Process {
            child,
            stdin,
            generation,
            _containment: containment,
        });
        drop(guard);

        if let Some(previous) = dead_generation {
            self.abandon_generation_sessions(previous, "plugin runtime exited unexpectedly");
            self.emit(RuntimeMessage::Log {
                level: "info".into(),
                message: "plugin runtime exited".into(),
            });
        }

        spawn_stdout_reader(Arc::clone(self), stdout, generation);
        spawn_stderr_reader(Arc::clone(self), stderr, generation);
        spawn_watchdog(Arc::clone(self), generation);

        Ok(generation)
    }

    fn handle_message(&self, generation: u64, message: RuntimeMessage) {
        if generation != self.current_generation() {
            return;
        }
        match message {
            RuntimeMessage::Ready { .. } | RuntimeMessage::Log { .. } => self.emit(message),
            RuntimeMessage::Render { session_id, tree } => {
                if !self.session_alive_in_generation(&session_id, generation) {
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
                if !self.session_alive_in_generation(&session_id, generation) {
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
                        let _ = self.send_for_generation(
                            generation,
                            &HostMessage::HostResult {
                                session_id: session_id.clone(),
                                call_id,
                                ok: false,
                                value: None,
                                error: Some(error.to_string()),
                            },
                        );
                    }
                }
            }
            RuntimeMessage::CancelHostCall {
                session_id,
                call_id,
            } => {
                if self.session_alive_in_generation(&session_id, generation) {
                    self.emit(RuntimeMessage::CancelHostCall {
                        session_id,
                        call_id,
                    });
                }
            }
            RuntimeMessage::Finished { session_id } => {
                if self.take_session_in_generation(&session_id, generation) {
                    self.emit(RuntimeMessage::Finished { session_id });
                }
            }
            RuntimeMessage::Failed {
                session_id,
                message,
            } => {
                if self.take_session_in_generation(&session_id, generation) {
                    self.emit(RuntimeMessage::Failed {
                        session_id,
                        message,
                    });
                }
            }
        }
    }

    fn process_exited(&self, generation: u64) {
        let mut reaped = false;
        if let Ok(mut guard) = self.process.lock() {
            if generation != self.current_generation() {
                return;
            }
            if let Some(process) = guard.as_mut() {
                if process.generation == generation {
                    reap_process(&mut guard);
                    reaped = true;
                }
            }
        } else {
            return;
        }
        // A crashed runtime must not leave the web view stuck on a render tree
        // that can no longer receive actions.
        self.abandon_generation_sessions(generation, "plugin runtime exited unexpectedly");
        if reaped {
            self.emit(RuntimeMessage::Log {
                level: "info".into(),
                message: "plugin runtime exited".into(),
            });
        }
    }

    fn reclaim_timed_out(&self, generation: u64) {
        let now = Instant::now();
        let has_expired = self
            .sessions
            .lock()
            .map(|sessions| {
                sessions
                    .values()
                    .any(|session| session.generation == generation && session.deadline <= now)
            })
            .unwrap_or(false);
        if !has_expired {
            return;
        }
        let mut reaped = false;
        if let Ok(mut guard) = self.process.lock() {
            if generation != self.current_generation() {
                return;
            }
            self.generation.fetch_add(1, Ordering::SeqCst);
            if let Some(process) = guard.as_mut() {
                if process.generation == generation {
                    reap_process(&mut guard);
                    reaped = true;
                }
            }
        } else {
            return;
        }
        let (expired_ids, sibling_ids): (Vec<String>, Vec<String>) = match self.sessions.lock() {
            Ok(mut sessions) => {
                let mut expired_ids = Vec::new();
                let mut sibling_ids = Vec::new();
                for (session_id, session) in sessions.iter() {
                    if session.generation == generation {
                        if session.deadline <= now {
                            expired_ids.push(session_id.clone());
                        } else {
                            sibling_ids.push(session_id.clone());
                        }
                    }
                }
                for session_id in expired_ids.iter().chain(sibling_ids.iter()) {
                    sessions.remove(session_id);
                }
                (expired_ids, sibling_ids)
            }
            Err(_) => (Vec::new(), Vec::new()),
        };
        for session_id in expired_ids {
            self.emit(RuntimeMessage::Failed {
                session_id,
                message: "plugin session timed out".into(),
            });
        }
        for session_id in sibling_ids {
            self.emit(RuntimeMessage::Failed {
                session_id,
                message: "plugin runtime exited unexpectedly".into(),
            });
        }
        if reaped {
            self.emit(RuntimeMessage::Log {
                level: "info".into(),
                message: "plugin runtime reclaimed after timeout".into(),
            });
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
                    if inner.current_generation() != generation {
                        break;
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
    let interval = watchdog_interval(inner.config.session_timeout);
    let _ = std::thread::Builder::new()
        .name("plugin-runtime-watchdog".into())
        .spawn(move || loop {
            std::thread::sleep(interval);
            if inner.current_generation() != generation {
                break;
            }
            inner.reclaim_timed_out(generation);
            if inner.current_generation() != generation || !inner.process_alive() {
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

    pub fn session_entry(&self, session_id: &str) -> Option<String> {
        self.inner.sessions.lock().ok().and_then(|sessions| {
            sessions
                .get(session_id)
                .map(|session| session.entry.clone())
        })
    }

    pub fn start_session(
        &self,
        extension: &str,
        entry: &str,
        mode: PluginMode,
        context: Value,
    ) -> Result<String, HostError> {
        let generation = self.inner.ensure_process()?;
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
                    entry: entry.to_string(),
                    generation,
                    stopping: false,
                },
            );
        }
        if let Err(error) = self.inner.send_for_generation(
            generation,
            &HostMessage::Start {
                session_id: session_id.clone(),
                entry: entry.to_string(),
                mode,
                context,
            },
        ) {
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
        let Some(generation) = self.inner.session_generation(session_id) else {
            return Err(HostError::UnknownSession(session_id.to_string()));
        };
        self.inner.send_for_generation(
            generation,
            &HostMessage::Dispatch {
                session_id: session_id.to_string(),
                handler_id: handler_id.to_string(),
                args,
            },
        )
    }

    pub fn pop_navigation(&self, session_id: &str) -> Result<(), HostError> {
        let Some(generation) = self.inner.session_generation(session_id) else {
            return Err(HostError::UnknownSession(session_id.to_string()));
        };
        self.inner.send_for_generation(
            generation,
            &HostMessage::PopNavigation {
                session_id: session_id.to_string(),
            },
        )
    }

    pub fn stop_session(&self, session_id: &str) -> Result<(), HostError> {
        let Some(generation) = self.inner.mark_session_stopping(session_id) else {
            return Ok(());
        };
        let result = self.inner.send_for_generation(
            generation,
            &HostMessage::Stop {
                session_id: session_id.to_string(),
            },
        );
        if result.is_err() {
            self.inner.remove_session(session_id);
        }
        result
    }

    pub fn respond(
        &self,
        session_id: &str,
        call_id: u64,
        ok: bool,
        value: Option<Value>,
        error: Option<String>,
    ) -> Result<(), HostError> {
        let Some(generation) = self.inner.session_generation(session_id) else {
            return Err(HostError::UnknownSession(session_id.to_string()));
        };
        self.inner.send_for_generation(
            generation,
            &HostMessage::HostResult {
                session_id: session_id.to_string(),
                call_id,
                ok,
                value,
                error,
            },
        )
    }

    pub fn shutdown(&self) {
        self.inner.generation.fetch_add(1, Ordering::SeqCst);
        if let Ok(mut guard) = self.inner.process.lock() {
            reap_process(&mut guard);
        }
        if let Ok(mut sessions) = self.inner.sessions.lock() {
            sessions.clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;
    use std::sync::mpsc::{self, Receiver};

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

    const RECOVERY_RUNTIME: &str = r#"
const readline = require("readline");
const lines = readline.createInterface({ input: process.stdin });
const send = (message) => process.stdout.write(JSON.stringify(message) + "\n");
lines.on("line", (line) => {
  const message = JSON.parse(line);
  if (message.type === "boot") {
    send({ type: "log", level: "info", message: `pid:${process.pid}` });
    send({ type: "ready", nodeVersion: "test" });
  } else if (message.type === "start") {
    if (message.entry.endsWith("crash.js")) {
      process.exit(7);
    } else if (message.entry.endsWith("eof.js")) {
      process.stdout.end(() => process.exit(0));
    } else if (message.entry.endsWith("hang.js")) {
      send({
        type: "render",
        sessionId: message.sessionId,
        tree: { children: [{ id: 1, type: "List", props: {}, children: [] }] },
      });
    } else if (message.entry.endsWith("mismatch.js")) {
      send({ type: "finished", sessionId: "wrong-session" });
      send({ type: "failed", sessionId: "wrong-session", message: "stale failure" });
      send({ type: "render", sessionId: "wrong-session", tree: { children: [{ id: 9, type: "List", props: {}, children: [] }] } });
      send({
        type: "render",
        sessionId: message.sessionId,
        tree: { children: [{ id: 1, type: "List", props: {}, children: [] }] },
      });
    } else {
      send({
        type: "render",
        sessionId: message.sessionId,
        tree: { children: [{ id: 1, type: "List", props: {}, children: [
          { id: 2, type: "List.Item", props: { title: "Recovered" }, children: [] }
        ] }] },
      });
    }
  } else if (message.type === "stop") {
    if (!message.sessionId.includes("ignore-stop")) {
      send({ type: "finished", sessionId: message.sessionId });
    }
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

    fn host_with_script(
        script: &str,
        session_timeout: Duration,
    ) -> Option<(
        PluginHost,
        Receiver<RuntimeMessage>,
        Collected,
        tempfile::TempDir,
    )> {
        let node = node_path()?;
        let directory = crate::fixture_dir();
        let runtime = directory.path().join("runtime.cjs");
        std::fs::write(&runtime, script).ok()?;
        let host = PluginHost::new(HostConfig {
            node_path: node,
            runtime_path: runtime,
            session_timeout,
            boot: BootConfig::default(),
            launcher: None,
            containment: None,
            spawner: None,
        });
        let (sender, receiver) = mpsc::channel();
        let collected: Collected = Arc::new(Mutex::new(Vec::new()));
        let sink_target = Arc::clone(&collected);
        host.set_sink(Arc::new(move |message| {
            if let Ok(mut messages) = sink_target.lock() {
                messages.push(message.clone());
            }
            let _ = sender.send(message);
        }));
        Some((host, receiver, collected, directory))
    }

    fn recv_until(
        receiver: &Receiver<RuntimeMessage>,
        timeout: Duration,
        predicate: impl Fn(&RuntimeMessage) -> bool,
    ) -> Option<RuntimeMessage> {
        let deadline = Instant::now() + timeout;
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return None;
            }
            match receiver.recv_timeout(remaining) {
                Ok(message) => {
                    if predicate(&message) {
                        return Some(message);
                    }
                }
                Err(_) => return None,
            }
        }
    }

    fn parse_pid(message: &RuntimeMessage) -> Option<u32> {
        match message {
            RuntimeMessage::Log { message, .. } => message
                .strip_prefix("pid:")
                .and_then(|value| value.parse().ok()),
            _ => None,
        }
    }

    #[cfg(unix)]
    fn pid_is_running(pid: u32) -> bool {
        Command::new("kill")
            .args(["-0", &pid.to_string()])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|status| status.success())
            .unwrap_or(false)
    }

    #[cfg(unix)]
    fn wait_pid_exited(pid: u32, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        while Instant::now() < deadline {
            if !pid_is_running(pid) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        !pid_is_running(pid)
    }

    #[cfg(not(unix))]
    fn wait_pid_exited(_pid: u32, _timeout: Duration) -> bool {
        true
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
            launcher: None,
            containment: None,
            spawner: None,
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
    fn runtime_does_not_inherit_the_host_environment() {
        // A sentinel secret proves the host drops its own environment; the
        // allowed keys are only what the OS loader or Node itself synthesizes.
        let sentinel = "FLICKDASH_TEST_HOST_ENV_SENTINEL";
        std::env::set_var(sentinel, "must-not-leak");
        const ENV_RUNTIME: &str = r#"
const readline = require("readline");
const lines = readline.createInterface({ input: process.stdin });
const send = (message) => process.stdout.write(JSON.stringify(message) + "\n");
lines.on("line", (line) => {
  const message = JSON.parse(line);
  if (message.type === "boot") {
    send({ type: "ready", nodeVersion: "test" });
    send({
      type: "log",
      level: "info",
      message: `env:${Object.keys(process.env).sort().join(",")}`,
    });
  } else if (message.type === "start") {
    send({ type: "finished", sessionId: message.sessionId });
  }
});
"#;
        let Some(node) = node_path() else {
            eprintln!("node not available, skipping");
            return;
        };
        let directory = crate::fixture_dir();
        let runtime = directory.path().join("env-runtime.cjs");
        std::fs::write(&runtime, ENV_RUNTIME).expect("write runtime");
        let host = PluginHost::new(HostConfig {
            node_path: node,
            runtime_path: runtime,
            session_timeout: Duration::from_secs(30),
            boot: BootConfig::default(),
            launcher: None,
            containment: None,
            spawner: None,
        });
        let collected: Collected = Arc::new(Mutex::new(Vec::new()));
        let sink_target = Arc::clone(&collected);
        host.set_sink(Arc::new(move |message| {
            if let Ok(mut messages) = sink_target.lock() {
                messages.push(message);
            }
        }));
        host.start_session(
            "env",
            "/plugins/env/run.js",
            PluginMode::NoView,
            Value::Null,
        )
        .expect("session");
        let log = wait_for(&collected, |message| {
            matches!(message, RuntimeMessage::Log { message, .. } if message.starts_with("env:"))
        })
        .expect("environment log");
        let RuntimeMessage::Log { message, .. } = log else {
            unreachable!();
        };
        let keys: Vec<&str> = message
            .trim_start_matches("env:")
            .split(',')
            .filter(|key| !key.is_empty())
            .collect();
        assert!(
            !keys.contains(&sentinel),
            "host environment leaked into the runtime: {keys:?}"
        );
        if cfg!(target_os = "windows") {
            assert!(keys
                .iter()
                .all(|key| matches!(*key, "SystemRoot" | "WINDIR")));
        } else if cfg!(target_os = "macos") {
            // Node asks CoreFoundation for the user text encoding on startup.
            assert!(keys
                .iter()
                .all(|key| matches!(*key, "__CF_USER_TEXT_ENCODING")));
        } else {
            assert!(keys.is_empty(), "unexpected inherited environment: {keys:?}");
        }
        host.shutdown();
        std::env::remove_var(sentinel);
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
            launcher: None,
            containment: None,
            spawner: None,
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

    #[test]
    fn stale_generation_events_and_exit_do_not_pollute_new_session() {
        let host = PluginHost::new(HostConfig {
            node_path: PathBuf::from("node"),
            runtime_path: PathBuf::from("runtime.cjs"),
            session_timeout: Duration::from_secs(30),
            boot: BootConfig::default(),
            launcher: None,
            containment: None,
            spawner: None,
        });
        let collected: Collected = Arc::new(Mutex::new(Vec::new()));
        let sink_target = Arc::clone(&collected);
        host.set_sink(Arc::new(move |message| {
            if let Ok(mut messages) = sink_target.lock() {
                messages.push(message);
            }
        }));

        host.inner.generation.store(2, Ordering::SeqCst);
        if let Ok(mut sessions) = host.inner.sessions.lock() {
            sessions.insert(
                "s2".into(),
                Session {
                    deadline: Instant::now() - Duration::from_secs(1),
                    extension: "current".into(),
                    entry: "/plugins/current/run.js".into(),
                    generation: 2,
                    stopping: false,
                },
            );
        }

        host.inner.handle_message(
            1,
            RuntimeMessage::Ready {
                node_version: "stale".into(),
            },
        );
        host.inner.handle_message(
            1,
            RuntimeMessage::Log {
                level: "info".into(),
                message: "stale".into(),
            },
        );
        host.inner.handle_message(
            1,
            RuntimeMessage::Finished {
                session_id: "s2".into(),
            },
        );
        host.inner.handle_message(
            1,
            RuntimeMessage::Failed {
                session_id: "s2".into(),
                message: "stale crash".into(),
            },
        );
        host.inner.process_exited(1);
        host.inner.reclaim_timed_out(1);

        assert!(host.has_session("s2"));
        assert_eq!(host.inner.current_generation(), 2);
        assert!(collected.lock().expect("collected").is_empty());
        host.shutdown();
    }

    #[test]
    fn mismatched_and_out_of_order_session_messages_are_ignored() {
        let Some((host, receiver, collected, _directory)) =
            host_with_script(RECOVERY_RUNTIME, Duration::from_secs(10))
        else {
            eprintln!("node not available, skipping");
            return;
        };

        let session = host
            .start_session(
                "mismatch",
                "/plugins/mismatch/mismatch.js",
                PluginMode::View,
                Value::Null,
            )
            .expect("session");
        let render = recv_until(
            &receiver,
            Duration::from_secs(5),
            |message| matches!(message, RuntimeMessage::Render { session_id, .. } if session_id == &session),
        );
        assert!(render.is_some());
        assert!(host.has_session(&session));

        let current_generation = host.inner.current_generation();
        host.inner.handle_message(
            current_generation,
            RuntimeMessage::Finished {
                session_id: session.clone(),
            },
        );
        assert!(!host.has_session(&session));
        host.inner.handle_message(
            current_generation,
            RuntimeMessage::Finished {
                session_id: session.clone(),
            },
        );
        host.inner.handle_message(
            current_generation,
            RuntimeMessage::Failed {
                session_id: session.clone(),
                message: "duplicate".into(),
            },
        );
        host.inner.handle_message(
            current_generation,
            RuntimeMessage::Render {
                session_id: session.clone(),
                tree: tree::RenderTree {
                    children: Vec::new(),
                },
            },
        );

        let messages = collected.lock().expect("collected").clone();
        assert!(!messages.iter().any(|message| matches!(
            message,
            RuntimeMessage::Finished { session_id }
                | RuntimeMessage::Failed { session_id, .. }
                | RuntimeMessage::Render { session_id, .. }
                if session_id == "wrong-session"
        )));
        let finished_count = messages
            .iter()
            .filter(|message| matches!(message, RuntimeMessage::Finished { session_id } if session_id == &session))
            .count();
        assert_eq!(finished_count, 1);
        let duplicate_failed = messages.iter().any(|message| {
            matches!(message, RuntimeMessage::Failed { session_id, message } if session_id == &session && message == "duplicate")
        });
        assert!(!duplicate_failed);

        host.shutdown();
    }

    #[test]
    fn crashed_runtime_auto_restarts_and_runs_next_session() {
        let Some((host, receiver, _collected, _directory)) =
            host_with_script(RECOVERY_RUNTIME, Duration::from_secs(10))
        else {
            eprintln!("node not available, skipping");
            return;
        };

        let first_session = host
            .start_session(
                "crash",
                "/plugins/crash/crash.js",
                PluginMode::View,
                Value::Null,
            )
            .expect("first session");
        let first_pid = recv_until(&receiver, Duration::from_secs(5), |message| {
            parse_pid(message).is_some()
        })
        .and_then(|message| parse_pid(&message))
        .expect("first pid");
        let failed = recv_until(&receiver, Duration::from_secs(5), |message| {
            matches!(message, RuntimeMessage::Failed { session_id, .. } if session_id == &first_session)
        })
        .expect("crash failure");
        assert!(
            matches!(failed, RuntimeMessage::Failed { message, .. } if message.contains("exited"))
        );
        assert!(!host.has_session(&first_session));
        assert!(wait_pid_exited(first_pid, Duration::from_secs(5)));

        let second_session = host
            .start_session(
                "recovered",
                "/plugins/recovered/ok.js",
                PluginMode::View,
                Value::Null,
            )
            .expect("second session");
        let second_pid = recv_until(&receiver, Duration::from_secs(5), |message| {
            parse_pid(message).is_some_and(|pid| pid != first_pid)
        })
        .and_then(|message| parse_pid(&message))
        .expect("second pid");
        assert_ne!(first_pid, second_pid);
        let render = recv_until(
            &receiver,
            Duration::from_secs(5),
            |message| matches!(message, RuntimeMessage::Render { session_id, .. } if session_id == &second_session),
        );
        assert!(render.is_some());

        host.stop_session(&second_session).expect("stop second");
        let finished = recv_until(
            &receiver,
            Duration::from_secs(5),
            |message| matches!(message, RuntimeMessage::Finished { session_id } if session_id == &second_session),
        );
        assert!(finished.is_some());

        host.shutdown();
        assert!(!host.is_running());
        assert!(wait_pid_exited(second_pid, Duration::from_secs(5)));
    }

    #[test]
    fn eof_runtime_auto_restarts_and_runs_next_session() {
        let Some((host, receiver, _collected, _directory)) =
            host_with_script(RECOVERY_RUNTIME, Duration::from_secs(10))
        else {
            eprintln!("node not available, skipping");
            return;
        };

        let first_session = host
            .start_session("eof", "/plugins/eof/eof.js", PluginMode::View, Value::Null)
            .expect("first session");
        let first_pid = recv_until(&receiver, Duration::from_secs(5), |message| {
            parse_pid(message).is_some()
        })
        .and_then(|message| parse_pid(&message))
        .expect("first pid");
        let failed = recv_until(
            &receiver,
            Duration::from_secs(5),
            |message| matches!(message, RuntimeMessage::Failed { session_id, .. } if session_id == &first_session),
        );
        assert!(failed.is_some());
        assert!(wait_pid_exited(first_pid, Duration::from_secs(5)));

        let second_session = host
            .start_session("ok", "/plugins/ok/ok.js", PluginMode::View, Value::Null)
            .expect("second session");
        let second_pid = recv_until(&receiver, Duration::from_secs(5), |message| {
            parse_pid(message).is_some_and(|pid| pid != first_pid)
        })
        .and_then(|message| parse_pid(&message))
        .expect("second pid");
        let render = recv_until(
            &receiver,
            Duration::from_secs(5),
            |message| matches!(message, RuntimeMessage::Render { session_id, .. } if session_id == &second_session),
        );
        assert!(render.is_some());

        host.shutdown();
        assert!(wait_pid_exited(second_pid, Duration::from_secs(5)));
    }

    #[test]
    fn timed_out_runtime_is_reclaimed_and_next_session_succeeds() {
        let Some((host, receiver, _collected, _directory)) =
            host_with_script(RECOVERY_RUNTIME, Duration::from_millis(400))
        else {
            eprintln!("node not available, skipping");
            return;
        };

        let first_session = host
            .start_session(
                "hang",
                "/plugins/hang/hang.js",
                PluginMode::View,
                Value::Null,
            )
            .expect("first session");
        let first_pid = recv_until(&receiver, Duration::from_secs(5), |message| {
            parse_pid(message).is_some()
        })
        .and_then(|message| parse_pid(&message))
        .expect("first pid");
        let failed = recv_until(&receiver, Duration::from_secs(5), |message| {
            matches!(message, RuntimeMessage::Failed { session_id, .. } if session_id == &first_session)
        })
        .expect("timeout failure");
        assert!(
            matches!(failed, RuntimeMessage::Failed { message, .. } if message.contains("timed out"))
        );
        assert!(!host.has_session(&first_session));
        assert!(!host.is_running());
        assert!(wait_pid_exited(first_pid, Duration::from_secs(5)));

        let second_session = host
            .start_session(
                "recovered",
                "/plugins/recovered/ok.js",
                PluginMode::View,
                Value::Null,
            )
            .expect("second session");
        let second_pid = recv_until(&receiver, Duration::from_secs(5), |message| {
            parse_pid(message).is_some_and(|pid| pid != first_pid)
        })
        .and_then(|message| parse_pid(&message))
        .expect("second pid");
        let render = recv_until(
            &receiver,
            Duration::from_secs(5),
            |message| matches!(message, RuntimeMessage::Render { session_id, .. } if session_id == &second_session),
        );
        assert!(render.is_some());

        host.shutdown();
        assert!(!host.is_running());
        assert!(wait_pid_exited(second_pid, Duration::from_secs(5)));
    }

    #[test]
    fn shutdown_reaps_child_and_bumps_generation() {
        let Some((host, receiver, collected, _directory)) =
            host_with_script(RECOVERY_RUNTIME, Duration::from_secs(10))
        else {
            eprintln!("node not available, skipping");
            return;
        };

        let session = host
            .start_session("live", "/plugins/live/ok.js", PluginMode::View, Value::Null)
            .expect("session");
        let pid = recv_until(&receiver, Duration::from_secs(5), |message| {
            parse_pid(message).is_some()
        })
        .and_then(|message| parse_pid(&message))
        .expect("pid");
        let generation_before = host.inner.current_generation();

        host.shutdown();

        assert!(host.inner.current_generation() > generation_before);
        assert!(!host.is_running());
        assert!(!host.has_session(&session));
        assert!(wait_pid_exited(pid, Duration::from_secs(5)));

        let count_after_shutdown = collected.lock().expect("collected").len();
        host.inner.handle_message(
            generation_before,
            RuntimeMessage::Ready {
                node_version: "after-shutdown".into(),
            },
        );
        assert_eq!(
            collected.lock().expect("collected").len(),
            count_after_shutdown
        );
    }

    static CONTAINED_SPAWNS: AtomicUsize = AtomicUsize::new(0);
    static RELEASED_CONTAINMENTS: AtomicUsize = AtomicUsize::new(0);

    struct ReleaseCounter;

    impl Drop for ReleaseCounter {
        fn drop(&mut self) {
            RELEASED_CONTAINMENTS.fetch_add(1, Ordering::SeqCst);
        }
    }

    fn counting_containment(_child: &Child) -> Result<Box<dyn Any + Send>, String> {
        CONTAINED_SPAWNS.fetch_add(1, Ordering::SeqCst);
        Ok(Box::new(ReleaseCounter))
    }

    fn refusing_containment(_child: &Child) -> Result<Box<dyn Any + Send>, String> {
        Err("synthetic denial".into())
    }

    fn containment_host(
        node: PathBuf,
        runtime: PathBuf,
        containment: RuntimeContainment,
    ) -> PluginHost {
        PluginHost::new(HostConfig {
            node_path: node,
            runtime_path: runtime,
            session_timeout: Duration::from_secs(30),
            boot: BootConfig::default(),
            launcher: None,
            containment: Some(containment),
            spawner: None,
        })
    }

    #[test]
    fn spawned_runtime_is_contained_and_the_guard_ends_with_the_process() {
        let Some(node) = node_path() else {
            return;
        };
        let directory = crate::fixture_dir();
        let runtime = directory.path().join("runtime.cjs");
        std::fs::write(&runtime, FAKE_RUNTIME).expect("write runtime");
        let before = CONTAINED_SPAWNS.load(Ordering::SeqCst);
        let host = containment_host(node, runtime, counting_containment);
        host.inner.ensure_process().expect("spawn");
        assert_eq!(CONTAINED_SPAWNS.load(Ordering::SeqCst), before + 1);
        let released = RELEASED_CONTAINMENTS.load(Ordering::SeqCst);
        host.shutdown();
        assert_eq!(RELEASED_CONTAINMENTS.load(Ordering::SeqCst), released + 1);
    }

    #[test]
    fn a_refused_containment_aborts_the_spawn_with_a_stable_code() {
        let Some(node) = node_path() else {
            return;
        };
        let directory = crate::fixture_dir();
        let runtime = directory.path().join("runtime.cjs");
        std::fs::write(&runtime, FAKE_RUNTIME).expect("write runtime");
        let host = containment_host(node, runtime, refusing_containment);
        let error = host
            .inner
            .ensure_process()
            .expect_err("must refuse to run uncontained");
        assert_eq!(
            error.to_string(),
            "error.plugin.sandbox_unavailable: synthetic denial"
        );
        assert!(!host.is_running());
    }

    fn refusing_spawner(_launcher: &RuntimeLauncher) -> Result<Box<dyn RuntimeChild>, String> {
        Err("synthetic appcontainer denial".into())
    }

    #[test]
    fn a_refused_platform_spawner_aborts_with_a_stable_code() {
        let host = PluginHost::new(HostConfig {
            node_path: PathBuf::from("node"),
            runtime_path: PathBuf::from("runtime.cjs"),
            session_timeout: Duration::from_secs(30),
            boot: BootConfig::default(),
            launcher: Some(RuntimeLauncher {
                program: PathBuf::from("node"),
                args: Vec::new(),
                read_roots: Vec::new(),
                #[cfg(windows)]
                local_app_data: PathBuf::from("."),
            }),
            containment: None,
            spawner: Some(refusing_spawner),
        });
        let error = host
            .inner
            .ensure_process()
            .expect_err("must refuse an unavailable sandbox");
        assert_eq!(
            error.to_string(),
            "error.plugin.sandbox_unavailable: synthetic appcontainer denial"
        );
        assert!(!host.is_running());
    }
}
