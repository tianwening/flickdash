use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use flickdash_core::model::{CommandKind, CommandPayload, PluginMode};
use flickdash_core::protocol::RuntimeMessage;
use flickdash_core::tree::{self, RenderNode};
use serde_json::json;
use tauri::{AppHandle, Manager};
use tauri_plugin_clipboard_manager::ClipboardExt;

use crate::plugin;
use crate::state::{self, now_seconds, AppState};

const WAIT: Duration = Duration::from_secs(10);

pub fn run(app: AppHandle) {
    std::thread::spawn(move || {
        let outcome = execute(&app);
        match outcome {
            Ok(report) => {
                println!("SELFTEST OK\n{report}");
                app.state::<AppState>().plugin_host.shutdown();
                app.state::<AppState>()
                    .quitting
                    .store(true, Ordering::Relaxed);
                app.exit(0);
            }
            Err(error) => {
                eprintln!("SELFTEST FAILED: {error}");
                app.state::<AppState>().plugin_host.shutdown();
                app.state::<AppState>()
                    .quitting
                    .store(true, Ordering::Relaxed);
                app.exit(1);
            }
        }
    });
}

fn wait_for(
    receiver: &Receiver<RuntimeMessage>,
    seen: &mut Vec<RuntimeMessage>,
    predicate: impl Fn(&RuntimeMessage) -> bool,
    label: &str,
) -> Result<RuntimeMessage, String> {
    if let Some(found) = seen.iter().find(|message| predicate(message)) {
        return Ok(found.clone());
    }
    let deadline = Instant::now() + WAIT;
    while Instant::now() < deadline {
        match receiver.recv_timeout(Duration::from_millis(200)) {
            Ok(message) => {
                let matched = predicate(&message);
                seen.push(message.clone());
                if matched {
                    return Ok(message);
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                return Err(format!("runtime channel closed while waiting for {label}"));
            }
        }
    }
    Err(format!("timed out waiting for {label}"))
}

fn find_action_handle(node: &RenderNode, title: &str) -> Option<String> {
    if node.kind == "Action" {
        let matches_title = node
            .props
            .get("title")
            .and_then(|value| value.as_str())
            .map(|value| value == title)
            .unwrap_or(false);
        if matches_title {
            if let Some(handle) = node
                .props
                .get("onAction")
                .and_then(|value| value.get("$fn"))
                .and_then(|value| value.as_str())
            {
                return Some(handle.to_string());
            }
        }
    }
    for value in node.props.values() {
        if let Some(child) = value.as_object() {
            if child.contains_key("type") && child.contains_key("children") {
                if let Ok(child_node) = serde_json::from_value::<RenderNode>(value.clone()) {
                    if let Some(handle) = find_action_handle(&child_node, title) {
                        return Some(handle);
                    }
                }
            }
        }
    }
    for child in &node.children {
        if let Some(handle) = find_action_handle(child, title) {
            return Some(handle);
        }
    }
    None
}

fn plugin_entry(app: &AppHandle, command_id: &str) -> Result<(String, PluginMode), String> {
    let state = app.state::<AppState>();
    let index = state
        .index
        .read()
        .map_err(|_| "index is poisoned".to_string())?;
    let command = index
        .find(command_id)
        .ok_or_else(|| format!("command not indexed: {command_id}"))?;
    match &command.payload {
        CommandPayload::Plugin { entry, mode, .. } => Ok((entry.clone(), *mode)),
        _ => Err(format!("command is not a plugin: {command_id}")),
    }
}

fn execute(app: &AppHandle) -> Result<String, String> {
    let state = app.state::<AppState>();
    let mut report = Vec::new();
    let mut seen: Vec<RuntimeMessage> = Vec::new();

    let total = state::rebuild_index(app)?;
    let (plugin_commands, app_commands) = {
        let index = state
            .index
            .read()
            .map_err(|_| "index is poisoned".to_string())?;
        let plugins = index
            .commands()
            .iter()
            .filter(|command| command.kind == CommandKind::Plugin)
            .count();
        (plugins, index.len() - plugins)
    };
    report.push(format!(
        "index: {total} commands ({app_commands} apps, {plugin_commands} plugin commands)"
    ));
    if plugin_commands == 0 {
        return Err("no plugin commands were indexed".into());
    }

    let search_report = {
        let index = state
            .index
            .read()
            .map_err(|_| "index is poisoned".to_string())?;
        let usage = state
            .usage
            .read()
            .map_err(|_| "usage is poisoned".to_string())?;
        let started = Instant::now();
        let sensitivity = state
            .sensitivity
            .read()
            .map_err(|_| "sensitivity is poisoned".to_string())?
            .to_owned();
        let results = index.search("greet", sensitivity, &usage, now_seconds(), 10);
        let elapsed = started.elapsed();
        let titles: Vec<String> = results
            .iter()
            .take(5)
            .map(|item| format!("{} [{}]", item.command.title, item.command.id))
            .collect();
        report.push(format!(
            "search 'greet': {} results in {:?} -> {}",
            results.len(),
            elapsed,
            titles.join(" | ")
        ));
        results
            .iter()
            .any(|item| item.command.id == "plugin:hello-world/greet")
            .then_some(())
            .ok_or_else(|| "plugin command missing from search results".to_string())?;
        elapsed
    };
    report.push(format!("first search took {search_report:?}"));

    let (sender, receiver) = mpsc::channel();
    let recorder_app = app.clone();
    state.plugin_host.set_sink(Arc::new(move |message| {
        let _ = sender.send(message.clone());
        plugin::handle_message(&recorder_app, message);
    }));

    let simulate_clipboard = state.simulated_clipboard;
    let previous_clipboard = if simulate_clipboard {
        None
    } else {
        app.clipboard().read_text().ok()
    };

    let (greet_entry, greet_mode) = plugin_entry(app, "plugin:hello-world/greet")?;
    if greet_mode != PluginMode::View {
        return Err("greet command should be a view command".into());
    }
    let session = state
        .plugin_host
        .start_session(
            "hello-world",
            &greet_entry,
            PluginMode::View,
            json!({ "launchType": "userInitiated", "arguments": {} }),
        )
        .map_err(|error| error.to_string())?;
    report.push(format!("view session started: {session}"));

    let render = wait_for(
        &receiver,
        &mut seen,
        |message| matches!(message, RuntimeMessage::Render { .. }),
        "render tree",
    )?;
    let tree = match render {
        RuntimeMessage::Render { tree, .. } => tree,
        other => return Err(format!("unexpected message: {other:?}")),
    };
    tree::validate(&tree).map_err(|error| error.to_string())?;
    let kinds: Vec<String> = tree
        .children
        .iter()
        .flat_map(|node| node.children.iter())
        .map(|node| node.kind.clone())
        .collect();
    report.push(format!("render tree validated, top-level children: {kinds:?}"));

    let handle = find_action_handle(&tree.children[0], "Copy Greeting")
        .ok_or("copy action handle not found in render tree")?;
    report.push(format!("dispatching handler {handle}"));
    state
        .plugin_host
        .dispatch(&session, &handle, Vec::new())
        .map_err(|error| error.to_string())?;

    let host_call = wait_for(
        &receiver,
        &mut seen,
        |message| {
            matches!(
                message,
                RuntimeMessage::HostCall { api, method, .. } if api == "Clipboard" && method == "copy"
            )
        },
        "clipboard host call",
    )?;
    match host_call {
        RuntimeMessage::HostCall { api, method, .. } => {
            report.push(format!("host call observed: {api}.{method}"));
        }
        other => return Err(format!("unexpected message: {other:?}")),
    }

    let clipboard = crate::commands::read_clipboard(app, &state)
        .map_err(|error| format!("{error}; observed messages: {seen:?}"))?;
    if !clipboard.starts_with("Hello from Flickdash") {
        return Err(format!("unexpected clipboard content: {clipboard}"));
    }
    report.push(format!("clipboard updated by plugin: {clipboard:?}"));

    wait_for(
        &receiver,
        &mut seen,
        |message| {
            matches!(
                message,
                RuntimeMessage::HostCall { api, method, .. } if api == "System" && method == "showToast"
            )
        },
        "toast after copy",
    )?;
    report.push("toast host call observed after copy".into());

    state
        .plugin_host
        .stop_session(&session)
        .map_err(|error| error.to_string())?;

    let (count_entry, count_mode) = plugin_entry(app, "plugin:hello-world/count")?;
    if count_mode != PluginMode::NoView {
        return Err("count command should be a no-view command".into());
    }
    let second = state
        .plugin_host
        .start_session(
            "hello-world",
            &count_entry,
            PluginMode::NoView,
            json!({ "launchType": "userInitiated", "arguments": {} }),
        )
        .map_err(|error| error.to_string())?;
    wait_for(
        &receiver,
        &mut seen,
        |message| matches!(message, RuntimeMessage::Finished { .. }),
        "no-view completion",
    )?;
    report.push(format!("no-view session {second} finished"));

    let stored = state
        .plugin_storage
        .get("hello-world", "greet-count")
        .map_err(|error| error.to_string())?;
    report.push(format!("plugin storage greet-count = {stored:?}"));

    if !simulate_clipboard {
        if let Some(previous) = previous_clipboard {
        let _ = app.clipboard().write_text(previous);
        }
    }

    state.plugin_host.shutdown();
    report.push("plugin runtime shut down".into());
    Ok(report.join("\n"))
}
