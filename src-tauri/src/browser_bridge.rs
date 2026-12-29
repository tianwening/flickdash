//! The bridge between the app and the browsers that are connected to it.
//!
//! A browser extension opens a native messaging port, the native host
//! forwards it to a loopback socket of the app, and the app answers with
//! the open tabs of that browser. The app never asks the browser for
//! anything it did not request itself, and it never writes a tab down.

use std::collections::{HashMap, HashSet};
use std::net::{Ipv4Addr, SocketAddrV4, TcpListener, TcpStream};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use flickdash_browser_bridge::descriptor::{write_descriptor, Descriptor, DESCRIPTOR_FILE};
use flickdash_browser_bridge::framing::{read_frame, write_frame};
use flickdash_browser_bridge::protocol::{BridgeMessage, BrowserTab};
use flickdash_browser_bridge::token::random_token;
use serde::Serialize;

/// The stable error code for a call that needs a connected browser.
pub const ERR_NOT_CONNECTED: &str = "error.browser_extension.not_connected";

/// The setting that holds the sites the user has blocked.
pub const BLOCKED_SITES_SETTING: &str = "browser.blocked_sites";

/// The setting that holds the families of browsers the user has forgotten.
pub const FORGOTTEN_BROWSERS_SETTING: &str = "browser.forgotten";

/// The setting that holds the nickname of a browser.
pub const BROWSER_NICKNAMES_SETTING: &str = "browser.nicknames";

/// How long a browser may take to answer a request.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(2);

/// How long the tab list is reused before the browsers are asked again.
const CACHE_TTL: Duration = Duration::from_secs(2);

/// Reads a list of strings out of a stored setting.
///
/// A setting that cannot be read is treated as an empty list, so a broken
/// entry never keeps the feature from starting.
pub fn parse_string_list(raw: &str) -> Vec<String> {
    serde_json::from_str::<Vec<String>>(raw).unwrap_or_default()
}

/// A browser that is connected to the app.
struct Host {
    /// The id of the connection. It changes when the browser reconnects.
    id: String,
    /// The family of the browser, for example `chrome`.
    browser: String,
    /// The version the browser reported.
    version: Option<String>,
    /// The profile the browser reported.
    profile: Option<String>,
    /// The messages that go to the browser.
    outbox: Sender<BridgeMessage>,
    /// The socket of the browser, so a forgotten browser can be dropped.
    socket: TcpStream,
}

/// A browser that is paired with the app.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PairedBrowser {
    /// The id of the connection.
    pub id: String,
    /// The family of the browser.
    pub browser: String,
    /// The version the browser reported.
    pub version: Option<String>,
    /// The profile the browser reported.
    pub profile: Option<String>,
}

/// One open tab with the browser it belongs to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TabEntry {
    /// The id of the browser connection.
    pub host_id: String,
    /// The family of the browser.
    pub browser: String,
    /// The tab itself.
    pub tab: BrowserTab,
}

/// The local bridge to the browsers.
pub struct BrowserBridge {
    /// The secret a host has to send before it may talk to the app.
    token: String,
    /// The browsers that are connected.
    hosts: Mutex<Vec<Host>>,
    /// The waiting answers of the requests that are running.
    pending: Mutex<HashMap<String, Sender<BridgeMessage>>>,
    /// The families of browsers the user has forgotten.
    forbidden: Mutex<HashSet<String>>,
    /// The sites the user has blocked.
    blocked: Mutex<Vec<String>>,
    /// The number of the running requests.
    sequence: AtomicU64,
    /// The tabs of the last call, with the moment they were fetched.
    cache: Mutex<Option<(Instant, Vec<TabEntry>)>>,
}

impl BrowserBridge {
    /// A bridge that never listens.
    ///
    /// It is used when the machine does not allow the app to open a
    /// loopback port. The browser feature then stays unavailable, but the
    /// rest of the app keeps working.
    pub fn closed() -> Arc<Self> {
        Arc::new(Self {
            token: String::new(),
            hosts: Mutex::new(Vec::new()),
            pending: Mutex::new(HashMap::new()),
            forbidden: Mutex::new(HashSet::new()),
            blocked: Mutex::new(Vec::new()),
            sequence: AtomicU64::new(0),
            cache: Mutex::new(None),
        })
    }

    /// Starts the bridge and writes the descriptor the hosts look for.
    pub fn start(data_dir: &Path) -> Result<Arc<Self>, String> {
        let listener = TcpListener::bind(SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0))
            .map_err(|error| error.to_string())?;
        let port = listener
            .local_addr()
            .map_err(|error| error.to_string())?
            .port();
        let token = random_token();
        let bridge = Arc::new(Self {
            token: token.clone(),
            hosts: Mutex::new(Vec::new()),
            pending: Mutex::new(HashMap::new()),
            forbidden: Mutex::new(HashSet::new()),
            blocked: Mutex::new(Vec::new()),
            sequence: AtomicU64::new(0),
            cache: Mutex::new(None),
        });
        write_descriptor(
            &data_dir.join(DESCRIPTOR_FILE),
            &Descriptor {
                port,
                token: token.clone(),
            },
        )?;
        let worker = Arc::clone(&bridge);
        thread::Builder::new()
            .name("flickdash-browser-accept".to_string())
            .spawn(move || worker.accept(listener))
            .map_err(|error| error.to_string())?;
        Ok(bridge)
    }

    /// Takes every connection the browsers make.
    fn accept(self: Arc<Self>, listener: TcpListener) {
        for stream in listener.incoming() {
            let Ok(stream) = stream else {
                continue;
            };
            let bridge = Arc::clone(&self);
            let _ = thread::Builder::new()
                .name("flickdash-browser-host".to_string())
                .spawn(move || bridge.serve(stream));
        }
    }

    /// Serves one browser until it disconnects.
    fn serve(self: Arc<Self>, stream: TcpStream) {
        let Ok(mut reader) = stream.try_clone() else {
            return;
        };
        let Ok(socket) = stream.try_clone() else {
            return;
        };
        let Some(frame) = read_frame(&mut reader).ok().flatten() else {
            return;
        };
        let Ok(BridgeMessage::Auth { token }) = serde_json::from_slice::<BridgeMessage>(&frame)
        else {
            return;
        };
        if token != self.token {
            return;
        }

        let (outbox, outbox_rx) = mpsc::channel::<BridgeMessage>();
        let writer_thread = thread::spawn(move || {
            let mut writer = socket;
            while let Ok(message) = outbox_rx.recv() {
                let Ok(payload) = serde_json::to_vec(&message) else {
                    break;
                };
                if write_frame(&mut writer, &payload).is_err() {
                    break;
                }
            }
        });

        let host_id = self.register(outbox.clone(), stream);
        while let Ok(Some(frame)) = read_frame(&mut reader) {
            let Ok(message) = serde_json::from_slice::<BridgeMessage>(&frame) else {
                continue;
            };
            match message {
                BridgeMessage::Hello {
                    browser,
                    version,
                    profile,
                    ..
                } => {
                    if self.is_forbidden(&browser) {
                        break;
                    }
                    self.describe(&host_id, &browser, version, profile);
                }
                BridgeMessage::Response {
                    id,
                    ok,
                    result,
                    error,
                } => {
                    self.deliver(id, ok, result, error);
                }
                _ => {}
            }
        }

        self.unregister(&host_id);
        drop(outbox);
        let _ = writer_thread.join();
    }

    /// Puts a new connection into the list of browsers.
    fn register(&self, outbox: Sender<BridgeMessage>, socket: TcpStream) -> String {
        let id = format!("host-{}", self.sequence.fetch_add(1, Ordering::Relaxed));
        let host = Host {
            id: id.clone(),
            browser: "unknown".to_string(),
            version: None,
            profile: None,
            outbox,
            socket,
        };
        if let Ok(mut hosts) = self.hosts.lock() {
            hosts.push(host);
        }
        id
    }

    /// Writes down which browser a connection belongs to.
    fn describe(
        &self,
        host_id: &str,
        browser: &str,
        version: Option<String>,
        profile: Option<String>,
    ) {
        if let Ok(mut hosts) = self.hosts.lock() {
            for host in hosts.iter_mut() {
                if host.id == host_id {
                    host.browser = browser.to_string();
                    host.version = version.clone();
                    host.profile = profile.clone();
                }
            }
        }
    }

    /// Removes a connection that ended.
    fn unregister(&self, host_id: &str) {
        if let Ok(mut hosts) = self.hosts.lock() {
            hosts.retain(|host| host.id != host_id);
        }
        if let Ok(mut cache) = self.cache.lock() {
            *cache = None;
        }
    }

    /// Hands an answer to the request that is waiting for it.
    fn deliver(
        &self,
        id: String,
        ok: bool,
        result: Option<Vec<BrowserTab>>,
        error: Option<String>,
    ) {
        let waiting = self
            .pending
            .lock()
            .ok()
            .and_then(|mut pending| pending.remove(&id));
        if let Some(waiting) = waiting {
            let _ = waiting.send(BridgeMessage::Response {
                id,
                ok,
                result,
                error,
            });
        }
    }

    /// The browsers that are connected right now.
    pub fn paired(&self) -> Vec<PairedBrowser> {
        let Ok(hosts) = self.hosts.lock() else {
            return Vec::new();
        };
        hosts
            .iter()
            .map(|host| PairedBrowser {
                id: host.id.clone(),
                browser: host.browser.clone(),
                version: host.version.clone(),
                profile: host.profile.clone(),
            })
            .collect()
    }

    /// Whether any browser is connected.
    pub fn is_connected(&self) -> bool {
        self.hosts
            .lock()
            .map(|hosts| !hosts.is_empty())
            .unwrap_or(false)
    }

    /// The families of browsers the user has forgotten.
    pub fn is_forbidden(&self, browser: &str) -> bool {
        self.forbidden
            .lock()
            .map(|set| set.contains(browser))
            .unwrap_or(false)
    }

    /// Forgets a family of browsers and drops the ones that are connected.
    pub fn forbid(&self, browsers: &[String]) {
        if let Ok(mut forbidden) = self.forbidden.lock() {
            forbidden.clear();
            forbidden.extend(browsers.iter().cloned());
        }
        let connected: Vec<String> = self
            .paired()
            .into_iter()
            .filter(|browser| browsers.iter().any(|name| name == &browser.browser))
            .map(|browser| browser.id)
            .collect();
        self.drop_hosts(&connected);
    }

    /// Closes the connections of the given hosts.
    fn drop_hosts(&self, host_ids: &[String]) {
        if let Ok(mut hosts) = self.hosts.lock() {
            for host in hosts.iter_mut() {
                if host_ids.iter().any(|id| id == &host.id) {
                    let _ = host.socket.shutdown(std::net::Shutdown::Both);
                }
            }
        }
    }

    /// The sites the user has blocked.
    pub fn set_blocked(&self, sites: Vec<String>) {
        if let Ok(mut blocked) = self.blocked.lock() {
            *blocked = sites;
        }
        if let Ok(mut cache) = self.cache.lock() {
            *cache = None;
        }
    }

    /// The open tabs of every connected browser.
    ///
    /// The list is kept for a short moment, so a search over many keys does
    /// not ask the browsers again for every letter.
    pub fn tabs(self: &Arc<Self>, refresh: bool) -> Result<Vec<TabEntry>, String> {
        if !refresh {
            if let Ok(cache) = self.cache.lock() {
                if let Some((fetched, entries)) = cache.as_ref() {
                    if fetched.elapsed() < CACHE_TTL {
                        return Ok(entries.clone());
                    }
                }
            }
        }
        let hosts: Vec<(String, String, Sender<BridgeMessage>)> = {
            let Ok(locked) = self.hosts.lock() else {
                return Err(ERR_NOT_CONNECTED.to_string());
            };
            locked
                .iter()
                .map(|host| (host.id.clone(), host.browser.clone(), host.outbox.clone()))
                .collect()
        };
        if hosts.is_empty() {
            return Err(ERR_NOT_CONNECTED.to_string());
        }

        let mut handles = Vec::with_capacity(hosts.len());
        for (host_id, browser, outbox) in hosts {
            let bridge = Arc::clone(self);
            handles.push((
                host_id,
                browser,
                thread::spawn(move || bridge.request(&outbox, "listTabs", None)),
            ));
        }

        let blocked = self
            .blocked
            .lock()
            .map(|sites| sites.clone())
            .unwrap_or_default();
        let mut entries = Vec::new();
        for (host_id, browser, handle) in handles {
            let Ok(answer) = handle.join() else {
                continue;
            };
            let Ok(tabs) = answer else {
                continue;
            };
            for tab in tabs {
                if flickdash_browser_bridge::is_blocked_url(&tab.url, &blocked) {
                    continue;
                }
                entries.push(TabEntry {
                    host_id: host_id.clone(),
                    browser: browser.clone(),
                    tab,
                });
            }
        }
        if let Ok(mut cache) = self.cache.lock() {
            *cache = Some((Instant::now(), entries.clone()));
        }
        Ok(entries)
    }

    /// Asks one browser to do something and waits for its answer.
    fn request(
        &self,
        outbox: &Sender<BridgeMessage>,
        method: &str,
        tab_id: Option<i64>,
    ) -> Result<Vec<BrowserTab>, String> {
        let id = format!("req-{}", self.sequence.fetch_add(1, Ordering::Relaxed));
        let (waiting, answers) = mpsc::channel();
        if let Ok(mut pending) = self.pending.lock() {
            pending.insert(id.clone(), waiting);
        }
        let message = BridgeMessage::Request {
            id: id.clone(),
            method: method.to_string(),
            tab_id,
        };
        if outbox.send(message).is_err() {
            if let Ok(mut pending) = self.pending.lock() {
                pending.remove(&id);
            }
            return Err("the browser closed the connection".to_string());
        }
        let answer = answers
            .recv_timeout(REQUEST_TIMEOUT)
            .map_err(|_| "the browser did not answer".to_string());
        if let Ok(mut pending) = self.pending.lock() {
            pending.remove(&id);
        }
        match answer? {
            BridgeMessage::Response {
                ok, result, error, ..
            } => {
                if ok {
                    Ok(result.unwrap_or_default())
                } else {
                    Err(error.unwrap_or_else(|| "the browser refused".to_string()))
                }
            }
            _ => Err("the browser sent an unexpected answer".to_string()),
        }
    }

    /// Brings a tab of a browser to the front.
    pub fn activate_tab(self: &Arc<Self>, host_id: &str, tab_id: i64) -> Result<(), String> {
        self.call(host_id, "activateTab", tab_id).map(|_| ())
    }

    /// Closes a tab of a browser.
    pub fn close_tab(self: &Arc<Self>, host_id: &str, tab_id: i64) -> Result<(), String> {
        self.call(host_id, "closeTab", tab_id).map(|_| ())
    }

    /// Removes a browser family from the forgotten list so it may pair again.
    pub fn allow(&self, browser: &str) {
        if let Ok(mut forbidden) = self.forbidden.lock() {
            forbidden.remove(browser);
        }
    }

    /// The families of browsers currently forgotten.
    pub fn forbidden_list(&self) -> Vec<String> {
        let mut list: Vec<String> = self
            .forbidden
            .lock()
            .map(|set| set.iter().cloned().collect())
            .unwrap_or_default();
        list.sort();
        list
    }

    /// The sites currently blocked.
    pub fn blocked_list(&self) -> Vec<String> {
        self.blocked
            .lock()
            .map(|sites| sites.clone())
            .unwrap_or_default()
    }

    /// Sends one call to one browser.
    fn call(
        self: &Arc<Self>,
        host_id: &str,
        method: &str,
        tab_id: i64,
    ) -> Result<Vec<BrowserTab>, String> {
        let outbox = {
            let Ok(hosts) = self.hosts.lock() else {
                return Err(ERR_NOT_CONNECTED.to_string());
            };
            hosts
                .iter()
                .find(|host| host.id == host_id)
                .map(|host| host.outbox.clone())
        };
        let Some(outbox) = outbox else {
            return Err(ERR_NOT_CONNECTED.to_string());
        };
        self.request(&outbox, method, Some(tab_id))
    }
}

/// Reads a string map out of a stored setting.
pub fn parse_string_map(raw: &str) -> HashMap<String, String> {
    serde_json::from_str::<HashMap<String, String>>(raw).unwrap_or_default()
}

/// Searches open browser tabs by title and domain using the core fuzzy scorer.
pub fn search_tabs(entries: Vec<TabEntry>, query: &str, limit: usize) -> Vec<BrowserTabMatchDto> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return entries
            .into_iter()
            .take(limit)
            .map(tab_entry_to_dto)
            .collect();
    }

    let mut scored: Vec<(i32, TabEntry)> = Vec::new();
    for entry in entries {
        let title_score = flickdash_core::fuzzy::score(trimmed, &entry.tab.title).map(|m| m.score);
        let host = flickdash_browser_bridge::host_of(&entry.tab.url).unwrap_or_default();
        let host_score = flickdash_core::fuzzy::score(trimmed, &host).map(|m| m.score - 2);
        let best = match (title_score, host_score) {
            (Some(t), Some(h)) => Some(t.max(h)),
            (Some(t), None) => Some(t),
            (None, Some(h)) => Some(h),
            (None, None) => None,
        };
        if let Some(score) = best {
            scored.push((score, entry));
        }
    }
    scored.sort_by(|left, right| {
        right
            .0
            .cmp(&left.0)
            .then_with(|| right.1.tab.active.cmp(&left.1.tab.active))
            .then_with(|| left.1.tab.title.cmp(&right.1.tab.title))
    });
    scored
        .into_iter()
        .take(limit)
        .map(|(_, entry)| tab_entry_to_dto(entry))
        .collect()
}

fn tab_entry_to_dto(entry: TabEntry) -> BrowserTabMatchDto {
    let domain = flickdash_browser_bridge::host_of(&entry.tab.url).unwrap_or_default();
    BrowserTabMatchDto {
        host_id: entry.host_id,
        browser: entry.browser,
        id: entry.tab.id,
        window_id: entry.tab.window_id,
        title: entry.tab.title,
        url: entry.tab.url,
        domain,
        active: entry.tab.active,
        favicon_url: entry.tab.favicon_url,
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserTabMatchDto {
    pub host_id: String,
    pub browser: String,
    pub id: i64,
    pub window_id: i64,
    pub title: String,
    pub url: String,
    pub domain: String,
    pub active: bool,
    pub favicon_url: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserHostStatusDto {
    pub browser: String,
    pub display_name: String,
    pub installed: bool,
    pub host_installed: bool,
    pub extension_profiles: Vec<String>,
    pub forgotten: bool,
    pub nickname: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserStatusDto {
    pub connected: bool,
    pub paired: Vec<PairedBrowser>,
    pub browsers: Vec<BrowserHostStatusDto>,
    pub blocked_sites: Vec<String>,
    pub extension_id: String,
}

fn persist_setting(state: &crate::state::AppState, key: &str, value: &str) -> Result<(), String> {
    let store = state
        .store
        .lock()
        .map_err(|_| "error.store.lock".to_string())?;
    store
        .set_setting(key, value)
        .map_err(|error| error.to_string())
}

fn read_nicknames(state: &crate::state::AppState) -> HashMap<String, String> {
    state
        .store
        .lock()
        .ok()
        .and_then(|store| store.get_setting(BROWSER_NICKNAMES_SETTING).ok().flatten())
        .map(|raw| parse_string_map(&raw))
        .unwrap_or_default()
}

#[tauri::command]
pub async fn browser_status(app: tauri::AppHandle) -> Result<BrowserStatusDto, String> {
    // Checking extension profiles reads every installed browser's Preferences
    // file; that is several megabytes in the worst case and stays off the
    // window thread.
    tauri::async_runtime::spawn_blocking(move || Ok(browser_status_sync(&app)))
        .await
        .map_err(|_| "error.browser.status_failed".to_string())?
}

fn browser_status_sync(app: &tauri::AppHandle) -> BrowserStatusDto {
    use tauri::Manager;
    let state = app.state::<crate::state::AppState>();
    let bridge = &state.browser_bridge;
    let forbidden = bridge.forbidden_list();
    let nicknames = read_nicknames(&state);
    let browsers = flickdash_platform::browser_host::browser_host_states()
        .into_iter()
        .map(|item| {
            let id = item.browser.as_str().to_string();
            let ext_id = if item.browser.is_firefox() {
                flickdash_platform::browser_host::DEFAULT_FIREFOX_EXTENSION_ID
            } else {
                flickdash_platform::browser_host::CHROMIUM_EXTENSION_ID
            };
            let profiles = if item.installed {
                flickdash_platform::browser_host::extension_profiles(item.browser, ext_id)
            } else {
                Vec::new()
            };
            BrowserHostStatusDto {
                display_name: item.browser.display_name().to_string(),
                installed: item.installed,
                host_installed: item.host_installed,
                extension_profiles: profiles,
                forgotten: forbidden.iter().any(|name| name == &id),
                nickname: nicknames.get(&id).cloned(),
                browser: id,
            }
        })
        .collect();

    BrowserStatusDto {
        connected: bridge.is_connected(),
        paired: bridge.paired(),
        browsers,
        blocked_sites: bridge.blocked_list(),
        extension_id: flickdash_platform::browser_host::CHROMIUM_EXTENSION_ID.to_string(),
    }
}

#[tauri::command]
pub async fn browser_tabs_search(
    app: tauri::AppHandle,
    query: String,
    refresh: Option<bool>,
    limit: Option<usize>,
) -> Result<Vec<BrowserTabMatchDto>, String> {
    use tauri::Manager;
    let bridge = Arc::clone(&app.state::<crate::state::AppState>().browser_bridge);
    let max_items = limit.map(|value| value.max(1));
    let should_refresh = refresh.unwrap_or(false);
    tauri::async_runtime::spawn_blocking(move || {
        let entries = bridge.tabs(should_refresh)?;
        let cap = max_items.unwrap_or(entries.len());
        Ok(search_tabs(entries, &query, cap))
    })
    .await
    .map_err(|_| "error.browser.search_failed".to_string())?
}

#[tauri::command]
pub async fn browser_tab_activate(
    app: tauri::AppHandle,
    host_id: String,
    tab_id: i64,
) -> Result<(), String> {
    use tauri::Manager;
    let bridge = Arc::clone(&app.state::<crate::state::AppState>().browser_bridge);
    tauri::async_runtime::spawn_blocking(move || bridge.activate_tab(&host_id, tab_id))
        .await
        .map_err(|_| "error.browser.activate_failed".to_string())?
}

#[tauri::command]
pub async fn browser_tab_close(
    app: tauri::AppHandle,
    host_id: String,
    tab_id: i64,
) -> Result<(), String> {
    use tauri::Manager;
    let bridge = Arc::clone(&app.state::<crate::state::AppState>().browser_bridge);
    tauri::async_runtime::spawn_blocking(move || bridge.close_tab(&host_id, tab_id))
        .await
        .map_err(|_| "error.browser.close_failed".to_string())?
}

#[tauri::command]
pub fn browser_host_install(browser: String) -> Result<Vec<String>, String> {
    let binary = flickdash_platform::browser_host::host_binary_path()
        .ok_or_else(|| "error.browser.host_binary_missing".to_string())?;
    if !binary.is_file() {
        return Err(format!(
            "error.browser.host_binary_missing: {}",
            binary.display()
        ));
    }
    let targets: Vec<flickdash_platform::browser_host::BrowserKind> = if browser == "all" {
        flickdash_platform::browser_host::browser_host_states()
            .into_iter()
            .filter(|item| item.installed)
            .map(|item| item.browser)
            .collect()
    } else {
        let kind = flickdash_platform::browser_host::parse_browser_kind(&browser)
            .ok_or_else(|| "error.browser.unknown_browser".to_string())?;
        vec![kind]
    };
    let mut installed = Vec::new();
    for kind in targets {
        flickdash_platform::browser_host::install_host_manifest(
            kind,
            &binary,
            flickdash_platform::browser_host::DEFAULT_NATIVE_HOST_NAME,
        )
        .map_err(|error| format!("error.browser.install_failed: {error}"))?;
        installed.push(kind.as_str().to_string());
    }
    Ok(installed)
}

#[tauri::command]
pub fn browser_host_uninstall(browser: String) -> Result<bool, String> {
    let kind = flickdash_platform::browser_host::parse_browser_kind(&browser)
        .ok_or_else(|| "error.browser.unknown_browser".to_string())?;
    flickdash_platform::browser_host::remove_host_manifest(
        kind,
        flickdash_platform::browser_host::DEFAULT_NATIVE_HOST_NAME,
    )
    .map_err(|error| format!("error.browser.uninstall_failed: {error}"))
}

#[tauri::command]
pub fn browser_forget(app: tauri::AppHandle, browser: String) -> Result<Vec<String>, String> {
    use tauri::Manager;
    let kind = flickdash_platform::browser_host::parse_browser_kind(&browser)
        .ok_or_else(|| "error.browser.unknown_browser".to_string())?;
    let state = app.state::<crate::state::AppState>();
    let mut list = state.browser_bridge.forbidden_list();
    let id = kind.as_str().to_string();
    if !list.contains(&id) {
        list.push(id);
        list.sort();
    }
    state.browser_bridge.forbid(&list);
    let raw = serde_json::to_string(&list).map_err(|error| error.to_string())?;
    persist_setting(&state, FORGOTTEN_BROWSERS_SETTING, &raw)?;
    Ok(list)
}

#[tauri::command]
pub fn browser_allow(app: tauri::AppHandle, browser: String) -> Result<Vec<String>, String> {
    use tauri::Manager;
    let kind = flickdash_platform::browser_host::parse_browser_kind(&browser)
        .ok_or_else(|| "error.browser.unknown_browser".to_string())?;
    let state = app.state::<crate::state::AppState>();
    let id = kind.as_str().to_string();
    state.browser_bridge.allow(&id);
    let list = state.browser_bridge.forbidden_list();
    let raw = serde_json::to_string(&list).map_err(|error| error.to_string())?;
    persist_setting(&state, FORGOTTEN_BROWSERS_SETTING, &raw)?;
    Ok(list)
}

#[tauri::command]
pub fn browser_set_nickname(
    app: tauri::AppHandle,
    browser: String,
    nickname: String,
) -> Result<(), String> {
    use tauri::Manager;
    let kind = flickdash_platform::browser_host::parse_browser_kind(&browser)
        .ok_or_else(|| "error.browser.unknown_browser".to_string())?;
    let state = app.state::<crate::state::AppState>();
    let mut nicknames = read_nicknames(&state);
    let trimmed = nickname.trim();
    if trimmed.is_empty() {
        nicknames.remove(kind.as_str());
    } else {
        nicknames.insert(
            kind.as_str().to_string(),
            trimmed.chars().take(64).collect(),
        );
    }
    let raw = serde_json::to_string(&nicknames).map_err(|error| error.to_string())?;
    persist_setting(&state, BROWSER_NICKNAMES_SETTING, &raw)
}

#[tauri::command]
pub fn browser_set_blocked_sites(
    app: tauri::AppHandle,
    sites: Vec<String>,
) -> Result<Vec<String>, String> {
    use tauri::Manager;
    let mut normalized: Vec<String> = Vec::new();
    for raw in sites {
        if let Some(site) = flickdash_browser_bridge::normalize_site(&raw) {
            if !normalized.contains(&site) {
                normalized.push(site);
            }
        }
    }
    let state = app.state::<crate::state::AppState>();
    let raw = serde_json::to_string(&normalized).map_err(|error| error.to_string())?;
    persist_setting(&state, BLOCKED_SITES_SETTING, &raw)?;
    state.browser_bridge.set_blocked(normalized.clone());
    Ok(normalized)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bridge() -> Arc<BrowserBridge> {
        let dir = tempfile::tempdir().expect("tempdir");
        BrowserBridge::start(dir.path()).expect("start")
    }

    #[test]
    fn a_fresh_bridge_has_no_browser() {
        let bridge = bridge();
        assert!(!bridge.is_connected());
        assert!(bridge.paired().is_empty());
        assert_eq!(bridge.tabs(true).unwrap_err(), ERR_NOT_CONNECTED);
    }

    #[test]
    fn the_descriptor_is_written_into_the_data_directory() {
        let dir = tempfile::tempdir().expect("tempdir");
        let bridge = BrowserBridge::start(dir.path()).expect("start");
        let descriptor =
            flickdash_browser_bridge::read_descriptor(&dir.path().join(DESCRIPTOR_FILE))
                .expect("descriptor");
        assert!(descriptor.port > 0);
        assert_eq!(descriptor.token.len(), 64);
        drop(bridge);
    }

    #[test]
    fn a_connection_without_the_secret_is_refused() {
        let dir = tempfile::tempdir().expect("tempdir");
        let bridge = BrowserBridge::start(dir.path()).expect("start");
        let descriptor =
            flickdash_browser_bridge::read_descriptor(&dir.path().join(DESCRIPTOR_FILE))
                .expect("descriptor");
        let address = SocketAddrV4::new(Ipv4Addr::LOCALHOST, descriptor.port);
        let mut stream = TcpStream::connect(address).expect("connect");
        let message = BridgeMessage::Auth {
            token: "wrong".to_string(),
        };
        let payload = serde_json::to_vec(&message).expect("serialize");
        write_frame(&mut stream, &payload).expect("write");
        std::thread::sleep(Duration::from_millis(80));
        assert!(!bridge.is_connected());
    }

    #[test]
    fn a_connected_browser_is_listed_and_can_answer() {
        let dir = tempfile::tempdir().expect("tempdir");
        let bridge = BrowserBridge::start(dir.path()).expect("start");
        let descriptor =
            flickdash_browser_bridge::read_descriptor(&dir.path().join(DESCRIPTOR_FILE))
                .expect("descriptor");
        let address = SocketAddrV4::new(Ipv4Addr::LOCALHOST, descriptor.port);
        let mut stream = TcpStream::connect(address).expect("connect");
        let auth = serde_json::to_vec(&BridgeMessage::Auth {
            token: descriptor.token.clone(),
        })
        .expect("serialize");
        write_frame(&mut stream, &auth).expect("write");
        let hello = serde_json::to_vec(&BridgeMessage::Hello {
            browser: "chrome".to_string(),
            version: Some("120.0".to_string()),
            profile: None,
            extension_id: None,
        })
        .expect("serialize");
        write_frame(&mut stream, &hello).expect("write");
        std::thread::sleep(Duration::from_millis(120));
        assert!(bridge.is_connected());
        let paired = bridge.paired();
        assert_eq!(paired.len(), 1);
        assert_eq!(paired[0].browser, "chrome");
        assert_eq!(paired[0].version.as_deref(), Some("120.0"));

        // The browser answers the list request with one tab.
        let reader = stream.try_clone().expect("clone");
        let helper = thread::spawn(move || {
            let mut reader = reader;
            let frame = read_frame(&mut reader).ok().flatten().expect("frame");
            let request: BridgeMessage = serde_json::from_slice(&frame).expect("parse");
            let BridgeMessage::Request { id, .. } = request else {
                panic!("expected a request");
            };
            let answer = BridgeMessage::Response {
                id,
                ok: true,
                result: Some(vec![BrowserTab {
                    id: 5,
                    window_id: 1,
                    title: "Example".to_string(),
                    url: "https://example.com".to_string(),
                    active: true,
                    favicon_url: None,
                }]),
                error: None,
            };
            let payload = serde_json::to_vec(&answer).expect("serialize");
            write_frame(&mut reader, &payload).expect("write");
        });
        let entries = bridge.tabs(true).expect("tabs");
        helper.join().expect("helper");
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].tab.id, 5);
        assert_eq!(entries[0].browser, "chrome");
    }

    #[test]
    fn a_blocked_site_never_shows_up() {
        let dir = tempfile::tempdir().expect("tempdir");
        let bridge = BrowserBridge::start(dir.path()).expect("start");
        bridge.set_blocked(vec!["example.com".to_string()]);
        assert!(flickdash_browser_bridge::is_blocked_url(
            "https://example.com/",
            &["example.com".to_string()]
        ));
    }
}
