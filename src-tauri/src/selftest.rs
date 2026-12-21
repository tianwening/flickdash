use std::sync::atomic::Ordering;
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::tools::{self, ClipAction, Tools};
use flickdash_core::model::{CommandKind, CommandPayload, PluginMode};
use flickdash_core::protocol::RuntimeMessage;
use flickdash_core::tree::{self, RenderNode};
use serde_json::json;
use tauri::{AppHandle, Manager};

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

    if !state.simulated_clipboard
        || std::env::var_os("FLICKDASH_DATA_DIR")
            .unwrap_or_default()
            .is_empty()
    {
        return Err("isolated data and memory clipboard required".into());
    }
    let source = std::env::var("FLICKDASH_SELFTEST_INSTALL").ok();
    if let Some(path) = &source {
        let keyword = ";fixture";
        tools::snippet_save(
            app.state(),
            None,
            "Fixture".into(),
            keyword.into(),
            "字{cursor}{date}".into(),
        )?;
        let expanded = tools::snippet_expand(
            app.state(),
            keyword.into(),
            "2026-12-21".into(),
            String::new(),
            true,
        )?;
        let clips = tools::clip_history(app.state(), app.state::<Tools>(), ClipAction::Capture)?;
        if expanded.cursor != Some(1)
            || clips.first().and_then(|entry| entry.text.as_deref()) != Some("字2026-12-21")
        {
            return Err("memory clip expansion failed".into());
        }
        let row = tools::snippet_list(app.state())?
            .into_iter()
            .find(|row| row.keyword == keyword)
            .ok_or("missing snippet")?;
        tools::snippet_remove(app.state(), row.id)?;
        tools::clip_history(app.state(), app.state(), ClipAction::Clear)?;
        report.push("snippet expansion, cursor and memory history verified".into());
        let installed = plugin::install_local(app.clone(), path.clone())?;
        if installed.enabled
            || state.plugin_host.is_running()
            || installed.id != "hello-world"
            || plugin_entry(app, "plugin:hello-world/greet").is_ok()
        {
            return Err("invalid install state".into());
        }
        plugin::set_plugin_enabled(app.clone(), installed.id, true)?;
    }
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
        report.push(format!(
            "search 'greet': {} results in {elapsed:?}",
            results.len()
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
        plugin::handle_message(&recorder_app, message.clone());
        let _ = sender.send(message);
    }));

    let (greet_entry, greet_mode) = plugin_entry(app, "plugin:hello-world/greet")?;
    if greet_mode != PluginMode::View {
        return Err("greet command should be a view command".into());
    }
    let session = state
        .plugin_host
        .start_session(
            &state,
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
        _ => return Err("unexpected render message".into()),
    };
    tree::validate(&tree).map_err(|error| error.to_string())?;
    let kinds: Vec<String> = tree
        .children
        .iter()
        .flat_map(|node| node.children.iter())
        .map(|node| node.kind.clone())
        .collect();
    report.push(format!(
        "render tree validated, top-level children: {kinds:?}"
    ));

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
        _ => return Err("unexpected host message".into()),
    }

    let clipboard = crate::commands::read_clipboard(app, &state)?;
    if !clipboard.starts_with("Hello from Flickdash") {
        return Err("unexpected clipboard content".into());
    }
    report.push("clipboard updated by plugin".into());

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
            &state,
            "hello-world",
            &count_entry,
            PluginMode::NoView,
            json!({ "launchType": "userInitiated", "arguments": {} }),
        )
        .map_err(|error| error.to_string())?;
    wait_for(
        &receiver,
        &mut seen,
        |message| matches!(message, RuntimeMessage::Finished { session_id } if session_id==&second),
        "no-view completion",
    )?;
    report.push(format!("no-view session {second} finished"));

    let stored = state
        .plugin_storage
        .get("hello-world", "greet-count")
        .map_err(|error| error.to_string())?;
    if stored.is_none() {
        return Err("missing plugin storage".into());
    }
    report.push("plugin storage verified".into());
    if source.is_some() {
        plugin::uninstall_plugin(app.clone(), "hello-world".into())?;
        if plugin_entry(app, "plugin:hello-world/count").is_ok()
            || state
                .plugin_storage
                .get("hello-world", "greet-count")
                .map_err(|_| "storage unavailable")?
                .is_some()
        {
            return Err("uninstall incomplete".into());
        }
        report.push("local install, enable, execution and uninstall verified".into());
    }

    state.plugin_host.shutdown();
    report.push("plugin runtime shut down".into());
    Ok(report.join("\n"))
}
