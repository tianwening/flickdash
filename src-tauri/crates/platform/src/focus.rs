//! Platform independent window and focus decisions.
//!
//! The Windows implementation in `windows.rs` is almost entirely FFI, which
//! cannot be exercised on macOS. The judgement calls it makes — which window
//! handle is usable, whose process it belongs to, whether the foreground
//! thread has to be attached before stealing focus — live here as pure
//! functions so they stay testable on the machine the test suite runs on.

/// How many owner windows are walked up before a window is considered
/// unreachable. Real owner chains are one or two links deep (dialog → main
/// window); the bound only exists to stop a malformed chain from looping.
pub const MAX_OWNER_HOPS: usize = 4;

/// The properties of a candidate window that decide whether it can be used as
/// the "application to return to" when the launcher hides again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowInfo {
    /// Raw handle. `0` is the null handle Windows reports for "no window".
    pub handle: usize,
    /// Process that owns the window, `0` when it could not be resolved.
    pub process_id: u32,
    /// Thread that owns the window, `0` when it could not be resolved. Needed
    /// to decide whether input queues have to be attached.
    pub thread_id: u32,
    pub visible: bool,
    /// `WS_EX_TOOLWINDOW`: helper windows such as floating palettes.
    pub tool_window: bool,
    /// The window has an owner, so it is a dialog or popup of another window.
    pub owned: bool,
    pub minimized: bool,
}

impl WindowInfo {
    /// Value for "there is no window at all", used when the system reports a
    /// null foreground handle.
    pub const MISSING: Self = Self {
        handle: 0,
        process_id: 0,
        thread_id: 0,
        visible: false,
        tool_window: false,
        owned: false,
        minimized: false,
    };
}

/// Verdict for a candidate window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowChoice {
    /// Null handle: nothing to look at.
    Invalid,
    /// The window belongs to the launcher itself.
    Own,
    /// A real window of another process, but not one worth returning to.
    Skip,
    /// Return to this window when the launcher hides.
    Use,
}

/// Decides what the foreground window means for the launcher.
///
/// Helper windows and dialogs are rejected so focus is restored to the
/// application's main window instead of a transient popup, and the launcher's
/// own window is reported separately so the caller can treat "we are already
/// in front" as "no previous application".
pub fn classify_window(window: &WindowInfo, own_process_id: u32) -> WindowChoice {
    if window.handle == 0 {
        return WindowChoice::Invalid;
    }
    if own_process_id != 0 && window.process_id == own_process_id {
        return WindowChoice::Own;
    }
    if window.process_id == 0 || !window.visible || window.tool_window || window.owned {
        return WindowChoice::Skip;
    }
    WindowChoice::Use
}

/// Parses a window handle that was handed out by [`crate::frontmost_application`].
///
/// Handles are opaque pointers, so only a non-zero unsigned value can be used.
/// Anything else — including the negative or non-numeric values a stale or
/// hostile caller could pass — is rejected before it reaches the FFI.
pub fn window_handle_from_id(id: &str) -> Option<usize> {
    id.trim()
        .parse::<usize>()
        .ok()
        .filter(|handle| *handle != 0)
}

/// Picks the window to restore focus to from a chain that starts at the
/// foreground window and continues through its owner windows.
///
/// A foreground window is often a dialog or a popup, and returning focus to
/// that instead of the application behind it is not what the user expects when
/// the launcher hides. Walking the owner chain finds the real window, which is
/// also the one `SetForegroundWindow` can actually activate. A chain of
/// unusable windows still yields its first entry, since restoring focus to the
/// dialog is better than restoring it to nothing.
pub fn focus_restore_window<'a>(
    chain: impl IntoIterator<Item = &'a WindowInfo>,
    own_process_id: u32,
) -> Option<&'a WindowInfo> {
    let mut fallback: Option<&WindowInfo> = None;
    for (hops, window) in chain.into_iter().enumerate().take(MAX_OWNER_HOPS + 1) {
        match classify_window(window, own_process_id) {
            WindowChoice::Use => return Some(window),
            // A null handle or our own window means the chain says nothing
            // useful about where to return focus.
            WindowChoice::Invalid | WindowChoice::Own => return None,
            WindowChoice::Skip => {
                if hops == 0 {
                    fallback = Some(window);
                }
            }
        }
    }
    fallback
}

/// Picks which of the launcher's own windows should be shown and brought to
/// the foreground.
///
/// The launcher has one main window plus whatever hidden helper windows the
/// web view and the shell create, and showing a helper leaves the user staring
/// at an empty rectangle. The order is therefore: a plain window that is not a
/// helper and not a dialog, then a plain window that is hidden or minimized,
/// then anything else at all; within each class the first window wins, which
/// keeps the choice stable.
///
/// Plainness outranks visibility on purpose. The panel is hidden right up
/// until it is shown, so ranking "on screen" first could select a helper
/// window instead and then show that one; the caller's `ShowWindow` is what
/// makes a hidden panel visible, so a hidden plain window is the right pick.
///
/// Helper windows are not disqualified outright either. The panel is created
/// without a taskbar button, and whether that surfaces as `WS_EX_TOOLWINDOW`
/// depends on how the window manager implements it, so if a helper is all
/// there is, it is still better than reporting no window at all.
///
/// `None` means there is no usable window and the caller must not call
/// `ShowWindow`.
pub fn choose_own_window<'a>(
    windows: impl IntoIterator<Item = &'a WindowInfo>,
) -> Option<&'a WindowInfo> {
    let mut best: Option<&WindowInfo> = None;
    for window in windows {
        if window.handle == 0 {
            continue;
        }
        let better = match best {
            None => true,
            Some(current) => window_preference(window) > window_preference(current),
        };
        if better {
            best = Some(window);
        }
    }
    best
}

/// Ordering key for [`choose_own_window`], highest first.
fn window_preference(window: &WindowInfo) -> (bool, bool, bool) {
    (
        !window.tool_window && !window.owned,
        window.visible && !window.minimized,
        window.minimized,
    )
}

/// Which `ShowWindow` command, if any, precedes asking for the foreground.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShowAction {
    /// Already visible and not minimized: showing again only flashes it.
    Nothing,
    /// Minimized: restore, which also brings the window forward.
    Restore,
    /// Hidden: show without taking activation yet, since the foreground
    /// request that follows is what moves focus.
    Show,
}

/// Decides how a window has to be made visible before it can take focus.
pub fn show_action(window: &WindowInfo) -> ShowAction {
    if window.minimized {
        ShowAction::Restore
    } else if window.visible {
        ShowAction::Nothing
    } else {
        ShowAction::Show
    }
}

/// Decides whether the input queues have to be attached before asking for the
/// foreground.
///
/// Windows refuses `SetForegroundWindow` from a process that does not already
/// own the foreground unless the calling thread shares an input queue with the
/// thread that does. Attaching is only worth it when the two threads differ;
/// attaching a thread to itself fails and would only add noise. Thread id `0`
/// is what Windows reports for a lookup that did not work, and is treated as
/// missing.
pub fn needs_input_attach(
    foreground_thread: Option<u32>,
    own_thread: Option<u32>,
    current_thread: Option<u32>,
) -> bool {
    let foreground = valid_thread(foreground_thread);
    let own = valid_thread(own_thread);
    let current = valid_thread(current_thread);
    let (Some(foreground), Some(own)) = (foreground, own) else {
        return false;
    };
    if foreground == own {
        return false;
    }
    current != Some(foreground)
}

fn valid_thread(thread: Option<u32>) -> Option<u32> {
    thread.filter(|value| *value != 0)
}

/// Friendly names for processes that ship with a name users would not
/// recognise, for example `ApplicationFrameHost.exe`. The table is
/// intentionally empty for now: a wrong mapping is worse than the raw process
/// name, and adding one is a one-line change here.
const FRIENDLY_PROCESS_NAMES: [(&str, &str); 0] = [];

/// Maps a process name onto a friendlier one, when a mapping exists.
pub fn friendly_process_name(process_name: &str) -> Option<String> {
    FRIENDLY_PROCESS_NAMES
        .iter()
        .find(|(candidate, _)| candidate.eq_ignore_ascii_case(process_name))
        .map(|(_, friendly)| (*friendly).to_string())
}

/// Turns a full process image path into the name shown to users: the file name
/// without its directory and without the `.exe` extension.
///
/// The input comes from `QueryFullProcessImageNameW`, which always reports a
/// file. A value that names a directory, or is empty, yields `None` rather
/// than a name made up from a parent component.
pub fn process_display_name(image_path: &str) -> Option<String> {
    let name = image_path.trim();
    let name = match name.rsplit_once(['\\', '/']) {
        Some((_, file_name)) => file_name,
        None => name,
    };
    let name = match name.len().checked_sub(".exe".len()) {
        Some(cut) if name.is_char_boundary(cut) && name[cut..].eq_ignore_ascii_case(".exe") => {
            &name[..cut]
        }
        _ => name,
    };
    let name = name.trim();
    if name.is_empty() {
        None
    } else {
        Some(name.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LAUNCHER_PID: u32 = 4242;
    const OTHER_PID: u32 = 1234;

    fn window() -> WindowInfo {
        WindowInfo {
            handle: 0x1000,
            process_id: OTHER_PID,
            thread_id: 77,
            visible: true,
            tool_window: false,
            owned: false,
            minimized: false,
        }
    }

    #[test]
    fn uses_a_plain_window_of_another_process() {
        assert_eq!(classify_window(&window(), LAUNCHER_PID), WindowChoice::Use);
        let minimized = WindowInfo {
            minimized: true,
            ..window()
        };
        assert_eq!(
            classify_window(&minimized, LAUNCHER_PID),
            WindowChoice::Use,
            "a minimized window can still be restored"
        );
    }

    #[test]
    fn rejects_null_handles_and_unknown_processes() {
        assert_eq!(
            classify_window(&WindowInfo::MISSING, LAUNCHER_PID),
            WindowChoice::Invalid
        );
        let no_process = WindowInfo {
            process_id: 0,
            ..window()
        };
        assert_eq!(
            classify_window(&no_process, LAUNCHER_PID),
            WindowChoice::Skip
        );
    }

    #[test]
    fn reports_the_launcher_itself() {
        let own = WindowInfo {
            process_id: LAUNCHER_PID,
            ..window()
        };
        assert_eq!(classify_window(&own, LAUNCHER_PID), WindowChoice::Own);
        // Without a usable own pid nothing can be recognised as ours, and the
        // window stays a normal candidate rather than being dropped.
        assert_eq!(classify_window(&own, 0), WindowChoice::Use);
    }

    #[test]
    fn rejects_helper_and_owned_windows() {
        let tool = WindowInfo {
            tool_window: true,
            ..window()
        };
        assert_eq!(classify_window(&tool, LAUNCHER_PID), WindowChoice::Skip);
        let hidden = WindowInfo {
            visible: false,
            ..window()
        };
        assert_eq!(classify_window(&hidden, LAUNCHER_PID), WindowChoice::Skip);
        let dialog = WindowInfo {
            owned: true,
            ..window()
        };
        assert_eq!(classify_window(&dialog, LAUNCHER_PID), WindowChoice::Skip);
    }

    #[test]
    fn restores_focus_to_the_owner_of_a_dialog() {
        let main = WindowInfo {
            handle: 0x100,
            process_id: OTHER_PID,
            ..window()
        };
        let dialog = WindowInfo {
            handle: 0x200,
            owned: true,
            ..window()
        };
        assert_eq!(
            focus_restore_window([&dialog, &main], LAUNCHER_PID).map(|chosen| chosen.handle),
            Some(0x100)
        );
    }

    #[test]
    fn a_plain_foreground_window_is_used_as_is() {
        let main = window();
        assert_eq!(
            focus_restore_window([&main], LAUNCHER_PID).map(|chosen| chosen.handle),
            Some(main.handle)
        );
    }

    #[test]
    fn falls_back_to_the_dialog_when_the_owner_is_no_help() {
        let dialog = WindowInfo {
            handle: 0x200,
            owned: true,
            ..window()
        };
        let own = WindowInfo {
            handle: 0x300,
            process_id: LAUNCHER_PID,
            ..window()
        };
        // An owner chain that reaches our own process means the dialog was
        // ours, so there is nothing to return to.
        assert_eq!(focus_restore_window([&dialog, &own], LAUNCHER_PID), None);
        assert_eq!(
            focus_restore_window([&own, &dialog], LAUNCHER_PID),
            None,
            "our own window means there is nothing to return to"
        );
        let missing = WindowInfo::MISSING;
        assert_eq!(
            focus_restore_window([&missing, &dialog], LAUNCHER_PID),
            None,
            "a null foreground handle says nothing"
        );
        assert_eq!(
            focus_restore_window(std::iter::empty::<&WindowInfo>(), LAUNCHER_PID),
            None
        );
    }

    #[test]
    fn stops_walking_the_owner_chain_at_the_bound() {
        let deep = WindowInfo {
            handle: 0x900,
            owned: true,
            ..window()
        };
        let main = window();
        // The bound covers the foreground window plus MAX_OWNER_HOPS owners.
        let chain: Vec<WindowInfo> = (0..MAX_OWNER_HOPS + 1).map(|_| deep).collect();
        let bounded: Vec<&WindowInfo> = chain.iter().chain(std::iter::once(&main)).collect();
        assert_eq!(
            focus_restore_window(bounded, LAUNCHER_PID).map(|chosen| chosen.handle),
            Some(deep.handle),
            "the window past the bound is never inspected"
        );
        let within: Vec<&WindowInfo> = chain
            .iter()
            .take(MAX_OWNER_HOPS)
            .chain(std::iter::once(&main))
            .collect();
        assert_eq!(
            focus_restore_window(within, LAUNCHER_PID).map(|chosen| chosen.handle),
            Some(main.handle)
        );
    }

    #[test]
    fn parses_window_handles_conservatively() {
        assert_eq!(window_handle_from_id("1441792"), Some(1441792));
        assert_eq!(window_handle_from_id("  1441792  "), Some(1441792));
        assert_eq!(window_handle_from_id("0"), None);
        assert_eq!(window_handle_from_id(""), None);
        assert_eq!(window_handle_from_id("-1"), None);
        assert_eq!(window_handle_from_id("not-a-window"), None);
        assert_eq!(window_handle_from_id("0x1000"), None);
    }

    #[test]
    fn attaches_input_only_across_threads() {
        assert!(needs_input_attach(Some(11), Some(22), Some(22)));
        assert!(!needs_input_attach(Some(11), Some(11), Some(11)));
        assert!(
            !needs_input_attach(Some(11), Some(22), Some(11)),
            "already sharing the foreground input queue"
        );
        assert!(!needs_input_attach(None, Some(22), Some(22)));
        assert!(!needs_input_attach(Some(11), None, Some(22)));
        assert!(
            !needs_input_attach(Some(0), Some(22), Some(22)),
            "0 is missing"
        );
        assert!(!needs_input_attach(None, None, None));
        assert!(needs_input_attach(Some(11), Some(22), None));
    }

    #[test]
    fn reduces_image_paths_to_process_names() {
        assert_eq!(
            process_display_name("C:\\Windows\\System32\\notepad.exe").as_deref(),
            Some("notepad")
        );
        assert_eq!(
            process_display_name("C:\\Program Files\\App\\WeChat.EXE").as_deref(),
            Some("WeChat")
        );
        assert_eq!(
            process_display_name("\\\\server\\share\\tool.exe").as_deref(),
            Some("tool")
        );
        assert_eq!(
            process_display_name("explorer").as_deref(),
            Some("explorer")
        );
        // A trailing separator names a directory, not a process file.
        assert_eq!(process_display_name("C:\\dir\\"), None);
        assert_eq!(process_display_name(""), None);
        assert_eq!(process_display_name("   "), None);
        assert_eq!(process_display_name(".exe"), None);
        assert_eq!(
            process_display_name("C:\\dir\\notes.exe.bak").as_deref(),
            Some("notes.exe.bak")
        );
    }

    #[test]
    fn prefers_a_visible_plain_window_of_its_own() {
        let helper_window = WindowInfo {
            handle: 0x10,
            tool_window: true,
            ..window()
        };
        let dialog = WindowInfo {
            handle: 0x20,
            owned: true,
            ..window()
        };
        let hidden = WindowInfo {
            handle: 0x30,
            visible: false,
            ..window()
        };
        let main = WindowInfo {
            handle: 0x40,
            ..window()
        };
        let minimized_main = WindowInfo {
            handle: 0x50,
            minimized: true,
            ..window()
        };
        let missing = WindowInfo::MISSING;

        assert_eq!(
            choose_own_window([&helper_window, &dialog, &hidden, &main, &missing])
                .map(|chosen| chosen.handle),
            Some(0x40)
        );
        // Helpers are still better than nothing when they are all there is.
        assert_eq!(
            choose_own_window([&missing, &helper_window, &dialog]).map(|chosen| chosen.handle),
            Some(0x10)
        );
        assert_eq!(
            choose_own_window([&missing, &minimized_main, &main]).map(|chosen| chosen.handle),
            Some(0x40)
        );
        assert_eq!(
            choose_own_window([&missing, &helper_window, &minimized_main])
                .map(|chosen| chosen.handle),
            Some(0x50),
            "a plain window beats a helper even when minimized"
        );
        assert_eq!(choose_own_window([&missing, &missing]), None);
        assert_eq!(choose_own_window(std::iter::empty::<&WindowInfo>()), None);
    }

    #[test]
    fn picks_the_show_command_from_the_window_state() {
        let shown = window();
        assert_eq!(show_action(&shown), ShowAction::Nothing);
        let hidden = WindowInfo {
            visible: false,
            ..window()
        };
        assert_eq!(show_action(&hidden), ShowAction::Show);
        let minimized = WindowInfo {
            minimized: true,
            ..window()
        };
        assert_eq!(show_action(&minimized), ShowAction::Restore);
        let minimized_and_hidden = WindowInfo {
            minimized: true,
            visible: false,
            ..window()
        };
        assert_eq!(
            show_action(&minimized_and_hidden),
            ShowAction::Restore,
            "restoring also makes the window visible"
        );
    }

    #[test]
    fn friendly_name_table_starts_empty() {
        assert_eq!(friendly_process_name("explorer"), None);
        assert_eq!(friendly_process_name(""), None);
        assert!(FRIENDLY_PROCESS_NAMES.is_empty());
    }
}
