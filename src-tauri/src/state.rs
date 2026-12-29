use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;
use std::sync::{Mutex, RwLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use flickdash_core::fuzzy::Sensitivity;
#[cfg(target_os = "windows")]
use flickdash_core::host::RuntimeChild;
use flickdash_core::host::{
    HostConfig, PluginHost, RuntimeContainment, RuntimeLauncher, RuntimeSpawner,
};
use flickdash_core::index::{CommandIndex, UsageMap};
use flickdash_core::manifest::{ExtensionManifest, Platform};
use flickdash_core::model::{Command, CommandPayload, PluginMode};
use flickdash_core::protocol::BootConfig;
use flickdash_core::registry::Registry;
use flickdash_core::secrets::SecretStore;
use flickdash_core::storage::PluginStorage;
use flickdash_core::store::Store;
use flickdash_platform::FrontmostApp;

use crate::icons::{self, IconCache, IconLimiter};
use crate::oauth_host::OAuthHost;
use tauri::path::BaseDirectory;
use tauri::{AppHandle, Emitter, Manager};

#[cfg(target_os = "windows")]
struct WindowsRuntimeChild(flickdash_platform::sandbox::WindowsProcess);

#[cfg(target_os = "windows")]
impl RuntimeChild for WindowsRuntimeChild {
    fn take_stdin(&mut self) -> Option<Box<dyn std::io::Write + Send>> {
        self.0
            .take_stdin()
            .map(|handle| Box::new(handle) as Box<dyn std::io::Write + Send>)
    }

    fn take_stdout(&mut self) -> Option<Box<dyn std::io::Read + Send>> {
        self.0
            .take_stdout()
            .map(|handle| Box::new(handle) as Box<dyn std::io::Read + Send>)
    }

    fn take_stderr(&mut self) -> Option<Box<dyn std::io::Read + Send>> {
        self.0
            .take_stderr()
            .map(|handle| Box::new(handle) as Box<dyn std::io::Read + Send>)
    }

    fn kill(&mut self) -> std::io::Result<()> {
        self.0.kill()
    }

    fn wait(&mut self) -> std::io::Result<()> {
        self.0.wait()
    }

    fn try_wait(&mut self) -> std::io::Result<Option<()>> {
        self.0.try_wait()
    }
}

#[cfg(target_os = "windows")]
fn spawn_windows_runtime(launcher: &RuntimeLauncher) -> Result<Box<dyn RuntimeChild>, String> {
    let process = flickdash_platform::sandbox::spawn_windows_runtime(
        &launcher.program,
        &launcher.args,
        &launcher.read_roots,
        &launcher.local_app_data,
    )?;
    Ok(Box::new(WindowsRuntimeChild(process)))
}

pub const SESSION_TIMEOUT: Duration = Duration::from_secs(180);
pub const HOTKEY_SETTING: &str = "hotkey";
pub const SENSITIVITY_SETTING: &str = "search.sensitivity";
pub const HISTORY_SETTING: &str = "history.enabled";
pub const APPS_ENABLED_SETTING: &str = "apps.enabled";
pub const APPS_INCLUDE_SYSTEM_SETTINGS_SETTING: &str = "apps.include_system_settings";
pub const PACKAGES_PROVIDER_SETTING: &str = "packages.provider";
pub const MATERIAL_SETTING: &str = "appearance.material";
pub const THEME_SETTING: &str = "appearance";
pub const WINDOW_GAP_SETTING: &str = "window.gap";
/// Only the macOS panel keeps a remembered position, so the setting is
/// written and read there alone.
#[cfg(target_os = "macos")]
pub const PANEL_POSITIONS_SETTING: &str = "window.panel_positions";
pub const MAX_WINDOW_RESTORE_HISTORY: usize = 5;

/// The bundle identifier of the running application. It is read from the
/// Tauri configuration so test copies with a different identifier are also
/// excluded from the "previous application" lookup.
pub fn own_identifier(app: &AppHandle) -> String {
    app.config().identifier.clone()
}

/// Built-in commands always present in the index so they can be reached by
/// typing instead of only through the settings view.
pub fn builtin_commands() -> Vec<Command> {
    let mut commands = vec![
        Command::builtin(
            "settings",
            "builtin.settings.title",
            Some("builtin.settings.description".to_string()),
            vec![
                "settings".to_string(),
                "preferences".to_string(),
                "设置".to_string(),
                "偏好".to_string(),
                "打开设置".to_string(),
            ],
        ),
        Command::builtin(
            "rescan",
            "builtin.rescan.title",
            Some("builtin.rescan.description".to_string()),
            vec![
                "rescan".to_string(),
                "refresh".to_string(),
                "重新扫描".to_string(),
                "刷新".to_string(),
                "重新扫描已安装应用".to_string(),
            ],
        ),
        Command::builtin(
            "clear-history",
            "builtin.clear-history.title",
            Some("builtin.clear-history.description".to_string()),
            vec![
                "clear".to_string(),
                "history".to_string(),
                "清空".to_string(),
                "历史".to_string(),
                "清空搜索历史".to_string(),
            ],
        ),
        Command::builtin(
            "quit",
            "builtin.quit.title",
            Some("builtin.quit.description".to_string()),
            vec![
                "quit".to_string(),
                "exit".to_string(),
                "退出".to_string(),
                "退出 Flickdash".to_string(),
            ],
        ),
        Command::builtin(
            "clipboard-history",
            "builtin.clipboard-history.title",
            Some("builtin.clipboard-history.description".to_string()),
            vec![
                "clipboard".to_string(),
                "剪贴板".to_string(),
                "粘贴板".to_string(),
                "历史".to_string(),
                "查看内存剪贴板历史".to_string(),
            ],
        ),
        Command::builtin(
            "file-search",
            "builtin.file-search.title",
            Some("builtin.file-search.description".to_string()),
            vec![
                "file".to_string(),
                "files".to_string(),
                "文件".to_string(),
                "查找文件".to_string(),
                "搜索已注入清单中的文件".to_string(),
            ],
        ),
        Command::builtin(
            "import",
            "builtin.import.title",
            Some("builtin.import.description".to_string()),
            vec![
                "import".to_string(),
                "raycast".to_string(),
                "导入".to_string(),
                "迁移".to_string(),
                "从 Raycast 导出文件导入片段、链接与别名".to_string(),
            ],
        ),
        Command::builtin(
            "file-contents",
            "builtin.file-contents.title",
            Some("builtin.file-contents.description".to_string()),
            vec!["content search", "file text", "文件正文", "文档内容"]
                .into_iter()
                .map(str::to_string)
                .collect(),
        ),
        Command::builtin(
            "color-picker",
            "builtin.color-picker.title",
            Some("builtin.color-picker.description".to_string()),
            vec![
                "color picker".to_string(),
                "eyedropper".to_string(),
                "pick a color".to_string(),
                "取色".to_string(),
                "取色器".to_string(),
                "吸管".to_string(),
                "选色".to_string(),
                "拾取颜色".to_string(),
            ],
        ),
        Command::builtin(
            "screenshots",
            "builtin.screenshots.title",
            Some("builtin.screenshots.description".to_string()),
            vec!["screenshot", "ocr", "截图", "图中文字"]
                .into_iter()
                .map(str::to_string)
                .collect(),
        ),
        Command::builtin(
            "snippets",
            "builtin.snippets.title",
            Some("builtin.snippets.description".to_string()),
            vec![
                "snippet".to_string(),
                "snippets".to_string(),
                "片段".to_string(),
                "文本片段".to_string(),
                "搜索并预览文本片段".to_string(),
            ],
        ),
        Command::builtin(
            "notes",
            "builtin.notes.title",
            Some("builtin.notes.description".to_string()),
            vec![
                "note".to_string(),
                "notes".to_string(),
                "sticky".to_string(),
                "floating".to_string(),
                "便签".to_string(),
                "悬浮便签".to_string(),
                "笔记".to_string(),
            ],
        ),
        Command::builtin(
            "search-notes",
            "builtin.search-notes.title",
            Some("builtin.search-notes.description".to_string()),
            vec![
                "search notes".to_string(),
                "notes".to_string(),
                "note".to_string(),
                "搜索便签".to_string(),
                "查找便签".to_string(),
                "笔记列表".to_string(),
            ],
        ),
        Command::builtin(
            "create-note",
            "builtin.create-note.title",
            Some("builtin.create-note.description".to_string()),
            vec![
                "create note".to_string(),
                "new note".to_string(),
                "note".to_string(),
                "新建便签".to_string(),
                "创建便签".to_string(),
            ],
        ),
        Command::builtin(
            "create-daily-note",
            "builtin.create-daily-note.title",
            Some("builtin.create-daily-note.description".to_string()),
            vec![
                "daily note".to_string(),
                "create daily note".to_string(),
                "today note".to_string(),
                "每日便签".to_string(),
                "今日便签".to_string(),
                "日记".to_string(),
            ],
        ),
        Command::builtin(
            "create-quicklink",
            "builtin.create-quicklink.title",
            Some("builtin.create-quicklink.description".to_string()),
            vec![
                "create quicklink".to_string(),
                "new quicklink".to_string(),
                "quicklink".to_string(),
                "link".to_string(),
                "新建快捷链接".to_string(),
                "创建快捷链接".to_string(),
                "快速链接".to_string(),
            ],
        ),
        Command::builtin(
            "window-layout",
            "builtin.window-layout.title",
            Some("builtin.window-layout.description".to_string()),
            vec![
                "window".to_string(),
                "layout".to_string(),
                "window management".to_string(),
                "窗口".to_string(),
                "布局".to_string(),
                "窗口管理".to_string(),
                "窗口布局模拟预览与快捷键冲突检查".to_string(),
            ],
        ),
        Command::builtin(
            "bookmarks",
            "builtin.bookmarks.title",
            Some("builtin.bookmarks.description".to_string()),
            vec![
                "bookmark".to_string(),
                "bookmarks".to_string(),
                "书签".to_string(),
                "浏览器书签".to_string(),
                "零扩展搜索本地浏览器书签".to_string(),
            ],
        ),
        Command::builtin(
            "search-windows",
            "builtin.search-windows.title",
            Some("builtin.search-windows.description".to_string()),
            vec!["find windows", "switch window", "搜索窗口", "切换窗口"]
                .into_iter()
                .map(str::to_string)
                .collect(),
        ),
        Command::builtin(
            "workspaces",
            "builtin.workspaces.title",
            Some("builtin.workspaces.description".to_string()),
            vec!["workspace", "restore layout", "工作区", "保存当前布局"]
                .into_iter()
                .map(str::to_string)
                .collect(),
        ),
        Command::builtin(
            "browser",
            "builtin.browser.title",
            Some("builtin.browser.description".to_string()),
            vec![
                "browser".to_string(),
                "tabs".to_string(),
                "tab".to_string(),
                "chrome".to_string(),
                "firefox".to_string(),
                "edge".to_string(),
                "浏览器".to_string(),
                "标签页".to_string(),
                "搜索标签页".to_string(),
            ],
        ),
        Command::builtin(
            "install-browser-extension",
            "builtin.install-browser-extension.title",
            Some("builtin.install-browser-extension.description".to_string()),
            vec![
                "browser".to_string(),
                "extension".to_string(),
                "companion".to_string(),
                "install".to_string(),
                "浏览器扩展".to_string(),
                "安装浏览器扩展".to_string(),
            ],
        ),
        Command::builtin(
            "store",
            "builtin.store.title",
            Some("builtin.store.description".to_string()),
            vec![
                "store".to_string(),
                "extensions".to_string(),
                "商店".to_string(),
                "扩展商店".to_string(),
            ],
        ),
        Command::builtin(
            "emoji",
            "builtin.emoji.title",
            Some("builtin.emoji.description".to_string()),
            vec![
                "emoji".to_string(),
                "symbol".to_string(),
                "symbols".to_string(),
                "emoticon".to_string(),
                "表情".to_string(),
                "符号".to_string(),
                "特殊字符".to_string(),
                "颜文字".to_string(),
            ],
        ),
        #[cfg(target_os = "macos")]
        Command::builtin(
            "apple-shortcuts",
            "builtin.apple-shortcuts.title",
            Some("builtin.apple-shortcuts.description".to_string()),
            vec![
                "shortcuts".to_string(),
                "apple shortcuts".to_string(),
                "siri".to_string(),
                "automation".to_string(),
                "快捷指令".to_string(),
                "苹果快捷指令".to_string(),
                "自动化".to_string(),
            ],
        ),
        #[cfg(target_os = "windows")]
        Command::builtin(
            "powertoys",
            "builtin.powertoys.title",
            Some("builtin.powertoys.description".to_string()),
            vec![
                "powertoys".to_string(),
                "light switch".to_string(),
                "theme".to_string(),
                "dark mode".to_string(),
                "light mode".to_string(),
                "awake".to_string(),
                "微软工具".to_string(),
                "深浅色".to_string(),
                "自动切换".to_string(),
            ],
        ),
        Command::builtin(
            "kill-process",
            "builtin.kill-process.title",
            Some("builtin.kill-process.description".to_string()),
            vec![
                "kill".to_string(),
                "process".to_string(),
                "task".to_string(),
                "force quit".to_string(),
                "结束进程".to_string(),
                "杀死进程".to_string(),
                "强制退出".to_string(),
            ],
        ),
        Command::builtin(
            "system-monitor",
            "builtin.system-monitor.title",
            Some("builtin.system-monitor.description".to_string()),
            vec![
                "monitor".to_string(),
                "system monitor".to_string(),
                "cpu".to_string(),
                "memory".to_string(),
                "disk".to_string(),
                "activity monitor".to_string(),
                "系统监控".to_string(),
                "活动监视器".to_string(),
                "内存使用".to_string(),
                "cpu占用".to_string(),
            ],
        ),
        Command::builtin(
            "uninstall-app",
            "builtin.uninstall-app.title",
            Some("builtin.uninstall-app.description".to_string()),
            vec![
                "uninstall".to_string(),
                "remove app".to_string(),
                "delete app".to_string(),
                "trash".to_string(),
                "卸载".to_string(),
                "卸载应用".to_string(),
                "删除应用".to_string(),
                "移到废纸篓".to_string(),
            ],
        ),
        Command::builtin(
            "packages",
            "builtin.packages.title",
            Some("builtin.packages.description".to_string()),
            vec![
                "packages".to_string(),
                "package manager".to_string(),
                "package update".to_string(),
                "outdated".to_string(),
                "upgrade".to_string(),
                "brew".to_string(),
                "homebrew".to_string(),
                "winget".to_string(),
                "scoop".to_string(),
                "choco".to_string(),
                "包管理".to_string(),
                "包管理器".to_string(),
                "软件包".to_string(),
                "包更新".to_string(),
                "包升级".to_string(),
                "软件更新".to_string(),
                "失效包".to_string(),
            ],
        ),
        Command::builtin(
            "system.lock-screen",
            "builtin.system.lock-screen.title",
            Some("builtin.system.lock-screen.description".to_string()),
            vec![
                "lock".to_string(),
                "lock screen".to_string(),
                "system".to_string(),
                "锁屏".to_string(),
                "锁定屏幕".to_string(),
            ],
        ),
        Command::builtin(
            "system.sleep",
            "builtin.system.sleep.title",
            Some("builtin.system.sleep.description".to_string()),
            vec![
                "sleep".to_string(),
                "system".to_string(),
                "睡眠".to_string(),
                "休眠".to_string(),
            ],
        ),
        Command::builtin(
            "system.restart",
            "builtin.system.restart.title",
            Some("builtin.system.restart.description".to_string()),
            vec![
                "restart".to_string(),
                "reboot".to_string(),
                "system".to_string(),
                "重启".to_string(),
                "重新启动".to_string(),
            ],
        ),
        Command::builtin(
            "system.shut-down",
            "builtin.system.shut-down.title",
            Some("builtin.system.shut-down.description".to_string()),
            vec![
                "shut down".to_string(),
                "shutdown".to_string(),
                "power off".to_string(),
                "system".to_string(),
                "关机".to_string(),
                "关闭电脑".to_string(),
            ],
        ),
        Command::builtin(
            "system.log-out",
            "builtin.system.log-out.title",
            Some("builtin.system.log-out.description".to_string()),
            vec![
                "log out".to_string(),
                "logout".to_string(),
                "sign out".to_string(),
                "system".to_string(),
                "退出登录".to_string(),
                "注销".to_string(),
            ],
        ),
        Command::builtin(
            "system.screensaver",
            "builtin.system.screensaver.title",
            Some("builtin.system.screensaver.description".to_string()),
            vec![
                "screensaver".to_string(),
                "screen saver".to_string(),
                "system".to_string(),
                "屏保".to_string(),
                "屏幕保护".to_string(),
            ],
        ),
        Command::builtin(
            "system.toggle-appearance",
            "builtin.system.toggle-appearance.title",
            Some("builtin.system.toggle-appearance.description".to_string()),
            vec![
                "appearance".to_string(),
                "theme".to_string(),
                "dark mode".to_string(),
                "light mode".to_string(),
                "外观".to_string(),
                "深色".to_string(),
                "浅色".to_string(),
                "切换外观".to_string(),
            ],
        ),
        Command::builtin(
            "system.empty-trash",
            "builtin.system.empty-trash.title",
            Some("builtin.system.empty-trash.description".to_string()),
            vec![
                "trash".to_string(),
                "empty trash".to_string(),
                "bin".to_string(),
                "废纸篓".to_string(),
                "回收站".to_string(),
                "清空废纸篓".to_string(),
            ],
        ),
    ];
    commands.extend(crate::window_bridge::window_layout_builtin_commands());
    commands.extend(crate::scripts::script_commands());
    commands
}

pub struct IndexedHost {
    host: PluginHost,
    index: Arc<RwLock<CommandIndex>>,
    sessions: Mutex<Vec<String>>,
}

impl std::ops::Deref for IndexedHost {
    type Target = PluginHost;

    fn deref(&self) -> &PluginHost {
        &self.host
    }
}

impl IndexedHost {
    pub(crate) fn start_session(
        &self,
        state: &AppState,
        extension: &str,
        entry: &str,
        mode: PluginMode,
        mut context: serde_json::Value,
    ) -> Result<String, String> {
        let _operation = state
            .plugin_lifecycle
            .lock()
            .map_err(|_| "error.plugin.unavailable")?;
        let index = self.index.read().map_err(|_| "index is poisoned")?;
        if !index.commands().iter().any(|command| {
            matches!(&command.payload,
            CommandPayload::Plugin { extension: name, entry: path, mode: kind, .. }
                if name == extension && path == entry && *kind == mode)
        }) {
            return Err("plugin command is disabled or unavailable".into());
        }
        drop(index);
        let store = Store::open(&state.data_dir.join("flickdash.sqlite3"))
            .map_err(|_| "error.database.unavailable")?;
        let root = Path::new(entry)
            .parent()
            .ok_or("error.plugin.invalid_entry")?;
        crate::plugin::check_trusted_root(state, &store, extension, root)?;
        // The entry of a command is `<root>/<command>.js`, so the name of the
        // command — and with it the fields it declares itself — is known here.
        let command = Path::new(entry)
            .file_stem()
            .and_then(|stem| stem.to_str())
            .filter(|stem| !stem.is_empty());
        context["preferences"] = crate::preferences::resolve_for_runtime(
            &store,
            state.secret_store.as_ref(),
            extension,
            root,
            command,
        )?;
        if context.get("extensionVersion").is_none() {
            if let Ok(raw) = std::fs::read_to_string(root.join("package.json")) {
                if let Ok(manifest) = serde_json::from_str::<serde_json::Value>(&raw) {
                    if let Some(version) = manifest.get("version").and_then(|value| value.as_str())
                    {
                        context["extensionVersion"] =
                            serde_json::Value::String(version.to_string());
                    }
                }
            }
        }
        if context.get("appearance").is_none() {
            let appearance = match store.get_setting(THEME_SETTING).ok().flatten().as_deref() {
                Some("light") => "light",
                _ => "dark",
            };
            context["appearance"] = serde_json::Value::String(appearance.to_string());
        }
        if context.get("commandMode").is_none() {
            let mode_name = match mode {
                PluginMode::View => "view",
                PluginMode::NoView => "no-view",
                PluginMode::MenuBar => "menu-bar",
            };
            context["commandMode"] = serde_json::Value::String(mode_name.to_string());
        }
        if context.get("commandName").is_none() {
            if let Some(name) = command {
                context["commandName"] = serde_json::Value::String(name.to_string());
            }
        }
        if context.get("extension").is_none() {
            context["extension"] = serde_json::Value::String(extension.to_string());
        }
        if context.get("locale").is_none() {
            if let Ok(Some(locale)) = store.get_setting(crate::tray::LOCALE_SETTING) {
                if !locale.trim().is_empty() {
                    context["locale"] = serde_json::Value::String(locale);
                }
            }
        }
        drop(store);
        let mut sessions = self.sessions.lock().map_err(|_| "sessions are poisoned")?;
        sessions.retain(|id| self.host.has_session(id));
        let id = self
            .host
            .start_session(extension, entry, mode, context)
            .map_err(|error| error.to_string())?;
        sessions.push(id.clone());
        Ok(id)
    }

    pub(crate) fn stop_extension(&self, extension: &str) -> Vec<String> {
        let mut stopped = Vec::new();
        if let Ok(mut sessions) = self.sessions.lock() {
            sessions.retain(|id| {
                let matches = self
                    .host
                    .session_extension(id)
                    .map(|name| name.eq_ignore_ascii_case(extension))
                    .unwrap_or(false);
                if matches {
                    let _ = self.host.stop_session(id);
                    stopped.push(id.clone());
                    false
                } else {
                    self.host.has_session(id)
                }
            });
        }
        stopped
    }
}

pub struct AppState {
    pub store: Mutex<Store>,
    pub index: Arc<RwLock<CommandIndex>>,
    pub usage: RwLock<UsageMap>,
    pub sensitivity: RwLock<Sensitivity>,
    pub plugin_host: IndexedHost,
    pub network_calls: crate::network::NetworkCalls,
    pub data_dir: PathBuf,
    pub plugin_storage: PluginStorage,
    pub plugin_dir: PathBuf,
    pub runtime_path: PathBuf,
    pub active_session: Mutex<Option<String>>,
    pub previous_app: Mutex<Option<FrontmostApp>>,
    pub plugin_lifecycle: Mutex<()>,
    pub pending_system: Mutex<Option<crate::commands::PendingSystem>>,
    pub previous_pid: Mutex<Option<u32>>,
    pub paste_window: Mutex<Option<(u64, u32, u64)>>,
    pub last_window_rects: Mutex<HashMap<u64, Vec<flickdash_platform::window_ops::WindowRect>>>,
    pub previous_input_focused: AtomicBool,
    pub shown_at: Mutex<Option<Instant>>,
    /// Set in the global shortcut callback. It is the start of the latency
    /// measurement: everything from the key press until the web view input is
    /// actually able to receive text.
    pub hotkey_pressed_at: Mutex<Option<Instant>>,
    /// Set when the window reported focus at least once after the last show.
    /// A blur that arrives before that is an activation race, not the user
    /// switching away, and must not hide the panel.
    pub focused_since_show: std::sync::atomic::AtomicBool,
    /// Set by the web view while the panel is in a state where losing the
    /// keyboard focus must not dismiss it: the user is typing, or the
    /// settings are open and a path has to be copied from another app.
    /// A blur while this is set keeps the panel on screen.
    pub keep_alive: std::sync::atomic::AtomicBool,
    /// Number of in-process native OS file/folder pickers currently open.
    /// While non-zero, focus loss on the main launcher panel is not a
    /// dismissal.
    pub native_dialog_depth: AtomicUsize,
    /// Marks when the native side asked the window to take focus. Latency
    /// reporting waits until the web view actually owns keyboard focus.
    pub focus_wait_started_at: Mutex<Option<Instant>>,
    /// Set right after the "shown" event was emitted, so the delay between the
    /// native side and the web view can be measured separately.
    pub emitted_at: Mutex<Option<Instant>>,
    /// Monotonic id of the current show. Every panel reveal gets a new id so a
    /// late readiness report from an earlier show can be rejected.
    pub show_generation: AtomicU64,
    /// The show id whose readiness was already recorded. One sample per show.
    pub ready_generation: Mutex<Option<u64>>,
    /// Number of shows where the input never became ready in time.
    pub ready_failures: AtomicU64,
    /// Milliseconds between the global shortcut being pressed and the web view
    /// reporting that the input is ready.
    pub last_ready_ms: Mutex<Option<f64>>,
    pub hotkey_error: Mutex<Option<String>>,
    /// Application icons rendered as data URLs, keyed by command id. The
    /// cache is bounded and merges requests that are already running.
    pub icon_cache: IconCache,
    /// Limits how many icons are extracted at the same time.
    pub icon_limiter: Arc<IconLimiter>,
    /// The shortcut that is currently registered with the system. It is
    /// separate from the stored value, so a shortcut that failed to
    /// register is not reported as active.
    pub registered_hotkey: Mutex<Option<String>>,
    /// The highest plugin session number that was started. A late event of
    /// an older session is ignored.
    pub session_order: AtomicU64,
    /// The material that is in effect.
    pub material_status: Mutex<Option<crate::material::MaterialStatus>>,
    /// When set (`FLICKDASH_CLIPBOARD=memory`), clipboard writes stay in
    /// memory so automated checks never touch the real clipboard.
    pub simulated_clipboard: bool,
    pub clipboard_mirror: Mutex<String>,
    /// Set when the user asked the launcher to quit. It distinguishes an
    /// explicit quit from the termination macOS requests once the only window
    /// is hidden.
    pub quitting: AtomicBool,
    /// The credential store that holds the secrets of the extensions.
    ///
    /// The default backend keeps everything in process memory, so a secret
    /// never reaches the disk and never leaves the machine. A system
    /// keychain backend is only used when one is configured and reports
    /// itself as supported.
    pub secret_store: Arc<dyn SecretStore>,
    /// One OAuth coordinator per extension.
    ///
    /// The map is keyed by extension id, so two extensions never share a
    /// flow and a token of one extension is invisible to another.
    pub oauth_hosts: Mutex<HashMap<String, OAuthHost>>,
    /// The application the host reports as being in front.
    ///
    /// A test sets this to a fixed value, so the capability can be checked
    /// without moving the focus of the machine.
    pub frontmost_override: Mutex<Option<FrontmostApp>>,
    /// How many commands a plugin session has launched.
    ///
    /// The counter is what keeps two plugins that launch each other from
    /// spinning forever.
    pub launch_depth: Mutex<HashMap<String, u16>>,
    /// In-memory browser tab session bridge shared across plugin calls.
    /// Tabs are never persisted or logged.
    pub browser_tabs: crate::browser_tabs::BrowserTabSession,
    /// The loopback bridge the browsers talk to.
    pub browser_bridge: Arc<crate::browser_bridge::BrowserBridge>,
}

/// RAII guard that keeps the launcher panel from dismissing on blur while a
/// native OS file/folder dialog opened by this process is on screen.
pub struct NativeDialogGuard {
    app: AppHandle,
}

impl NativeDialogGuard {
    pub fn acquire(app: &AppHandle) -> Self {
        app.state::<AppState>()
            .native_dialog_depth
            .fetch_add(1, Ordering::SeqCst);
        Self { app: app.clone() }
    }
}

impl Drop for NativeDialogGuard {
    fn drop(&mut self) {
        let previous = self
            .app
            .state::<AppState>()
            .native_dialog_depth
            .fetch_sub(1, Ordering::SeqCst);
        if previous == 1 {
            crate::on_native_dialog_closed(&self.app);
        }
    }
}

pub fn now_seconds() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|value| value.as_secs() as i64)
        .unwrap_or(0)
}

fn system_locale() -> String {
    for key in ["LC_ALL", "LC_MESSAGES", "LANG"] {
        if let Ok(value) = std::env::var(key) {
            if value.to_ascii_lowercase().contains("zh") {
                return "zh-CN".to_string();
            }
        }
    }
    "en".to_string()
}

/// Opens the database.
///
/// Only a file that is confirmed to be corrupt is recovered. A locked or a
/// read-only database is reported as an error and left exactly where it is,
/// and a failed backup stops the start with a clear message instead of
/// losing the user's settings.
fn open_store(data_dir: &Path) -> Result<Store, String> {
    let path = data_dir.join("flickdash.sqlite3");
    match flickdash_core::recovery::open_recovering(&path) {
        Ok((store, flickdash_core::store::OpenOutcome::Opened)) => Ok(store),
        Ok((store, flickdash_core::store::OpenOutcome::Recovered { backup })) => {
            eprintln!(
                "flickdash: the database was damaged and has been backed up to {}",
                backup.display()
            );
            Ok(store)
        }
        Err(error) => Err(format!("error.database.open_failed: {error}")),
    }
}

pub fn hotkey_spec(app: &AppHandle) -> String {
    let state = app.state::<AppState>();
    state
        .store
        .lock()
        .ok()
        .and_then(|store| store.get_setting(HOTKEY_SETTING).ok().flatten())
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| crate::DEFAULT_HOTKEY.to_string())
}

/// The number of a plugin session.
///
/// The plugin host hands out the numbers in the order the sessions are
/// started, so the number tells whether an event belongs to the newest
/// session or to an older one that finished late.
pub fn session_number(session_id: &str) -> Option<u64> {
    session_id
        .strip_prefix('s')
        .and_then(|value| value.parse().ok())
}

/// Remembers the newest plugin session.
pub fn note_session(app: &AppHandle, session_id: &str) {
    let Some(number) = session_number(session_id) else {
        return;
    };
    let state = app.state::<AppState>();
    state
        .session_order
        .fetch_max(number, std::sync::atomic::Ordering::SeqCst);
}

/// True when an event of this session still belongs to the newest session.
///
/// A late event of an older session must not change the interface: it would
/// replace the tree of the session the user is looking at.
pub fn session_is_current(state: &AppState, session_id: &str) -> bool {
    session_is_current_number(&state.session_order, session_id)
}

/// The same decision, without the application state.
///
/// A session that starts later becomes the current one, and every event of
/// an older session is refused from then on.
pub fn session_is_current_number(order: &AtomicU64, session_id: &str) -> bool {
    let Some(number) = session_number(session_id) else {
        return false;
    };
    let current = order.load(std::sync::atomic::Ordering::SeqCst);
    if number < current {
        return false;
    }
    if number > current {
        order.store(number, std::sync::atomic::Ordering::SeqCst);
    }
    true
}

/// Records the shortcut that is registered with the system.
///
/// The stored value and the registered value are kept apart: a shortcut
/// that could not be registered is stored but not active, and the interface
/// has to show that difference.
pub fn set_registered_hotkey(app: &AppHandle, spec: Option<String>) {
    let state = app.state::<AppState>();
    if let Ok(mut guard) = state.registered_hotkey.lock() {
        *guard = spec;
    };
}

/// The shortcut that is registered with the system, when there is one.
pub fn registered_hotkey(app: &AppHandle) -> Option<String> {
    let state = app.state::<AppState>();
    state
        .registered_hotkey
        .lock()
        .ok()
        .and_then(|guard| guard.clone())
}

pub fn set_hotkey_spec(app: &AppHandle, spec: &str) -> Result<(), String> {
    let state = app.state::<AppState>();
    let store = state
        .store
        .lock()
        .map_err(|_| "store is poisoned".to_string())?;
    store
        .set_setting(HOTKEY_SETTING, spec)
        .map_err(|error| error.to_string())
}

fn resolve_runtime_path(app: &AppHandle) -> PathBuf {
    if let Some(value) = std::env::var_os("FLICKDASH_RUNTIME_PATH") {
        return PathBuf::from(value);
    }
    if let Ok(resource) = app
        .path()
        .resolve("plugin-runtime/runtime.cjs", BaseDirectory::Resource)
    {
        if resource.exists() {
            return resource;
        }
    }
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../plugin-runtime/dist/runtime.cjs")
}

fn plugin_commands(directory: &Path) -> Vec<Command> {
    let Ok(entries) = std::fs::read_dir(directory) else {
        return Vec::new();
    };
    let mut commands = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(path.join("package.json")) else {
            continue;
        };
        let Ok(manifest) = ExtensionManifest::parse(&text) else {
            continue;
        };
        for command in manifest.available_commands(Platform::current()) {
            let Ok(mode) = manifest.command_mode(command) else {
                continue;
            };
            if mode == PluginMode::MenuBar {
                continue;
            }
            let Ok(entry_path) = manifest.entry_path(&path, command) else {
                continue;
            };
            if !entry_path.is_file() {
                continue;
            }
            commands.push(Command::plugin(
                manifest.name.clone(),
                command.name.clone(),
                entry_path.to_string_lossy().to_string(),
                mode,
                command
                    .title
                    .clone()
                    .unwrap_or_else(|| command.name.clone()),
                Some(manifest.display_title().to_string()),
                command.keywords.clone(),
            ));
        }
    }
    commands
}

impl AppState {
    pub fn initialize(app: &AppHandle) -> Result<Self, String> {
        let data_dir = match std::env::var_os("FLICKDASH_DATA_DIR") {
            Some(path) => PathBuf::from(path),
            None => app
                .path()
                .app_data_dir()
                .map_err(|error| error.to_string())?,
        };
        std::fs::create_dir_all(&data_dir).map_err(|error| error.to_string())?;
        let store = open_store(&data_dir)?;

        let sensitivity = match store
            .get_setting(SENSITIVITY_SETTING)
            .ok()
            .flatten()
            .as_deref()
        {
            Some("low") => Sensitivity::Low,
            Some("high") => Sensitivity::High,
            _ => Sensitivity::Medium,
        };

        let plugin_dir = std::env::var_os("FLICKDASH_PLUGIN_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| data_dir.join("plugins"));
        let runtime_path = resolve_runtime_path(app);
        let node_path = std::env::var_os("FLICKDASH_NODE")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                crate::node::resolve().unwrap_or_else(|| {
                    PathBuf::from(if cfg!(target_os = "windows") {
                        "node.exe"
                    } else {
                        "node"
                    })
                })
            });

        let usage = store.usage().unwrap_or_default();
        let cached = store.load_command_cache("app").unwrap_or_default();

        // The bridge to the browsers is opened before the state is built, so
        // a browser that is already running can pair as soon as the app is
        // ready.
        let browser_bridge = match crate::browser_bridge::BrowserBridge::start(&data_dir) {
            Ok(bridge) => {
                if let Ok(Some(raw)) =
                    store.get_setting(crate::browser_bridge::BLOCKED_SITES_SETTING)
                {
                    bridge.set_blocked(crate::browser_bridge::parse_string_list(&raw));
                }
                if let Ok(Some(raw)) =
                    store.get_setting(crate::browser_bridge::FORGOTTEN_BROWSERS_SETTING)
                {
                    bridge.forbid(&crate::browser_bridge::parse_string_list(&raw));
                }
                bridge
            }
            Err(error) => {
                eprintln!("flickdash: the browser bridge did not start: {error}");
                crate::browser_bridge::BrowserBridge::closed()
            }
        };

        let runtime_parent = runtime_path.parent().map(Path::to_path_buf);
        let mut read_roots = vec![plugin_dir.clone(), data_dir.join("plugins")];
        if let Some(parent) = runtime_parent {
            read_roots.push(parent);
        }
        let launcher =
            flickdash_platform::sandbox::runtime_sandbox(&node_path, &runtime_path, &read_roots)
                .map(|sandbox| RuntimeLauncher {
                    program: sandbox.program,
                    args: sandbox.args,
                    read_roots: read_roots.clone(),
                    #[cfg(windows)]
                    local_app_data: data_dir.join("runtime-local-app-data"),
                });
        #[cfg(target_os = "windows")]
        let spawner: Option<RuntimeSpawner> = if flickdash_platform::sandbox::sandbox_enabled(
            std::env::var("FLICKDASH_PLUGIN_SANDBOX").ok().as_deref(),
        ) {
            Some(spawn_windows_runtime)
        } else {
            None
        };
        #[cfg(target_os = "windows")]
        let containment: Option<RuntimeContainment> = None;
        #[cfg(not(target_os = "windows"))]
        let spawner: Option<RuntimeSpawner> = None;
        #[cfg(not(target_os = "windows"))]
        let containment: Option<RuntimeContainment> =
            Some(flickdash_platform::sandbox::runtime_containment);

        let plugin_host = PluginHost::new(HostConfig {
            node_path,
            runtime_path: runtime_path.clone(),
            session_timeout: SESSION_TIMEOUT,
            boot: BootConfig {
                platform: Platform::current().manifest_name().to_string(),
                locale: system_locale(),
                app_version: env!("CARGO_PKG_VERSION").into(),
                data_dir: Some(data_dir.to_string_lossy().to_string()),
            },
            launcher,
            containment,
            spawner,
        });

        let index = Arc::new(RwLock::new(CommandIndex::new(cached)));
        Ok(AppState {
            store: Mutex::new(store),
            index: index.clone(),
            usage: RwLock::new(usage),
            sensitivity: RwLock::new(sensitivity),
            plugin_host: IndexedHost {
                host: plugin_host,
                index,
                sessions: Mutex::new(Vec::new()),
            },
            network_calls: crate::network::NetworkCalls::new(),
            plugin_storage: PluginStorage::new(data_dir.join("plugin-storage")),
            data_dir,
            plugin_dir,
            runtime_path,
            active_session: Mutex::new(None),
            previous_app: Mutex::new(None),
            plugin_lifecycle: Mutex::new(()),
            pending_system: Mutex::new(None),
            previous_pid: Mutex::new(None),
            paste_window: Mutex::new(None),
            last_window_rects: Mutex::new(HashMap::new()),
            previous_input_focused: AtomicBool::new(false),
            shown_at: Mutex::new(None),
            hotkey_pressed_at: Mutex::new(None),
            focused_since_show: AtomicBool::new(false),
            keep_alive: AtomicBool::new(false),
            native_dialog_depth: AtomicUsize::new(0),
            focus_wait_started_at: Mutex::new(None),
            emitted_at: Mutex::new(None),
            show_generation: AtomicU64::new(0),
            ready_generation: Mutex::new(None),
            ready_failures: AtomicU64::new(0),
            last_ready_ms: Mutex::new(None),
            hotkey_error: Mutex::new(None),
            icon_cache: IconCache::new(),
            icon_limiter: Arc::new(IconLimiter::new(icons::ICON_CONCURRENCY)),
            registered_hotkey: Mutex::new(None),
            session_order: AtomicU64::new(0),
            material_status: Mutex::new(None),
            simulated_clipboard: std::env::var("FLICKDASH_CLIPBOARD")
                .map(|value| value == "memory")
                .unwrap_or(false),
            clipboard_mirror: Mutex::new(String::new()),
            quitting: AtomicBool::new(false),
            secret_store: Arc::new(crate::secret_backend::KeyringSecretStore::open_configured()),
            oauth_hosts: Mutex::new(HashMap::new()),
            frontmost_override: Mutex::new(None),
            launch_depth: Mutex::new(HashMap::new()),
            browser_tabs: crate::browser_tabs::BrowserTabSession::new(),
            browser_bridge,
        })
    }
}

/// Rebuilds the command index.
///
/// The scan only collects platform data. The user data (quick links and
/// aliases) is read after the scan and merged into the published index, so a
/// link or an alias that was changed while the scan was running is never
/// overwritten by an old snapshot.
///
/// A quick link with an invalid target is kept in the database so the user
/// can correct it, but it is not put into the index: it must not show up in
/// the list and it must not reach the operating system.
pub fn rebuild_index(app: &AppHandle) -> Result<usize, String> {
    let state = app.state::<AppState>();
    let mut app_commands = Vec::new();
    if state.simulated_clipboard && crate::selftest::isolated_data_requested() {
        let path = state.data_dir.join(crate::selftest::FIXTURE_APP_NAME);
        app_commands.push(Command::app(
            path.to_string_lossy(),
            Some(crate::selftest::FIXTURE_APP_ID.into()),
            crate::selftest::FIXTURE_APP_NAME,
        ));
    } else {
        let include_system_settings = state
            .store
            .lock()
            .ok()
            .and_then(|store| {
                store
                    .get_setting(APPS_INCLUDE_SYSTEM_SETTINGS_SETTING)
                    .ok()
                    .flatten()
            })
            .is_some_and(|value| value == "true");
        let mut seen = HashSet::new();
        for entry in flickdash_platform::scan_applications_with_options(include_system_settings) {
            let command = Command::app(entry.path, entry.bundle_id, entry.title)
                .with_keywords(entry.keywords);
            if seen.insert(command.id.clone()) {
                app_commands.push(command);
            }
        }
    }
    let _operation = state
        .plugin_lifecycle
        .lock()
        .map_err(|_| "error.plugin.unavailable")?;
    let mut extras = builtin_commands();
    let registry_store = Store::open(&state.data_dir.join("flickdash.sqlite3"))
        .map_err(|_| "error.database.unavailable")?;
    let store = &registry_store;
    let registry = Registry {
        store,
        data: &state.data_dir,
    };
    extras.extend(registry.commands().map_err(|error| error.to_string())?);
    if state.plugin_dir != state.data_dir.join("plugins") {
        let managed = store.plugins().map_err(|error| error.to_string())?;
        extras.extend(
            plugin_commands(&state.plugin_dir)
                .into_iter()
                .filter(|command| {
                    matches!(&command.payload, CommandPayload::Plugin { extension, .. }
                if !managed.iter().any(|plugin| plugin.id.eq_ignore_ascii_case(extension)))
                }),
        );
    }

    registry_store
        .replace_command_cache("app", &app_commands, now_seconds())
        .map_err(|_| "error.save_failed")?;
    let store = state
        .store
        .lock()
        .map_err(|_| "error.database.unavailable")?;
    // One lock for the whole user data: the links and the aliases are read
    // from the same snapshot.
    let (links, aliases) = {
        let links = store.links().map_err(|error| error.to_string())?;
        let aliases = store.aliases().map_err(|error| error.to_string())?;
        (links, aliases)
    };
    let commands = merge_commands(app_commands, extras, &links);
    let count = commands.len();
    {
        let mut index = state
            .index
            .write()
            .map_err(|_| "index is poisoned".to_string())?;
        index.replace(commands);
        index.set_aliases(&alias_map(&aliases));
    }
    drop(store);
    // An application may have updated its icon, and a command id that
    // disappeared must never answer from the cache again. Drop the cached
    // icons before the front end learns about the new index, so a
    // re-request cannot race the invalidation.
    state.icon_cache.invalidate();
    let _ = app.emit("launcher://index-updated", count);
    Ok(count)
}

/// Merges the platform scan with the user data into the command list.
///
/// The scan only produces the platform commands. The user data is read
/// after the scan, so a link that was added, changed or removed while the
/// scan was running is never overwritten by an old snapshot.
///
/// A quick link with an invalid target is kept in the database so the user
/// can correct it, but it is not put into the index: it must not show up in
/// the list and it must not reach the operating system.
pub fn merge_commands(
    app_commands: Vec<Command>,
    extras: Vec<Command>,
    links: &[flickdash_core::store::QuickLink],
) -> Vec<Command> {
    let mut seen = HashSet::new();
    let mut commands = Vec::new();
    for command in app_commands
        .into_iter()
        .chain(extras)
        .chain(links.iter().filter_map(|link| {
            if !flickdash_core::link::is_valid(&link.target) {
                None
            } else {
                Some(Command::link(
                    link.id.clone(),
                    link.title.clone(),
                    link.target.clone(),
                    vec![link.target.clone()],
                ))
            }
        }))
    {
        if seen.insert(command.id.clone()) {
            commands.push(command);
        }
    }
    commands
}

/// Groups the stored aliases by the command they belong to.
pub fn alias_map(aliases: &[flickdash_core::store::AliasEntry]) -> HashMap<String, Vec<String>> {
    let mut map: HashMap<String, Vec<String>> = HashMap::new();
    for entry in aliases {
        let list = map.entry(entry.command_id.clone()).or_default();
        if !list.iter().any(|value| value == &entry.alias) {
            list.push(entry.alias.clone());
        }
    }
    map
}

/// Publishes the stored aliases into the live index.
///
/// The aliases are read in one go and written to the index in one go, so a
/// renamed alias never stays behind and a removed alias never lingers.
pub fn refresh_aliases(app: &AppHandle) -> Result<(), String> {
    let state = app.state::<AppState>();
    let aliases = {
        let store = state
            .store
            .lock()
            .map_err(|_| "store is poisoned".to_string())?;
        store.aliases().map_err(|error| error.to_string())?
    };
    let map = alias_map(&aliases);
    let mut index = state
        .index
        .write()
        .map_err(|_| "index is poisoned".to_string())?;
    index.set_aliases(&map);
    Ok(())
}

/// Adds a quick link to the live index so it takes part in matching right
/// away. A link with an invalid target is refused.
pub fn insert_link(app: &AppHandle, link: &flickdash_core::store::QuickLink) -> Result<(), String> {
    let target =
        flickdash_core::link::validate_target(&link.target).map_err(|error| error.to_string())?;
    let state = app.state::<AppState>();
    let mut index = state
        .index
        .write()
        .map_err(|_| "index is poisoned".to_string())?;
    let mut command = Command::link(
        link.id.clone(),
        link.title.clone(),
        target,
        vec![link.target.clone()],
    );
    // A rename must not drop the aliases the user attached to the link.
    command.aliases = index
        .find(&link.id)
        .map(|existing| existing.aliases.clone())
        .unwrap_or_default();
    index.upsert(command);
    Ok(())
}

/// Removes a quick link from the live index.
pub fn remove_link(app: &AppHandle, id: &str) -> Result<(), String> {
    let state = app.state::<AppState>();
    let mut index = state
        .index
        .write()
        .map_err(|_| "index is poisoned".to_string())?;
    index.remove(id);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn link(id: &str, target: &str) -> flickdash_core::store::QuickLink {
        flickdash_core::store::QuickLink {
            id: id.to_string(),
            title: id.to_string(),
            target: target.to_string(),
            created_at: 0,
        }
    }

    #[test]
    fn a_link_that_was_added_during_the_scan_is_merged_in() {
        let apps = vec![Command::app("/Applications/One.app", None, "One")];
        let links = vec![link("link:1", "https://example.com")];
        let commands = merge_commands(apps, Vec::new(), &links);
        assert!(commands.iter().any(|command| command.id == "link:1"));
    }

    #[test]
    fn a_link_that_was_removed_during_the_scan_stays_removed() {
        let apps = vec![Command::app("/Applications/One.app", None, "One")];
        let commands = merge_commands(apps, Vec::new(), &[]);
        assert!(!commands.iter().any(|command| command.id == "link:1"));
    }

    #[test]
    fn an_invalid_link_is_not_part_of_the_index() {
        let links = vec![
            link("link:good", "https://example.com"),
            link("link:bad", "https://user:secret@example.com"),
        ];
        let commands = merge_commands(Vec::new(), Vec::new(), &links);
        assert!(commands.iter().any(|command| command.id == "link:good"));
        assert!(!commands.iter().any(|command| command.id == "link:bad"));
    }

    #[test]
    fn the_same_command_is_only_merged_once() {
        let apps = vec![Command::app("/Applications/One.app", None, "One")];
        let extras = vec![Command::app("/Applications/One.app", None, "One")];
        let commands = merge_commands(apps, extras, &[]);
        assert_eq!(commands.len(), 1);
    }

    #[test]
    fn aliases_are_grouped_by_command() {
        let aliases = vec![
            flickdash_core::store::AliasEntry {
                command_id: "app:one".to_string(),
                alias: "first".to_string(),
                created_at: 0,
            },
            flickdash_core::store::AliasEntry {
                command_id: "app:one".to_string(),
                alias: "first".to_string(),
                created_at: 0,
            },
            flickdash_core::store::AliasEntry {
                command_id: "app:two".to_string(),
                alias: "second".to_string(),
                created_at: 0,
            },
        ];
        let map = alias_map(&aliases);
        assert_eq!(
            map.get("app:one").map(Vec::as_slice),
            Some(&["first".to_string()][..])
        );
        assert_eq!(
            map.get("app:two").map(Vec::as_slice),
            Some(&["second".to_string()][..])
        );
    }

    #[test]
    fn a_late_event_of_an_older_session_is_refused() {
        let order = AtomicU64::new(0);
        // The first session is the current one.
        assert!(session_is_current_number(&order, "s1"));
        // A session that starts later takes over.
        assert!(session_is_current_number(&order, "s2"));
        // The event of the older session arrives late and must be ignored.
        assert!(!session_is_current_number(&order, "s1"));
        // The current session still gets through.
        assert!(session_is_current_number(&order, "s2"));
        // A session id that is not a number belongs to no session.
        assert!(!session_is_current_number(&order, "abc"));
    }

    #[test]
    fn the_subview_builtins_are_indexed_with_distinct_ids() {
        let commands = builtin_commands();
        let ids: Vec<&str> = commands.iter().map(|command| command.id.as_str()).collect();
        assert!(ids.contains(&"builtin:clipboard-history"));
        assert!(ids.contains(&"builtin:file-search"));
        // Two commands with the same id would collide in the index.
        let unique: std::collections::HashSet<&str> = ids.iter().copied().collect();
        assert_eq!(unique.len(), ids.len());
    }

    #[test]
    fn each_subview_builtin_is_reachable_by_a_chinese_and_an_english_keyword() {
        let commands = builtin_commands();
        let keywords_of = |action: &str| {
            commands
                .iter()
                .find(|command| command.id == format!("builtin:{action}"))
                .map(|command| command.keywords.clone())
                .unwrap_or_default()
        };
        let clipboard = keywords_of("clipboard-history");
        assert!(clipboard.iter().any(|word| word == "clipboard"));
        assert!(clipboard.iter().any(|word| word.contains("剪贴板")));
        let files = keywords_of("file-search");
        assert!(files.iter().any(|word| word == "file"));
        assert!(files.iter().any(|word| word.contains("文件")));
    }
}
