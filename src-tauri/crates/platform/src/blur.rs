//! Platform-independent blur dismissal and screenshot overlay detection rules.
//!
//! System screenshot tools and third-party screenshot overlays (including
//! overlays created by multi-purpose apps such as WeChat, Feishu, or QQ)
//! temporarily take focus from the launcher panel. These pure predicates
//! distinguish an active screenshot capture from an ordinary focus loss so the
//! panel stays visible during capture and dismisses cleanly everywhere else.

/// Minimum CoreGraphics window layer for a generic full-screen screenshot
/// overlay on macOS (`kCGMainMenuWindowLevel = 24`, status `25`, pop-up menu
/// `101`, screen saver `1000`, shield `2147483629`).
pub const SCREENSHOT_OVERLAY_MIN_LAYER: i32 = 24;

/// Minimum CoreGraphics window layer for a full-screen overlay owned by a
/// dedicated screenshot application (`kCGFloatingWindowLevel = 3`).
pub const DEDICATED_SCREENSHOT_OVERLAY_MIN_LAYER: i32 = 3;

/// Minimum fraction of a display's area that an overlay window must cover to
/// be treated as a screen capture overlay.
pub const SCREENSHOT_OVERLAY_MIN_COVERAGE: f64 = 0.80;

/// Axis-aligned rectangle in global display coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScreenRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl ScreenRect {
    pub const fn new(x: f64, y: f64, width: f64, height: f64) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    pub fn area(&self) -> f64 {
        if self.width <= 0.0 || self.height <= 0.0 {
            return 0.0;
        }
        self.width * self.height
    }

    pub fn intersection_area(&self, other: &Self) -> f64 {
        let left = self.x.max(other.x);
        let top = self.y.max(other.y);
        let right = (self.x + self.width).min(other.x + other.width);
        let bottom = (self.y + self.height).min(other.y + other.height);
        let width = right - left;
        let height = bottom - top;
        if width <= 0.0 || height <= 0.0 {
            0.0
        } else {
            width * height
        }
    }
}

/// Snapshot of an on-screen macOS window used to detect screenshot overlays.
#[derive(Debug, Clone, PartialEq)]
pub struct OverlayWindowCandidate {
    pub pid: u32,
    pub owner_name: String,
    pub layer: i32,
    pub alpha: f64,
    pub bounds: ScreenRect,
}

/// Snapshot of the current frontmost macOS application.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrontmostAppInfo {
    pub pid: u32,
    pub bundle_id: Option<String>,
    pub name: Option<String>,
}

/// Snapshot of the current foreground Windows window used to decide blur
/// dismissal.
#[derive(Debug, Clone, PartialEq)]
pub struct WindowsForegroundCandidate {
    pub pid: u32,
    pub process_name: Option<String>,
    pub topmost: bool,
    pub bounds: ScreenRect,
    pub monitor: ScreenRect,
}

fn normalize_identifier(identifier: &str) -> String {
    let trimmed = identifier.trim();
    let leaf = trimmed
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(trimmed)
        .trim()
        .to_ascii_lowercase();
    leaf.strip_suffix(".exe")
        .or_else(|| leaf.strip_suffix(".app"))
        .unwrap_or(&leaf)
        .to_string()
}

/// Returns true for built-in OS screenshot capture processes.
pub fn is_system_screenshot_process(identifier: &str) -> bool {
    let normalized = normalize_identifier(identifier);
    matches!(
        normalized.as_str(),
        "screencaptureui"
            | "com.apple.screencaptureui"
            | "com.apple.screenshot.launcher"
            | "screenclippinghost"
            | "snippingtool"
            | "screensketch"
    )
}

/// Returns true when `identifier` (bundle ID, localized app name, or executable
/// name) belongs to a dedicated screenshot or screen-capture utility.
///
/// Multi-purpose communication apps (WeChat, Feishu/Lark, QQ, Slack, etc.) are
/// intentionally excluded: their screenshot modes are recognized via their
/// full-screen high-layer overlay windows instead, so switching to their normal
/// chat windows still dismisses the launcher.
pub fn is_dedicated_screenshot_app(identifier: &str) -> bool {
    let normalized = normalize_identifier(identifier);
    if normalized.is_empty() {
        return false;
    }
    if is_system_screenshot_process(&normalized) {
        return true;
    }

    const EXACT_NAMES: &[&str] = &[
        "pixpin",
        "snipaste",
        "cleanshot",
        "cleanshot x",
        "cleanshotx",
        "shottr",
        "xnip",
        "ishot",
        "ishot pro",
        "ishotpro",
        "flameshot",
        "lightshot",
        "greenshot",
        "sharex",
        "kap",
        "screen studio",
        "screenstudio",
        "monosnap",
        "skitch",
        "picpick",
        "fscapture",
        "faststone capture",
        "faststonecapture",
        "snagit",
        "snagit32",
        "snagit64",
        "snagitcapture",
        "snagiteditor",
        "longshot",
        "snapdom",
    ];
    if EXACT_NAMES.contains(&normalized.as_str()) {
        return true;
    }

    const BUNDLE_PREFIXES: &[&str] = &[
        "com.pixpin.",
        "com.liule.snipaste",
        "pl.maketheweb.cleanshot",
        "cc.ffitch.shottr",
        "com.xniptool.",
        "cn.better365.ishot",
        "org.flameshot.",
        "com.skillbrains.lightshot",
        "com.wulkano.kap",
        "com.timpler.screenstudio",
        "com.monosnap.",
        "com.skitch.",
        "com.techsmith.snagit",
    ];
    BUNDLE_PREFIXES
        .iter()
        .any(|prefix| normalized.starts_with(prefix))
}

/// System UI owners on macOS whose own elevated windows (menu bar, Mission
/// Control, wallpaper, notifications) must never be mistaken for a screenshot
/// overlay.
pub fn is_excluded_macos_system_owner(owner_name: &str) -> bool {
    let normalized = owner_name.trim().to_ascii_lowercase();
    matches!(
        normalized.as_str(),
        "windowserver"
            | "window server"
            | "dock"
            | "finder"
            | "wallpaper"
            | "wallpaperagent"
            | "wallpapervideoextension"
            | "loginwindow"
            | "systemuiserver"
            | "controlcenter"
            | "control center"
            | "notificationcenter"
            | "notification center"
            | "spotlight"
    )
}

/// Returns true when `window` covers at least `min_ratio` of any display in
/// `screens`.
pub fn covers_any_screen(window: &ScreenRect, screens: &[ScreenRect], min_ratio: f64) -> bool {
    if window.area() <= 0.0 {
        return false;
    }
    screens.iter().any(|screen| {
        let screen_area = screen.area();
        screen_area > 0.0 && (window.intersection_area(screen) / screen_area) >= min_ratio
    })
}

/// Returns true when a single on-screen macOS window looks like an active
/// screenshot capture overlay or system screenshot toolbar.
pub fn is_screenshot_overlay_window(
    window: &OverlayWindowCandidate,
    screens: &[ScreenRect],
    own_pid: u32,
) -> bool {
    if window.pid == own_pid || window.alpha <= 0.0 || window.bounds.area() <= 0.0 {
        return false;
    }
    if is_excluded_macos_system_owner(&window.owner_name) {
        return false;
    }
    if is_system_screenshot_process(&window.owner_name)
        && window.bounds.width >= 40.0
        && window.bounds.height >= 24.0
    {
        return true;
    }
    if window.layer >= SCREENSHOT_OVERLAY_MIN_LAYER
        && covers_any_screen(&window.bounds, screens, SCREENSHOT_OVERLAY_MIN_COVERAGE)
    {
        return true;
    }
    is_dedicated_screenshot_app(&window.owner_name)
        && window.layer >= DEDICATED_SCREENSHOT_OVERLAY_MIN_LAYER
        && covers_any_screen(&window.bounds, screens, SCREENSHOT_OVERLAY_MIN_COVERAGE)
}

/// Decides whether a macOS blur event should dismiss the launcher panel.
///
/// Returns `false` only while a system or third-party screenshot capture is
/// actively on screen or frontmost. Ordinary focus losses — clicking desktop,
/// menu bar utilities, another regular app, or Flickdash's own Settings window
/// — return `true`.
pub fn should_dismiss_on_macos_blur(
    own_pid: u32,
    own_bundle_id: &str,
    frontmost: Option<&FrontmostAppInfo>,
    screens: &[ScreenRect],
    windows: &[OverlayWindowCandidate],
) -> bool {
    if windows
        .iter()
        .any(|window| is_screenshot_overlay_window(window, screens, own_pid))
    {
        return false;
    }
    if let Some(app) = frontmost {
        let is_own = (own_pid != 0 && app.pid == own_pid)
            || (!own_bundle_id.is_empty() && app.bundle_id.as_deref() == Some(own_bundle_id));
        if !is_own {
            let dedicated = app
                .bundle_id
                .as_deref()
                .is_some_and(is_dedicated_screenshot_app)
                || app.name.as_deref().is_some_and(is_dedicated_screenshot_app);
            if dedicated {
                return false;
            }
        }
    }
    true
}

/// Decides whether a Windows blur event should dismiss the launcher panel.
///
/// Returns `false` only when the foreground window belongs to a dedicated
/// screenshot utility or is a near-fullscreen `WS_EX_TOPMOST` capture overlay
/// owned by another process.
pub fn should_dismiss_on_windows_blur(
    own_pid: u32,
    foreground: Option<&WindowsForegroundCandidate>,
) -> bool {
    let Some(candidate) = foreground else {
        return true;
    };
    if own_pid != 0 && candidate.pid == own_pid {
        return true;
    }
    if candidate
        .process_name
        .as_deref()
        .is_some_and(is_dedicated_screenshot_app)
    {
        return false;
    }
    if candidate.topmost
        && covers_any_screen(
            &candidate.bounds,
            &[candidate.monitor],
            SCREENSHOT_OVERLAY_MIN_COVERAGE,
        )
    {
        return false;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    const OWN_PID: u32 = 4200;
    const OWN_BUNDLE: &str = "com.flickdash.app";

    fn primary_screen() -> ScreenRect {
        ScreenRect::new(0.0, 0.0, 1920.0, 1080.0)
    }

    fn secondary_screen() -> ScreenRect {
        ScreenRect::new(1920.0, -200.0, 2560.0, 1440.0)
    }

    #[test]
    fn recognizes_dedicated_screenshot_apps_and_excludes_chat_apps() {
        for name in [
            "screencaptureui",
            "com.apple.screencaptureui",
            "PixPin",
            "com.pixpin.pixpin",
            "Snipaste.exe",
            "C:\\Tools\\PixPin\\PixPin.exe",
            "CleanShot X",
            "pl.maketheweb.cleanshotx",
            "Shottr",
            "Xnip",
            "iShot Pro",
            "ScreenClippingHost.exe",
            "SnippingTool.exe",
            "ShareX.exe",
            "flameshot",
        ] {
            assert!(
                is_dedicated_screenshot_app(name),
                "expected dedicated screenshot app: {name}"
            );
        }

        for name in [
            "WeChat",
            "com.tencent.xinWeChat",
            "Feishu",
            "Lark",
            "QQ",
            "Bob",
            "Google Chrome",
            "Finder",
            "Dock",
            "ControlCenter",
            "Flickdash",
            "backup-tool",
        ] {
            assert!(
                !is_dedicated_screenshot_app(name),
                "must not whitelist non-screenshot app: {name}"
            );
        }
    }

    #[test]
    fn macos_keeps_panel_visible_for_system_and_third_party_screenshot_overlays() {
        let screens = [primary_screen(), secondary_screen()];

        let wechat_overlay = OverlayWindowCandidate {
            pid: 5001,
            owner_name: "WeChat".into(),
            layer: 1000,
            alpha: 1.0,
            bounds: primary_screen(),
        };
        assert!(!should_dismiss_on_macos_blur(
            OWN_PID,
            OWN_BUNDLE,
            None,
            &screens,
            &[wechat_overlay],
        ));

        let spanning_overlay = OverlayWindowCandidate {
            pid: 5002,
            owner_name: "CustomCapture".into(),
            layer: 25,
            alpha: 0.9,
            bounds: ScreenRect::new(0.0, -200.0, 4480.0, 1440.0),
        };
        assert!(!should_dismiss_on_macos_blur(
            OWN_PID,
            OWN_BUNDLE,
            None,
            &screens,
            &[spanning_overlay],
        ));

        let macos_toolbar = OverlayWindowCandidate {
            pid: 5003,
            owner_name: "screencaptureui".into(),
            layer: 1001,
            alpha: 1.0,
            bounds: ScreenRect::new(560.0, 960.0, 780.0, 56.0),
        };
        assert!(!should_dismiss_on_macos_blur(
            OWN_PID,
            OWN_BUNDLE,
            None,
            &screens,
            &[macos_toolbar],
        ));

        let pixpin_frontmost = FrontmostAppInfo {
            pid: 5004,
            bundle_id: Some("com.pixpin.pixpin".into()),
            name: Some("PixPin".into()),
        };
        assert!(!should_dismiss_on_macos_blur(
            OWN_PID,
            OWN_BUNDLE,
            Some(&pixpin_frontmost),
            &screens,
            &[],
        ));
    }

    #[test]
    fn macos_dismisses_for_normal_apps_menubar_icons_pinned_shots_and_own_windows() {
        let screens = [primary_screen()];

        let idle_windows = vec![
            OverlayWindowCandidate {
                pid: 6001,
                owner_name: "Snipaste".into(),
                layer: 25,
                alpha: 1.0,
                bounds: ScreenRect::new(1720.0, 0.0, 28.0, 24.0),
            },
            OverlayWindowCandidate {
                pid: 6001,
                owner_name: "Snipaste".into(),
                layer: 25,
                alpha: 1.0,
                bounds: ScreenRect::new(200.0, 200.0, 420.0, 280.0),
            },
            OverlayWindowCandidate {
                pid: 6002,
                owner_name: "WeChat".into(),
                layer: 0,
                alpha: 1.0,
                bounds: primary_screen(),
            },
            OverlayWindowCandidate {
                pid: OWN_PID,
                owner_name: "Flickdash".into(),
                layer: 25,
                alpha: 1.0,
                bounds: primary_screen(),
            },
            OverlayWindowCandidate {
                pid: 100,
                owner_name: "Dock".into(),
                layer: 1000,
                alpha: 1.0,
                bounds: primary_screen(),
            },
            OverlayWindowCandidate {
                pid: 101,
                owner_name: "WindowServer".into(),
                layer: 1000,
                alpha: 1.0,
                bounds: primary_screen(),
            },
            OverlayWindowCandidate {
                pid: 102,
                owner_name: "Window Server".into(),
                layer: 2147483630,
                alpha: 1.0,
                bounds: primary_screen(),
            },
        ];

        let wechat_frontmost = FrontmostAppInfo {
            pid: 6002,
            bundle_id: Some("com.tencent.xinWeChat".into()),
            name: Some("WeChat".into()),
        };
        assert!(should_dismiss_on_macos_blur(
            OWN_PID,
            OWN_BUNDLE,
            Some(&wechat_frontmost),
            &screens,
            &idle_windows,
        ));

        let bob_frontmost = FrontmostAppInfo {
            pid: 6003,
            bundle_id: Some("com.hezongyidev.Bob".into()),
            name: Some("Bob".into()),
        };
        assert!(should_dismiss_on_macos_blur(
            OWN_PID,
            OWN_BUNDLE,
            Some(&bob_frontmost),
            &screens,
            &idle_windows,
        ));

        let own_frontmost = FrontmostAppInfo {
            pid: OWN_PID,
            bundle_id: Some(OWN_BUNDLE.into()),
            name: Some("Flickdash".into()),
        };
        assert!(should_dismiss_on_macos_blur(
            OWN_PID,
            OWN_BUNDLE,
            Some(&own_frontmost),
            &screens,
            &idle_windows,
        ));
    }

    #[test]
    fn windows_keeps_panel_visible_for_screenshot_apps_and_topmost_fullscreen_overlays() {
        let monitor = primary_screen();

        let clipping_host = WindowsForegroundCandidate {
            pid: 7001,
            process_name: Some("C:\\Windows\\SystemApps\\ScreenClippingHost.exe".into()),
            topmost: true,
            bounds: monitor,
            monitor,
        };
        assert!(!should_dismiss_on_windows_blur(
            OWN_PID,
            Some(&clipping_host)
        ));

        let snipaste = WindowsForegroundCandidate {
            pid: 7002,
            process_name: Some("C:\\Apps\\Snipaste\\Snipaste.exe".into()),
            topmost: false,
            bounds: ScreenRect::new(100.0, 100.0, 500.0, 300.0),
            monitor,
        };
        assert!(!should_dismiss_on_windows_blur(OWN_PID, Some(&snipaste)));

        let wechat_capture = WindowsForegroundCandidate {
            pid: 7003,
            process_name: Some("WeChat.exe".into()),
            topmost: true,
            bounds: monitor,
            monitor,
        };
        assert!(!should_dismiss_on_windows_blur(
            OWN_PID,
            Some(&wechat_capture)
        ));
    }

    #[test]
    fn windows_dismisses_for_normal_windows_small_toolwindows_and_own_windows() {
        let monitor = primary_screen();

        let chrome = WindowsForegroundCandidate {
            pid: 8001,
            process_name: Some("chrome.exe".into()),
            topmost: false,
            bounds: monitor,
            monitor,
        };
        assert!(should_dismiss_on_windows_blur(OWN_PID, Some(&chrome)));

        let small_topmost = WindowsForegroundCandidate {
            pid: 8002,
            process_name: Some("PowerToys.exe".into()),
            topmost: true,
            bounds: ScreenRect::new(400.0, 200.0, 500.0, 360.0),
            monitor,
        };
        assert!(should_dismiss_on_windows_blur(
            OWN_PID,
            Some(&small_topmost)
        ));

        let own_settings = WindowsForegroundCandidate {
            pid: OWN_PID,
            process_name: Some("flickdash.exe".into()),
            topmost: false,
            bounds: ScreenRect::new(200.0, 100.0, 920.0, 640.0),
            monitor,
        };
        assert!(should_dismiss_on_windows_blur(OWN_PID, Some(&own_settings)));

        assert!(should_dismiss_on_windows_blur(OWN_PID, None));
    }
}
