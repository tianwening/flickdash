//! The launcher side of the global color picker.
//!
//! Capture, input and rendering live in a helper process. The launcher starts
//! that process, validates its versioned messages, writes the clipboard and
//! acknowledges the result. No pixel or native window handle crosses the
//! process boundary.

use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use flickdash_core::color_picker::{format_color, ColorFormat, RecentColors, Rgb8};
use tauri::{AppHandle, Emitter, Manager};

use crate::color_picker_protocol::{
    parse_rgb, HelperEvent, HostMessage, StartConfig, CLIPBOARD_FAILED_CODE, HELPER_FAILED_CODE,
    PROTOCOL_VERSION,
};

pub(crate) const HELPER_ARG: &str = "--flickdash-color-picker-helper";
const FORMAT_SETTING: &str = "color_picker.format";
const RECENT_SETTING: &str = "color_picker.recent";
const LOCALE_SETTING: &str = "appearance.locale";
const HELPER_TIMEOUT: Duration = Duration::from_secs(480);

static ACTIVE: AtomicBool = AtomicBool::new(false);
static ACTIVE_HELPER: AtomicU32 = AtomicU32::new(0);
static SHUTTING_DOWN: AtomicBool = AtomicBool::new(false);

struct ActiveGuard;

impl Drop for ActiveGuard {
    fn drop(&mut self) {
        ACTIVE.store(false, Ordering::SeqCst);
        ACTIVE_HELPER.store(0, Ordering::SeqCst);
    }
}

/// Starts the isolated picker once. The panel hides immediately; failures
/// after spawn arrive as a stable notice from the monitor thread.
pub fn start(app: AppHandle) -> Result<(), String> {
    if ACTIVE.swap(true, Ordering::SeqCst) {
        return Ok(());
    }
    SHUTTING_DOWN.store(false, Ordering::SeqCst);
    let config = start_config(&app);
    let (mut child, mut stdin) = match spawn_helper() {
        Ok(process) => process,
        Err(error) => {
            ACTIVE.store(false, Ordering::SeqCst);
            eprintln!("flickdash: color picker helper could not start: {error}");
            return Err(HELPER_FAILED_CODE.to_string());
        }
    };
    ACTIVE_HELPER.store(child.id(), Ordering::SeqCst);
    eprintln!("flickdash: color picker helper started pid={}", child.id());
    flickdash_platform::screen_overlay::allow_helper_foreground(child.id());
    crate::hide_window(&app, true, true);
    if send_message(&mut stdin, &HostMessage::Start(Box::new(config))).is_err() {
        let _ = child.kill();
        let _ = child.wait();
        ACTIVE_HELPER.store(0, Ordering::SeqCst);
        ACTIVE.store(false, Ordering::SeqCst);
        crate::show_window(&app);
        return Err(HELPER_FAILED_CODE.to_string());
    }
    std::thread::spawn(move || monitor(app, &mut child, &mut stdin));
    Ok(())
}

/// Stops a helper that is still running when the launcher exits.
pub fn shutdown() {
    SHUTTING_DOWN.store(true, Ordering::SeqCst);
    let pid = ACTIVE_HELPER.swap(0, Ordering::SeqCst);
    if pid != 0 {
        let _ = flickdash_platform::processes::kill_process(pid, true);
    }
}

fn start_config(app: &AppHandle) -> StartConfig {
    let mut format = ColorFormat::Hex;
    let mut locale = "system".to_string();
    let mut recent = RecentColors::default();
    if let Some(state) = app.try_state::<crate::state::AppState>() {
        if let Ok(store) = state.store.lock() {
            if let Ok(Some(value)) = store.get_setting(FORMAT_SETTING) {
                format = ColorFormat::parse(&value).unwrap_or(ColorFormat::Hex);
            }
            if let Ok(Some(value)) = store.get_setting(RECENT_SETTING) {
                recent = RecentColors::parse(&value);
            }
            if let Ok(Some(value)) = store.get_setting(LOCALE_SETTING) {
                if !value.trim().is_empty() {
                    locale = value;
                }
            }
        }
    }
    StartConfig {
        version: PROTOCOL_VERSION,
        format: format.key().to_string(),
        recent: recent.colors().iter().map(|color| color.to_hex()).collect(),
        strings: crate::native_strings::localized(&locale),
    }
}

fn spawn_helper() -> std::io::Result<(Child, ChildStdin)> {
    let executable = std::env::current_exe()?;
    let mut child = Command::new(executable)
        .arg(HELPER_ARG)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()?;
    let Some(stdin) = child.stdin.take() else {
        let _ = child.kill();
        return Err(std::io::Error::other("helper stdin was not piped"));
    };
    Ok((child, stdin))
}

fn send_message(stdin: &mut ChildStdin, message: &HostMessage) -> std::io::Result<()> {
    let line = serde_json::to_vec(message).map_err(std::io::Error::other)?;
    stdin.write_all(&line)?;
    stdin.write_all(b"\n")?;
    stdin.flush()
}

fn read_helper_lines(
    stdout: Option<ChildStdout>,
) -> mpsc::Receiver<Result<String, std::io::Error>> {
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || {
        let Some(stdout) = stdout else {
            let _ = sender.send(Err(std::io::Error::other("helper stdout was not piped")));
            return;
        };
        let mut reader = BufReader::new(stdout);
        loop {
            let mut line = String::new();
            match reader.read_line(&mut line) {
                Ok(0) => break,
                Ok(_) => {
                    if sender.send(Ok(line)).is_err() {
                        break;
                    }
                }
                Err(error) => {
                    let _ = sender.send(Err(error));
                    break;
                }
            }
        }
    });
    receiver
}

fn monitor(app: AppHandle, child: &mut Child, stdin: &mut ChildStdin) {
    let _active = ActiveGuard;
    let receiver = read_helper_lines(child.stdout.take());
    let deadline = Instant::now() + HELPER_TIMEOUT;
    let mut error: Option<String> = None;
    let mut committed = false;
    let mut kill_helper = false;

    loop {
        let Some(remaining) = deadline.checked_duration_since(Instant::now()) else {
            eprintln!("flickdash: color picker helper timed out");
            error = Some(HELPER_FAILED_CODE.to_string());
            let _ = child.kill();
            break;
        };
        match receiver.recv_timeout(remaining) {
            Ok(Ok(line)) => match HelperEvent::parse(line.trim()) {
                Ok(HelperEvent::Format { format }) => {
                    if let Some(format) = ColorFormat::parse(&format) {
                        save_format(&app, format);
                    }
                }
                Ok(HelperEvent::Commit { format, rgb }) => {
                    let Some(format) = ColorFormat::parse(&format) else {
                        error = Some(HELPER_FAILED_CODE.to_string());
                        kill_helper = true;
                        break;
                    };
                    let Some(rgb) = parse_rgb(&rgb) else {
                        error = Some(HELPER_FAILED_CODE.to_string());
                        kill_helper = true;
                        break;
                    };
                    let text = format_color(rgb, format);
                    let written = app
                        .try_state::<crate::state::AppState>()
                        .is_some_and(|state| {
                            crate::commands::write_clipboard(&app, &state, text).is_ok()
                        });
                    if send_message(stdin, &HostMessage::Ack { ok: written }).is_err() {
                        error = Some(HELPER_FAILED_CODE.to_string());
                        kill_helper = true;
                        break;
                    }
                    if !written {
                        error = Some(CLIPBOARD_FAILED_CODE.to_string());
                    } else {
                        save_recent(&app, rgb);
                        committed = true;
                    }
                }
                Ok(HelperEvent::Cancelled) => {}
                Ok(HelperEvent::Error { code }) => {
                    error = Some(if crate::color_picker_protocol::known_error_code(&code) {
                        code
                    } else {
                        HELPER_FAILED_CODE.to_string()
                    });
                    kill_helper = true;
                    break;
                }
                Err(_) => {
                    error = Some(HELPER_FAILED_CODE.to_string());
                    kill_helper = true;
                    break;
                }
            },
            Ok(Err(read_error)) => {
                eprintln!("flickdash: color picker helper output failed: {read_error}");
                error = Some(HELPER_FAILED_CODE.to_string());
                kill_helper = true;
                break;
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                eprintln!("flickdash: color picker helper timed out");
                error = Some(HELPER_FAILED_CODE.to_string());
                let _ = child.kill();
                break;
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }

    if kill_helper {
        let _ = child.kill();
    }
    let status = child.wait();
    ACTIVE_HELPER.store(0, Ordering::SeqCst);
    match &status {
        Ok(status) => {
            if !status.success() {
                eprintln!("flickdash: color picker helper exited with {status}");
            }
            error = exit_error(error, status);
        }
        Err(wait_error) => {
            eprintln!("flickdash: color picker helper wait failed: {wait_error}");
            if error.is_none() {
                error = Some(HELPER_FAILED_CODE.to_string());
            }
        }
    }
    if SHUTTING_DOWN.load(Ordering::SeqCst) {
        return;
    }
    if let Some(code) = error {
        report_failure(&app, &code);
    } else if committed {
        eprintln!("flickdash: color picker copied a color");
    } else {
        eprintln!("flickdash: color picker stopped");
    }
}

fn exit_error(existing: Option<String>, status: &ExitStatus) -> Option<String> {
    existing.or_else(|| (!status.success()).then(|| HELPER_FAILED_CODE.to_string()))
}

fn save_format(app: &AppHandle, format: ColorFormat) {
    let Some(state) = app.try_state::<crate::state::AppState>() else {
        return;
    };
    if let Ok(store) = state.store.lock() {
        if let Err(error) = store.set_setting(FORMAT_SETTING, format.key()) {
            eprintln!("flickdash: color picker preference was not saved: {error}");
        }
    };
}

fn save_recent(app: &AppHandle, color: Rgb8) {
    let Some(state) = app.try_state::<crate::state::AppState>() else {
        return;
    };
    let Ok(store) = state.store.lock() else {
        return;
    };
    let mut recent = store
        .get_setting(RECENT_SETTING)
        .ok()
        .flatten()
        .map(|value| RecentColors::parse(&value))
        .unwrap_or_default();
    recent.record(color);
    if let Err(error) = store.set_setting(RECENT_SETTING, &recent.encode()) {
        eprintln!("flickdash: color picker recent colors were not saved: {error}");
    }
}

fn report_failure(app: &AppHandle, code: &str) {
    eprintln!("flickdash: color picker failed: {code}");
    let handle = app.clone();
    let code = code.to_string();
    let _ = app.run_on_main_thread(move || {
        crate::show_window(&handle);
        let _ = handle.emit(
            "launcher://notice",
            crate::Notice {
                code,
                detail: String::new(),
            },
        );
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn helper_messages_never_have_known_invalid_values() {
        let valid = HelperEvent::Format {
            format: "rgb".to_string(),
        };
        let line = serde_json::to_string(&valid).unwrap();
        assert_eq!(HelperEvent::parse(&line), Ok(valid));
        assert!(
            HelperEvent::parse(r##"{"type":"commit","format":"bad","rgb":"#000000"}"##).is_err()
        );
        assert!(HelperEvent::parse(r#"{"type":"error","code":"bad"}"#).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn a_crashing_helper_becomes_a_stable_error_without_taking_the_parent_down() {
        let mut child = Command::new("/bin/sh")
            .arg("-c")
            .arg("kill -BUS $$")
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("the test shell starts");
        let lines = read_helper_lines(child.stdout.take());
        let status = child.wait().expect("the test child is reaped");
        assert!(lines.try_recv().is_err());
        assert_eq!(
            exit_error(None, &status),
            Some(HELPER_FAILED_CODE.to_string())
        );
    }
}
