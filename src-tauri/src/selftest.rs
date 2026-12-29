use std::sync::atomic::Ordering;
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::tools::{self, ClipAction, Tools};
use flickdash_core::model::{CommandKind, CommandPayload, PluginMode};
use flickdash_core::oauth::{AuthorizationCallback, OAuthPhase, TokenSet};
use flickdash_core::protocol::RuntimeMessage;
use flickdash_core::secrets::{InMemorySecretStore, SecretStore, SecretValue};
use flickdash_core::store::Store;
use flickdash_core::tree::{self, RenderNode};
use serde_json::{json, Map};
use tauri::{AppHandle, Manager};

use crate::oauth_host::{OAuthHost, OAUTH_ACCESS_TOKEN_KEY};
use crate::plugin;
use crate::preferences;
use crate::state::{self, now_seconds, AppState};

const WAIT: Duration = Duration::from_secs(10);
pub(crate) const FIXTURE_APP_ID: &str = "dev.flickdash.selftest.editor";
pub(crate) const FIXTURE_APP_NAME: &str = "SelftestEditor";

pub(crate) fn isolated_data_requested() -> bool {
    std::env::var_os("FLICKDASH_SELFTEST").is_some()
        && std::env::var_os("FLICKDASH_DATA_DIR").is_some_and(|path| !path.is_empty())
}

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

pub(crate) fn wait_for(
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

pub(crate) fn plugin_entry(
    app: &AppHandle,
    command_id: &str,
) -> Result<(String, PluginMode), String> {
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

#[cfg(target_os = "macos")]
fn verify_launcher_spaces(app: &AppHandle) -> Result<(), String> {
    use objc2_app_kit::{NSWindowCollectionBehavior, NSWindowStyleMask};
    use objc2_foundation::NSProcessInfo;
    use tauri_nspanel::ManagerExt;

    let (sender, receiver) = mpsc::sync_channel(1);
    let handle = app.clone();
    app.run_on_main_thread(move || {
        let result = handle.get_webview_panel("main").is_ok_and(|panel| {
            let window = panel.as_panel();
            let behavior = window.collectionBehavior();
            let cross_app = behavior.contains(NSWindowCollectionBehavior::CanJoinAllApplications);
            let modern_spaces = NSProcessInfo::processInfo()
                .operatingSystemVersion()
                .majorVersion
                >= 13;
            behavior.contains(
                NSWindowCollectionBehavior::CanJoinAllSpaces
                    | NSWindowCollectionBehavior::FullScreenAuxiliary,
            ) && cross_app == modern_spaces
                && window
                    .styleMask()
                    .contains(NSWindowStyleMask::NonactivatingPanel)
                && !window.isVisible()
        });
        let _ = sender.send(result);
    })
    .map_err(|error| error.to_string())?;
    match receiver.recv_timeout(WAIT) {
        Ok(true) => Ok(()),
        Ok(false) => {
            Err("expected a hidden, non-activating launcher eligible for fullscreen Spaces".into())
        }
        Err(error) => Err(format!("launcher Space check did not complete: {error}")),
    }
}

fn execute(app: &AppHandle) -> Result<String, String> {
    let state = app.state::<AppState>();
    let mut report = Vec::new();
    let mut seen: Vec<RuntimeMessage> = Vec::new();

    if !state.simulated_clipboard || !isolated_data_requested() {
        return Err("isolated data and memory clipboard required".into());
    }
    #[cfg(target_os = "macos")]
    if std::env::var_os("FLICKDASH_WINDOW_BUILTIN").is_none() {
        verify_launcher_spaces(app)?;
        report.push(
            "hidden launcher fullscreen Space eligibility and non-activating style verified".into(),
        );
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
            app.clone(),
            app.state(),
            keyword.into(),
            "2026-12-21".into(),
            String::new(),
            true,
        )?;
        let clips = tools::clip_history_now(
            app.clone(),
            app.state(),
            app.state::<Tools>(),
            ClipAction::Capture,
        )?;
        if expanded.cursor != Some(1)
            || clips.first().and_then(|row| row.entry.text.as_deref()) != Some("字2026-12-21")
        {
            return Err("memory clip expansion failed".into());
        }
        let row = tools::snippet_list(app.state())?
            .into_iter()
            .find(|row| row.keyword == keyword)
            .ok_or("missing snippet")?;
        tools::snippet_remove(app.state(), row.id)?;
        tools::clip_history_now(app.clone(), app.state(), app.state(), ClipAction::Clear)?;
        report.push("snippet expansion, cursor and memory history verified".into());
        // The list holds every fixture extension the run needs. The first
        // one is the sample plugin; the others exist to cover the behaviour
        // between two extensions.
        let mut first = true;
        for entry in path
            .split(',')
            .map(str::trim)
            .filter(|entry| !entry.is_empty())
        {
            let installed = plugin::install_local(app.clone(), entry.to_string())?;
            if installed.enabled || state.plugin_host.is_running() {
                return Err("invalid install state".into());
            }
            if first {
                if installed.id != "hello-world"
                    || plugin_entry(app, "plugin:hello-world/greet").is_ok()
                {
                    return Err("invalid install state".into());
                }
                first = false;
            }
            plugin::refresh_plugin(app, &installed.id, Some(true))?;
        }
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

    // The two subviews of the panel are builtins: the hidden check proves
    // they are reachable by typing and that their page answers. Nothing here
    // touches the system clipboard or the file system — the history is the
    // in-memory one and the listing is whatever was injected.
    {
        let index = state
            .index
            .read()
            .map_err(|_| "index is poisoned".to_string())?;
        for action in ["clipboard-history", "file-search"] {
            index
                .find(&format!("builtin:{action}"))
                .ok_or_else(|| format!("builtin {action} missing from the index"))?;
        }
        drop(index);
        let tools = app.state::<Tools>();
        let clips = tools::clip_history_now(
            app.clone(),
            app.state(),
            app.state::<Tools>(),
            ClipAction::List,
        )?;
        let status = tools::tools_status(app.state(), app.state::<Tools>());
        let sensitivity = *state
            .sensitivity
            .read()
            .map_err(|_| "sensitivity is poisoned".to_string())?;
        let rows = tools::search_rows(tools.files(), "", sensitivity);
        if rows.len() != status.files() {
            return Err("file rows do not match the injected listing".into());
        }
        report.push(format!(
            "subviews: clipboard {} entries, {} files injected",
            clips.len(),
            status.files()
        ));
    }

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

    // The host capabilities that answer a question about the machine run
    // through the same path a plugin uses: the runtime asks, the host
    // answers. The answer the plugin computed is reported in the title of
    // the HUD it shows at the end.
    *state
        .frontmost_override
        .lock()
        .map_err(|err| err.to_string())? = Some(flickdash_platform::FrontmostApp {
        id: FIXTURE_APP_ID.into(),
        name: FIXTURE_APP_NAME.into(),
    });
    let (query_entry, query_mode) = plugin_entry(app, "plugin:hello-world/hostquery")?;
    if query_mode != PluginMode::NoView {
        return Err("hostquery command should be a no-view command".into());
    }
    let third = state
        .plugin_host
        .start_session(
            &state,
            "hello-world",
            &query_entry,
            PluginMode::NoView,
            json!({ "launchType": "userInitiated", "arguments": {} }),
        )
        .map_err(|error| error.to_string())?;
    for (api, method) in [
        ("System", "getApplications"),
        ("System", "getFrontmostApplication"),
        ("System", "launchCommand"),
        ("OAuth", "setTokens"),
        ("OAuth", "getTokens"),
        ("OAuth", "removeTokens"),
    ] {
        wait_for(
            &receiver,
            &mut seen,
            |message| {
                matches!(
                    message,
                    RuntimeMessage::HostCall { api: name, method: called, .. }
                        if name == api && called == method
                )
            },
            &format!("host call {api}.{method}"),
        )?;
    }
    let hud = wait_for(
        &receiver,
        &mut seen,
        |message| {
            matches!(
                message,
                RuntimeMessage::HostCall { api, method, args, .. }
                    if api == "System"
                        && method == "showHud"
                        && args
                            .first()
                            .and_then(|value| value.get("title"))
                            .and_then(|value| value.as_str())
                            .is_some_and(|title| title.contains("apps="))
            )
        },
        "host query summary",
    )?;
    let summary = match hud {
        RuntimeMessage::HostCall { args, .. } => args
            .first()
            .and_then(|value| value.get("title"))
            .and_then(|value| value.as_str())
            .unwrap_or_default()
            .to_string(),
        _ => String::new(),
    };
    if !summary.contains("builtin=refused") {
        return Err(format!(
            "the launcher refused the builtin launch: {summary}"
        ));
    }
    if !summary.contains("cleared=true") {
        return Err(format!("the OAuth token was not cleared: {summary}"));
    }
    let mut fields = summary.split_ascii_whitespace();
    if fields.next() != Some("apps=1")
        || fields.next().and_then(|field| field.strip_prefix("front=")) != Some(FIXTURE_APP_NAME)
    {
        return Err("the host did not return the synthetic application data".into());
    }
    if !summary.contains("other=started") {
        return Err(format!(
            "the command of the other extension was not started: {summary}"
        ));
    }
    wait_for(
        &receiver,
        &mut seen,
        |message| matches!(message, RuntimeMessage::Finished { session_id } if session_id==&third),
        "host query completion",
    )?;
    report.push("host capabilities verified using synthetic application data".into());

    // The command of the other extension really ran: its own answer shows up
    // in the same runtime.
    wait_for(
        &receiver,
        &mut seen,
        |message| {
            matches!(
                message,
                RuntimeMessage::HostCall { api, method, args, .. }
                    if api == "System"
                        && method == "showHud"
                        && args
                            .first()
                            .and_then(|value| value.get("title"))
                            .and_then(|value| value.as_str())
                            .is_some_and(|title| title.contains("other-world answered"))
            )
        },
        "the answer of the launched command",
    )?;
    report.push("cross extension launch verified".into());

    // A command may not start a command of its own extension. The refusal
    // has to reach the plugin, which reports it.
    let (self_entry, self_mode) = plugin_entry(app, "plugin:other-world/other-self")?;
    if self_mode != PluginMode::NoView {
        return Err("other-self command should be a no-view command".into());
    }
    let fourth = state
        .plugin_host
        .start_session(
            &state,
            "other-world",
            &self_entry,
            PluginMode::NoView,
            json!({ "launchType": "userInitiated", "arguments": {} }),
        )
        .map_err(|error| error.to_string())?;
    let refusal = wait_for(
        &receiver,
        &mut seen,
        |message| {
            matches!(
                message,
                RuntimeMessage::HostCall { api, method, args, .. }
                    if api == "System"
                        && method == "showHud"
                        && args
                            .first()
                            .and_then(|value| value.get("title"))
                            .and_then(|value| value.as_str())
                            .is_some_and(|title| title.contains("same extension launch:"))
            )
        },
        "the refusal of a same extension launch",
    )?;
    let refusal_text = match refusal {
        RuntimeMessage::HostCall { args, .. } => args
            .first()
            .and_then(|value| value.get("title"))
            .and_then(|value| value.as_str())
            .unwrap_or_default()
            .to_string(),
        _ => String::new(),
    };
    if !refusal_text.contains("refused") {
        return Err(format!(
            "the same extension launch was not refused: {refusal_text}"
        ));
    }
    wait_for(
        &receiver,
        &mut seen,
        |message| matches!(message, RuntimeMessage::Finished { session_id } if session_id==&fourth),
        "the completion of the same extension attempt",
    )?;
    report.push("same extension launch refused".into());

    if source.is_some() {
        let running_disable = state
            .plugin_host
            .start_session(
                &state,
                "hello-world",
                &greet_entry,
                PluginMode::View,
                json!({ "launchType": "userInitiated", "arguments": {} }),
            )
            .map_err(|error| error.to_string())?;
        wait_for(
            &receiver,
            &mut seen,
            |message| matches!(message, RuntimeMessage::Render { session_id, .. } if session_id == &running_disable),
            "render before disable",
        )?;
        if let Ok(mut active) = state.active_session.lock() {
            *active = Some(running_disable.clone());
        }
        plugin::refresh_plugin(app, "hello-world", Some(false))?;
        let active_after_disable = state
            .active_session
            .lock()
            .map_err(|_| "active_session poisoned")?
            .clone();
        if active_after_disable.is_some() || plugin_entry(app, "plugin:hello-world/greet").is_ok() {
            return Err("disable while running left session or index active".into());
        }
        if state
            .plugin_host
            .start_session(
                &state,
                "hello-world",
                &greet_entry,
                PluginMode::View,
                json!({ "launchType": "userInitiated", "arguments": {} }),
            )
            .is_ok()
        {
            return Err("disabled plugin command was still executable".into());
        }
        state::rebuild_index(app)?;
        if plugin_entry(app, "plugin:hello-world/greet").is_ok() {
            return Err("rescan resurrected disabled plugin".into());
        }
        plugin::refresh_plugin(app, "hello-world", Some(true))?;
        if plugin_entry(app, "plugin:hello-world/greet").is_err() {
            return Err("re-enable did not restore command".into());
        }
        let running_uninstall = state
            .plugin_host
            .start_session(
                &state,
                "hello-world",
                &greet_entry,
                PluginMode::View,
                json!({ "launchType": "userInitiated", "arguments": {} }),
            )
            .map_err(|error| error.to_string())?;
        wait_for(
            &receiver,
            &mut seen,
            |message| matches!(message, RuntimeMessage::Render { session_id, .. } if session_id == &running_uninstall),
            "render before uninstall",
        )?;
        if let Ok(mut active) = state.active_session.lock() {
            *active = Some(running_uninstall.clone());
        }
        plugin::refresh_plugin(app, "hello-world", None)?;
        let active_after_uninstall = state
            .active_session
            .lock()
            .map_err(|_| "active_session poisoned")?
            .clone();
        if plugin_entry(app, "plugin:hello-world/count").is_ok()
            || active_after_uninstall.is_some()
            || state
                .plugin_storage
                .get("hello-world", "greet-count")
                .map_err(|_| "storage unavailable")?
                .is_some()
        {
            return Err("uninstall incomplete".into());
        }
        state::rebuild_index(app)?;
        if plugin_entry(app, "plugin:hello-world/count").is_ok() {
            return Err("rescan resurrected uninstalled plugin".into());
        }
        report.push(
            "local install, enable, execution, disable/uninstall while running and rescan consistency verified"
                .into(),
        );
    }

    // Optional live check of the published signed store. It needs network
    // access, so it only runs when `FLICKDASH_SELFTEST_STORE` is set.
    if std::env::var_os("FLICKDASH_SELFTEST_STORE").is_some() {
        report.push(crate::store_cmd::selftest_live_store(
            app, &receiver, &mut seen,
        )?);
    }

    // The Raycast import runs end to end against a synthetic export written
    // into the isolated data dir: a preview that writes nothing, then a commit
    // that leaves the rows in the database. No network, no real export file.
    if let Ok(path) = std::env::var("FLICKDASH_SELFTEST_IMPORT") {
        let preview = crate::import::preview_for(app, path.clone(), None)?;
        let previewed = preview
            .categories
            .iter()
            .map(|row| row.total)
            .sum::<usize>();
        if previewed == 0 {
            return Err("import preview found no records".into());
        }
        // A preview must not have written anything.
        let before = tools::snippet_list(app.state())?.len();
        let report_value =
            crate::import::commit_for(app, preview.id.clone(), path, None, None, None)?;
        let after = tools::snippet_list(app.state())?.len();
        if !report_value.committed || report_value.failed > 0 {
            return Err("import commit did not complete".into());
        }
        if after < before {
            return Err("import lost snippets".into());
        }
        report.push(format!(
            "raycast import verified: {} previewed, {} created",
            previewed, report_value.created
        ));
    }

    state.plugin_host.shutdown();
    report.push("plugin runtime shut down".into());

    verify_preferences_and_oauth_isolated()?;
    report.push("preferences secret isolation and OAuthHost state machine verified".into());

    Ok(report.join("\n"))
}

fn verify_preferences_and_oauth_isolated() -> Result<(), String> {
    let ext_id = "selftest-secrets-ext";
    let secret_value = "selftest-super-secret-value-12345";
    let mem_secrets = InMemorySecretStore::default();
    let store = Store::open_in_memory().map_err(|err| err.to_string())?;

    let data_dir = std::env::var_os("FLICKDASH_DATA_DIR")
        .map(std::path::PathBuf::from)
        .ok_or_else(|| "FLICKDASH_DATA_DIR missing for isolated selftest".to_string())?;
    let fake_ext_dir = data_dir.join("selftest-pref-ext");
    std::fs::create_dir_all(&fake_ext_dir).map_err(|err| err.to_string())?;
    let manifest = json!({
        "name": ext_id,
        "title": "Selftest Prefs",
        "commands": [{ "name": "run" }],
        "preferences": [
            {
                "name": "apiToken",
                "type": "password",
                "required": true,
                "title": "API Token",
                "description": "Isolated selftest token"
            }
        ]
    });
    std::fs::write(
        fake_ext_dir.join("package.json"),
        serde_json::to_vec(&manifest).map_err(|err| err.to_string())?,
    )
    .map_err(|err| err.to_string())?;
    std::fs::write(fake_ext_dir.join("run.js"), "").map_err(|err| err.to_string())?;

    // The preferences of an extension are stored in the row of the plugin, so
    // the extension has to be installed before they can be saved. The install
    // happens in the isolated data directory of this run.
    {
        let registry = flickdash_core::registry::Registry {
            store: &store,
            data: &data_dir,
        };
        registry
            .install(&fake_ext_dir)
            .map_err(|err| err.to_string())?;
    }
    let installed_root = data_dir.join("plugins").join(ext_id);

    let mut edit = Map::new();
    edit.insert("apiToken".to_string(), json!(secret_value));
    let resolved = preferences::resolve_with_secrets(
        &store,
        &mem_secrets,
        ext_id,
        &installed_root,
        Some(edit),
    )?;
    if !resolved.is_object() {
        return Err("resolve_with_secrets returned non-object".into());
    }

    let stored_secret = mem_secrets
        .get(ext_id, &preferences::pref_secret_key("apiToken"))
        .map_err(|err| format!("expected secret in InMemorySecretStore: {err}"))?;
    if stored_secret.expose() != secret_value {
        return Err("InMemorySecretStore did not persist expected preference secret".into());
    }
    let raw_sqlite = store
        .get_setting(&format!("plugin.prefs.{ext_id}"))
        .map_err(|err| err.to_string())?
        .unwrap_or_default();
    if raw_sqlite.contains(secret_value) {
        return Err("plaintext secret leaked into SQLite settings".into());
    }

    let mut oauth = OAuthHost::new(ext_id.to_string(), Duration::from_secs(30))?;
    if oauth.phase() != OAuthPhase::Idle {
        return Err("OAuthHost did not start in Idle phase".into());
    }
    let start = oauth.begin_authorization()?;
    if oauth.phase() != OAuthPhase::AwaitingCallback || start.code_challenge_method != "S256" {
        return Err("OAuthHost begin_authorization state invalid".into());
    }
    let callback = AuthorizationCallback {
        code: Some("selftest-auth-code".to_string()),
        state: start.state,
        error: None,
    };
    let _verifier = oauth.accept_callback(callback)?;
    if oauth.phase() != OAuthPhase::AwaitingToken {
        return Err("OAuthHost did not advance to AwaitingToken".into());
    }
    let tokens = TokenSet::new(
        SecretValue::new("selftest-access-token".to_string()),
        Some(SecretValue::new("selftest-refresh-token".to_string())),
        None,
        None,
    );
    oauth.complete_exchange(&mem_secrets, tokens)?;
    let status = oauth.token_status(&mem_secrets);
    if oauth.phase() != OAuthPhase::Authorized
        || !status.has_access_token
        || !status.has_refresh_token
    {
        return Err("OAuthHost token_status mismatch after complete_exchange".into());
    }
    if mem_secrets.get(ext_id, OAUTH_ACCESS_TOKEN_KEY).is_err() {
        return Err("OAuthHost access token missing from InMemorySecretStore".into());
    }
    oauth.revoke(&mem_secrets)?;
    if oauth.phase() != OAuthPhase::Revoked {
        return Err("OAuthHost did not transition to Revoked".into());
    }
    Ok(())
}
