//! Windows WebView2 memory reduction while the main launcher panel is hidden.
//!
//! WebView2 keeps its browser, GPU and renderer helper processes warm even
//! while the host window is hidden (around 220 MiB Private / 388 MiB WS in
//! local Release sampling). While the launcher is hidden, we wait a short
//! grace period (so rapid toggle doesn't thrash) and then lower the memory
//! usage target and ask WebView2 to suspend. On show, we immediately restore
//! visibility, normal memory target and resume rendering.
//!
//! Set `FLICKDASH_WEBVIEW_SUSPEND=0` to disable for A/B comparisons.
//! Set `FLICKDASH_WEBVIEW_SUSPEND_DELAY_MS=<ms>` to adjust the grace period.

use tauri::AppHandle;

#[cfg(target_os = "windows")]
mod windows_impl {
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::Duration;

    use tauri::{AppHandle, Manager};
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2_19, ICoreWebView2_3, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW,
        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
    };
    use webview2_com::TrySuspendCompletedHandler;
    use windows_core::Interface;

    /// Default grace period before suspending a hidden panel.
    const DEFAULT_SUSPEND_DELAY_MS: u64 = 5_000;

    static SUSPEND_GENERATION: AtomicU64 = AtomicU64::new(0);

    fn enabled() -> bool {
        match std::env::var_os("FLICKDASH_WEBVIEW_SUSPEND") {
            Some(value) => {
                let text = value.to_string_lossy();
                !text.is_empty() && text != "0" && !text.eq_ignore_ascii_case("false")
            }
            None => true,
        }
    }

    fn suspend_delay() -> Duration {
        let ms = std::env::var_os("FLICKDASH_WEBVIEW_SUSPEND_DELAY_MS")
            .and_then(|value| value.to_string_lossy().parse::<u64>().ok())
            .unwrap_or(DEFAULT_SUSPEND_DELAY_MS);
        Duration::from_millis(ms)
    }

    fn debug_log() -> bool {
        std::env::var_os("FLICKDASH_DEBUG").is_some()
    }

    pub fn on_show(app: &AppHandle) {
        SUSPEND_GENERATION.fetch_add(1, Ordering::SeqCst);
        if !enabled() {
            return;
        }
        let Some(window) = app.get_webview_window("main") else {
            return;
        };
        let _ = window.with_webview(|webview| unsafe {
            let controller = webview.controller();
            let _ = controller.SetIsVisible(true);
            if let Ok(core) = controller.CoreWebView2() {
                if let Ok(wv19) = core.cast::<ICoreWebView2_19>() {
                    let _ = wv19
                        .SetMemoryUsageTargetLevel(COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL);
                }
                if let Ok(wv3) = core.cast::<ICoreWebView2_3>() {
                    let _ = wv3.Resume();
                }
            }
            if debug_log() {
                eprintln!("flickdash: webview2 resumed");
            }
        });
    }

    pub fn on_hide(app: &AppHandle) {
        if !enabled() {
            return;
        }
        let generation = SUSPEND_GENERATION.fetch_add(1, Ordering::SeqCst) + 1;
        let delay = suspend_delay();
        let handle = app.clone();
        let _ = std::thread::Builder::new()
            .name("flickdash-wv2-suspend".into())
            .spawn(move || {
                if !delay.is_zero() {
                    std::thread::sleep(delay);
                }
                if SUSPEND_GENERATION.load(Ordering::SeqCst) != generation {
                    return;
                }
                let main_handle = handle.clone();
                let _ = handle.run_on_main_thread(move || {
                    if SUSPEND_GENERATION.load(Ordering::SeqCst) != generation {
                        return;
                    }
                    let (visible, _) = crate::main_window_visibility_and_focus(&main_handle);
                    if visible {
                        return;
                    }
                    let Some(window) = main_handle.get_webview_window("main") else {
                        return;
                    };
                    let _ = window.with_webview(move |webview| unsafe {
                        let controller = webview.controller();
                        let _ = controller.SetIsVisible(false);
                        if let Ok(core) = controller.CoreWebView2() {
                            if let Ok(wv19) = core.cast::<ICoreWebView2_19>() {
                                let level_res = wv19.SetMemoryUsageTargetLevel(
                                    COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW,
                                );
                                if debug_log() {
                                    eprintln!(
                                        "flickdash: webview2 memory target low ok={}",
                                        level_res.is_ok()
                                    );
                                }
                            }
                            if let Ok(wv3) = core.cast::<ICoreWebView2_3>() {
                                let handler = TrySuspendCompletedHandler::create(Box::new(
                                    |result, is_successful| {
                                        if debug_log() {
                                            eprintln!(
                                                "flickdash: webview2 suspend done hr={result:?} ok={is_successful}"
                                            );
                                        }
                                        Ok(())
                                    },
                                ));
                                if let Err(error) = wv3.TrySuspend(&handler) {
                                    if debug_log() {
                                        eprintln!("flickdash: webview2 suspend call failed: {error}");
                                    }
                                }
                            }
                        }
                    });
                });
            });
    }
}

/// Restores WebView2 visibility, normal memory target and active execution
/// before showing the main panel. A no-op outside Windows.
#[cfg(not(target_os = "macos"))]
pub fn on_show(app: &AppHandle) {
    #[cfg(target_os = "windows")]
    windows_impl::on_show(app);
    #[cfg(not(target_os = "windows"))]
    let _ = app;
}

/// Schedules WebView2 low memory target and suspend after the grace period
/// while the main panel stays hidden. A no-op outside Windows.
pub fn on_hide(app: &AppHandle) {
    #[cfg(target_os = "windows")]
    windows_impl::on_hide(app);
    #[cfg(not(target_os = "windows"))]
    let _ = app;
}
