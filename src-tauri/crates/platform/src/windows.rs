use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use windows::core::{HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM, POINT, RECT};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GdiFlush, GetMonitorInfoW,
    GetObjectW, MonitorFromWindow, SelectObject, BITMAP, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
    DIB_RGB_COLORS, HBITMAP, HDC, HGDIOBJ, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::Storage::FileSystem::FILE_FLAGS_AND_ATTRIBUTES;
use windows::Win32::System::Threading::{
    AttachThreadInput, GetCurrentProcessId, GetCurrentThreadId, OpenProcess,
    QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Shell::{
    ExtractIconExW, SHDefExtractIconW, SHGetFileInfoW, ShellExecuteW, SHFILEINFOW, SHGFI_ICON,
    SHGFI_LARGEICON,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DestroyIcon, DrawIconEx, EnumWindows, GetCursorPos, GetForegroundWindow, GetIconInfo,
    GetWindow, GetWindowLongPtrW, GetWindowRect, GetWindowThreadProcessId, IsIconic,
    IsWindowVisible, SetForegroundWindow, ShowWindow, DI_NORMAL, GWL_EXSTYLE, GW_OWNER, HICON,
    ICONINFO, SW_RESTORE, SW_SHOW, SW_SHOWNORMAL, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
};

use crate::blur::{should_dismiss_on_windows_blur, ScreenRect, WindowsForegroundCandidate};
use crate::focus::{
    choose_own_window, focus_restore_window, friendly_process_name, needs_input_attach,
    process_display_name, show_action, window_handle_from_id, ShowAction, WindowInfo,
    MAX_OWNER_HOPS,
};
use crate::icon::{self, icon_bitmaps_to_release, icon_destination, DibLayout};
use crate::lnk::{parse_shortcut, read_shortcut_bytes, scan_shortcuts, LocalFileSystem};
use crate::paths::{normalize_windows_path, start_menu_scopes};
use crate::png::{dib_to_rgba, encode_rgba};
pub(crate) use crate::windows_logic::REQUESTED_ICON_SIZE;
use crate::windows_logic::{
    image_name_from_buffer, is_shortcut_path, shortcuts_to_app_entries, IMAGE_NAME_BUFFER,
};
use crate::{AppEntry, FrontmostApp, PlatformError};

pub fn default_search_scopes() -> Vec<PathBuf> {
    start_menu_scopes(|key| std::env::var_os(key).map(PathBuf::from))
}

/// Scans the Start Menu scopes for shortcuts.
///
/// The walk and the `.lnk` parsing live in [`crate::lnk`], which is pure and
/// covered by tests on macOS; this is the thin binding to the real file
/// system. The entry keeps the shortcut's own path, so launching it preserves
/// the shortcut's working directory, arguments and elevation requirement.
pub fn scan_applications() -> Vec<AppEntry> {
    let scopes = default_search_scopes();
    shortcuts_to_app_entries(scan_shortcuts(&LocalFileSystem, &scopes))
}

pub fn scan_applications_with_options(include_system_settings: bool) -> Vec<AppEntry> {
    let mut entries = scan_applications();
    if include_system_settings {
        entries.extend(crate::windows_system_settings_entries());
    }
    entries
}

/// Reads a shortcut file if `path` names one, otherwise nothing to read.
fn shortcut_info(path: &str) -> Option<crate::lnk::ShortcutInfo> {
    if !is_shortcut_path(path) {
        return None;
    }
    let bytes = read_shortcut_bytes(std::path::Path::new(path), |target| {
        std::fs::File::open(target)
    })?;
    parse_shortcut(&bytes)
}

fn shell_execute(target: &str) -> Result<(), PlatformError> {
    let operation = HSTRING::from("open");
    let file = HSTRING::from(target);
    let result = unsafe {
        ShellExecuteW(
            None,
            PCWSTR::from_raw(operation.as_ptr()),
            PCWSTR::from_raw(file.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    if result.0 as isize > 32 {
        Ok(())
    } else {
        Err(PlatformError::LaunchFailed(target.to_string()))
    }
}

pub fn launch_application(path: &str) -> Result<(), PlatformError> {
    shell_execute(path)
}

/// Opens a target the caller already validated.
///
/// Which values may be opened is decided in `flickdash-core`'s open target
/// rules, so no policy is repeated here: a `mailto:` link and an absolute
/// local path both reach the shell, and a relative path never arrives because
/// the core refuses it first.
pub fn open_target(target: &str) -> Result<(), PlatformError> {
    shell_execute(target)
}

/// The application the user was in before the launcher appeared.
///
/// The handle returned here is the one `activate_application` later switches
/// back to, so a foreground window that cannot actually be activated — a
/// dialog of a process that is not ours, a tool window — is walked up to its
/// owner. A window of our own process means the launcher is already in front,
/// which the caller reports as "no previous application".
pub fn frontmost_application() -> Option<FrontmostApp> {
    unsafe {
        let own_process_id = GetCurrentProcessId();
        let chain = owner_chain(GetForegroundWindow());
        let selected = focus_restore_window(chain.iter(), own_process_id)?;
        let name = process_name(selected.process_id)
            .and_then(|image| process_display_name(&image))
            .and_then(|name| friendly_process_name(&name).or(Some(name)))
            .unwrap_or_default();
        Some(FrontmostApp {
            id: selected.handle.to_string(),
            name,
        })
    }
}

pub fn frontmost_application_pid() -> Option<u32> {
    unsafe {
        let own_process_id = GetCurrentProcessId();
        let chain = owner_chain(GetForegroundWindow());
        let selected = focus_restore_window(chain.iter(), own_process_id)?;
        if selected.process_id > 0 {
            Some(selected.process_id)
        } else {
            None
        }
    }
}

/// The foreground window followed by its owner windows, bounded so a malformed
/// chain cannot loop.
unsafe fn owner_chain(mut window: HWND) -> Vec<WindowInfo> {
    let mut chain = Vec::new();
    for _ in 0..=MAX_OWNER_HOPS {
        if window.is_invalid() {
            break;
        }
        chain.push(window_info(window));
        let Ok(owner) = GetWindow(window, GW_OWNER) else {
            break;
        };
        if owner.is_invalid() {
            break;
        }
        window = owner;
    }
    chain
}

/// Reads the properties of a window that decide whether it is usable.
unsafe fn window_info(window: HWND) -> WindowInfo {
    if window.is_invalid() {
        return WindowInfo::MISSING;
    }
    let mut process_id = 0u32;
    let thread_id = GetWindowThreadProcessId(window, Some(&mut process_id));
    let ex_style = GetWindowLongPtrW(window, GWL_EXSTYLE) as u32;
    let owner = GetWindow(window, GW_OWNER)
        .map(|owner| !owner.is_invalid())
        .unwrap_or(false);
    WindowInfo {
        handle: window.0 as usize,
        process_id,
        thread_id,
        visible: IsWindowVisible(window).as_bool(),
        tool_window: ex_style & WS_EX_TOOLWINDOW.0 != 0,
        owned: owner,
        minimized: IsIconic(window).as_bool(),
    }
}

/// Image path of a running process, used to resolve its application icon.
pub(crate) fn process_image_path(process_id: u32) -> Option<String> {
    unsafe { process_name(process_id) }
}

/// Image path of a process, as reported by the kernel.
unsafe fn process_name(process_id: u32) -> Option<String> {
    if process_id == 0 {
        return None;
    }
    let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process_id) else {
        return None;
    };
    let name = query_image_name(handle);
    let _ = CloseHandle(handle);
    name
}

pub(super) unsafe fn query_image_name(handle: HANDLE) -> Option<String> {
    let mut buffer = [0u16; IMAGE_NAME_BUFFER];
    let mut length = buffer.len() as u32;
    let written = QueryFullProcessImageNameW(
        handle,
        PROCESS_NAME_WIN32,
        PWSTR(buffer.as_mut_ptr()),
        &mut length,
    );
    if written.is_err() {
        return None;
    }
    Some(image_name_from_buffer(&buffer, length as usize))
}

pub fn activate_application(id: &str) -> Result<(), PlatformError> {
    let Some(handle) = window_handle_from_id(id) else {
        return Err(PlatformError::ApplicationNotRunning(id.to_string()));
    };
    let window = HWND(handle as *mut core::ffi::c_void);
    unsafe {
        let _ = ShowWindow(window, SW_RESTORE);
        if SetForegroundWindow(window).as_bool() {
            Ok(())
        } else {
            Err(PlatformError::LaunchFailed(id.to_string()))
        }
    }
}

fn windows_process_stem(value: &str) -> String {
    let name = value
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or(value)
        .to_lowercase();
    name.strip_suffix(".exe").unwrap_or(&name).to_string()
}

fn matching_windows_pids(id: &str) -> Vec<u32> {
    let target = windows_process_stem(id);
    if target.is_empty() {
        return Vec::new();
    }
    let Ok(list) = crate::processes::list_processes() else {
        return Vec::new();
    };
    list.into_iter()
        .filter(|entry| windows_process_stem(&entry.name) == target)
        .map(|entry| entry.pid)
        .collect()
}

pub fn is_application_running(id: &str) -> bool {
    !matching_windows_pids(id).is_empty()
}

pub fn hide_application(id: &str) -> Result<(), PlatformError> {
    Err(PlatformError::Unsupported(id.to_string()))
}

pub fn quit_application(id: &str, force: bool) -> Result<(), PlatformError> {
    let pids = matching_windows_pids(id);
    if pids.is_empty() {
        return Err(PlatformError::ApplicationNotRunning(id.to_string()));
    }
    let mut last_err = None;
    let mut killed = false;
    for pid in pids {
        match crate::processes::kill_process(pid, force) {
            Ok(()) => killed = true,
            Err(err) => last_err = Some(err),
        }
    }
    if killed {
        Ok(())
    } else {
        Err(last_err.unwrap_or_else(|| PlatformError::OpenFailed(id.to_string())))
    }
}

pub fn restart_application(id: &str, path: &str) -> Result<(), PlatformError> {
    let key = if is_application_running(id) { id } else { path };
    if is_application_running(key) {
        quit_application(key, false)?;
        for _ in 0..20 {
            if !is_application_running(key) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    }
    launch_application(path)
}

/// Brings the launcher's own window to the foreground.
///
/// The panel starts hidden, so `ShowWindow` has to run first: `SetForegroundWindow`
/// on a window that has nothing on screen either fails or leaves the panel
/// behind. Windows also refuses to hand the foreground to a process that does
/// not already own it, which is why the input queues of the two threads are
/// attached for the duration of the switch; the decision of whether that is
/// needed at all is the pure function in [`crate::focus`].
pub fn activate_self() -> Result<(), PlatformError> {
    unsafe {
        let process_id = GetCurrentProcessId();
        let own_thread = GetCurrentThreadId();
        let mut collection = WindowCollection {
            process_id,
            windows: Vec::new(),
        };
        let _ = EnumWindows(
            Some(collect_process_windows),
            LPARAM(&mut collection as *mut WindowCollection as isize),
        );
        let Some(window) = choose_own_window(&collection.windows) else {
            return Err(PlatformError::ApplicationNotRunning(
                "the launcher has no window to activate".to_string(),
            ));
        };
        let handle = HWND(window.handle as *mut core::ffi::c_void);
        match show_action(window) {
            ShowAction::Restore => {
                let _ = ShowWindow(handle, SW_RESTORE);
            }
            ShowAction::Show => {
                let _ = ShowWindow(handle, SW_SHOW);
            }
            ShowAction::Nothing => {}
        }

        let foreground = GetForegroundWindow();
        let foreground_thread = if foreground.is_invalid() {
            None
        } else {
            Some(GetWindowThreadProcessId(foreground, None))
        };
        let attach =
            needs_input_attach(foreground_thread, Some(window.thread_id), Some(own_thread));
        let attached = attach
            && foreground_thread
                .is_some_and(|thread| AttachThreadInput(own_thread, thread, true).as_bool());

        let activated = SetForegroundWindow(handle).as_bool();

        if attached {
            if let Some(thread) = foreground_thread {
                let _ = AttachThreadInput(own_thread, thread, false);
            }
        }
        if activated {
            Ok(())
        } else {
            Err(PlatformError::LaunchFailed(
                "could not take the foreground".to_string(),
            ))
        }
    }
}

/// Windows of one process, gathered by the enumeration callback.
struct WindowCollection {
    process_id: u32,
    windows: Vec<WindowInfo>,
}

unsafe extern "system" fn collect_process_windows(
    window: HWND,
    data: LPARAM,
) -> windows::core::BOOL {
    let collection = &mut *(data.0 as *mut WindowCollection);
    let info = window_info(window);
    if info.process_id == collection.process_id {
        collection.windows.push(info);
    }
    windows::core::BOOL(1)
}

/// PNG bytes for the icon of an application or a shortcut.
///
/// Returns `None` whenever no icon can be produced: the file is missing, the
/// shell reports no icon, or the device context could not be created. The
/// caller already treats that as "show no icon", so guessing is never useful.
pub fn application_icon(path: &str) -> Option<Vec<u8>> {
    if let Some(source) = icon_source(path) {
        if let Some(png) = unsafe { render_icon_png(&source.path, source.index) } {
            return Some(png);
        }
        if let Ok(canon) = std::fs::canonicalize(&source.path) {
            let canon_str = canon.to_string_lossy();
            let clean = canon_str.strip_prefix(r"\\?\").unwrap_or(&canon_str);
            if clean != source.path {
                if let Some(png) = unsafe { render_icon_png(clean, source.index) } {
                    return Some(png);
                }
            }
        }
        if source.path != path {
            if let Some(png) = unsafe { render_icon_png(path, 0) } {
                return Some(png);
            }
        }
        return None;
    }
    unsafe { render_icon_png(path, 0) }
}

/// Which file, and which icon inside it, belongs to this entry.
fn icon_source(path: &str) -> Option<crate::lnk::IconSource> {
    if let Some(info) = shortcut_info(path) {
        let directory = crate::lnk::parent_directory(path);
        return info.icon_source(
            directory.as_deref(),
            info.resolve_target(directory.as_deref(), &environment)
                .as_deref(),
            &environment,
        );
    }
    let normalized = normalize_windows_path(path).unwrap_or_else(|| path.to_string());
    Some(crate::lnk::IconSource {
        path: normalized,
        index: 0,
    })
}

/// Environment lookup used while expanding `%VARIABLE%` references.
fn environment(key: &str) -> Option<String> {
    std::env::var_os(key).map(|value| value.to_string_lossy().to_string())
}

/// Asks the shell for an icon handle.
///
/// `SHDefExtractIconW` is tried first because it accepts a pixel size, which is
/// the only way to get anything larger than the 32x32 "large" icon at standard
/// DPI. The `SHGetFileInfoW` path is the fallback for files the shell will not
/// extract from directly, and for shortcuts that carry no icon of their own.
unsafe fn load_icon(path: &str, index: i32) -> Option<HICON> {
    let wide = HSTRING::from(path);
    let raw = PCWSTR::from_raw(wide.as_ptr());

    let mut large = HICON::default();
    if SHDefExtractIconW(raw, index, 0, Some(&mut large), None, REQUESTED_ICON_SIZE).is_ok()
        && !large.is_invalid()
    {
        return Some(large);
    }

    // A negative index is a resource identifier, which only
    // `SHDefExtractIconW` understands; `ExtractIconExW` takes a zero based
    // index, so it is skipped for those and the shell's own icon is used.
    if index >= 0 {
        let mut extracted = HICON::default();
        if ExtractIconExW(raw, index, Some(&mut extracted), None, 1) > 0 && !extracted.is_invalid()
        {
            return Some(extracted);
        }
    }

    let mut file_info = SHFILEINFOW::default();
    let flags = SHGFI_ICON | SHGFI_LARGEICON;
    let result = SHGetFileInfoW(
        raw,
        FILE_FLAGS_AND_ATTRIBUTES(0),
        Some(&mut file_info),
        core::mem::size_of::<SHFILEINFOW>() as u32,
        flags,
    );
    if result == 0 || file_info.hIcon.is_invalid() {
        return None;
    }
    Some(file_info.hIcon)
}

unsafe fn render_icon_png(path: &str, index: i32) -> Option<Vec<u8>> {
    let icon = load_icon(path, index)?;
    let result = draw_icon_to_png(icon);
    let _ = DestroyIcon(icon);
    result
}

/// Draws an icon into a 64x64 32 bpp bitmap and encodes it as a PNG.
unsafe fn draw_icon_to_png(icon: HICON) -> Option<Vec<u8>> {
    let layout = DibLayout::target()?;
    let natural = icon_natural_size(icon);

    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: core::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: layout.width as i32,
            // A negative height asks for a top-down bitmap, which is the row
            // order the PNG encoder expects.
            biHeight: -(layout.height as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..BITMAPINFOHEADER::default()
        },
        ..BITMAPINFO::default()
    };

    let dc = CreateCompatibleDC(None);
    if dc.is_invalid() {
        return None;
    }
    let mut bits: *mut core::ffi::c_void = core::ptr::null_mut();
    let Ok(bitmap) = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0) else {
        let _ = DeleteDC(dc);
        return None;
    };
    if bits.is_null() {
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(dc);
        return None;
    }
    let previous = SelectObject(dc, bitmap.into());
    // Drop restores the stock object and releases both the bitmap and the DC,
    // including on the early returns below.
    let device = IconDevice {
        dc,
        bitmap,
        previous_object: previous,
    };

    // `CreateDIBSection` does not clear the pixels, and an icon with
    // transparency would otherwise show the previous contents of the pages.
    core::ptr::write_bytes(bits as *mut u8, 0, layout.size_image);

    let (x, y, width, height) = icon_destination(natural);
    DrawIconEx(dc, x, y, icon, width, height, 0, None, DI_NORMAL).ok()?;
    // GDI batches drawing commands; without a flush the pixels read below may
    // still be empty.
    let _ = GdiFlush();

    let pixels = core::slice::from_raw_parts(bits as *const u8, layout.size_image);
    let mut rgba = dib_to_rgba(pixels, layout.width, layout.height, layout.stride, false)?;
    let has_alpha = rgba.as_chunks::<4>().0.iter().any(|px| px[3] != 0);
    if !has_alpha {
        let has_rgb = rgba
            .as_chunks::<4>()
            .0
            .iter()
            .any(|px| px[0] != 0 || px[1] != 0 || px[2] != 0);
        if !has_rgb {
            return None;
        }
        for px in rgba.as_chunks_mut::<4>().0 {
            if px[0] != 0 || px[1] != 0 || px[2] != 0 {
                px[3] = 0xff;
            }
        }
    }
    let png = encode_rgba(&rgba, layout.width, layout.height)?;
    drop(device);
    Some(png)
}

/// Releases the device context and bitmap an icon was drawn into.
struct IconDevice {
    dc: HDC,
    bitmap: HBITMAP,
    previous_object: HGDIOBJ,
}

impl Drop for IconDevice {
    fn drop(&mut self) {
        unsafe {
            let _ = SelectObject(self.dc, self.previous_object);
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

/// Natural size of an icon, for keeping its aspect ratio while drawing.
///
/// Reading the size back out of the bitmaps is the only way to learn what the
/// shell actually produced, which is not the size that was asked for. Both
/// bitmaps are owned by this function once `GetIconInfo` returns, and a
/// monochrome icon reports the same handle twice, so the release list comes
/// from [`crate::icon`] rather than being assembled here.
unsafe fn icon_natural_size(icon: HICON) -> Option<(u32, u32)> {
    let mut info: ICONINFO = core::mem::zeroed();
    if GetIconInfo(icon, &mut info).is_err() {
        return None;
    }
    let color = bitmap_size(info.hbmColor);
    let mask = bitmap_size(info.hbmMask);
    for handle in icon_bitmaps_to_release(info.hbmColor.0 as usize, info.hbmMask.0 as usize) {
        let _ = DeleteObject(HBITMAP(handle as *mut core::ffi::c_void).into());
    }
    icon::icon_natural_size(color, mask)
}

unsafe fn bitmap_size(bitmap: HBITMAP) -> Option<(u32, u32)> {
    if bitmap.is_invalid() {
        return None;
    }
    let mut description = BITMAP::default();
    let written = GetObjectW(
        bitmap.into(),
        core::mem::size_of::<BITMAP>() as i32,
        Some(&mut description as *mut BITMAP as *mut core::ffi::c_void),
    );
    if (written as usize) < core::mem::size_of::<BITMAP>() {
        return None;
    }
    let width = description.bmWidth.max(0) as u32;
    // The height can be negative for a top-down bitmap, and the mask of a
    // monochrome icon is twice as tall as the icon itself; both readings are
    // handled by the pure function above.
    let height = description.bmHeight.unsigned_abs();
    if width == 0 || height == 0 {
        None
    } else {
        Some((width, height))
    }
}

fn rect_to_screen_rect(rect: RECT) -> ScreenRect {
    ScreenRect::new(
        f64::from(rect.left),
        f64::from(rect.top),
        f64::from((rect.right - rect.left).max(0)),
        f64::from((rect.bottom - rect.top).max(0)),
    )
}

unsafe fn foreground_candidate() -> Option<WindowsForegroundCandidate> {
    let foreground = GetForegroundWindow();
    if foreground.0.is_null() {
        return None;
    }
    let mut foreground_pid = 0u32;
    GetWindowThreadProcessId(foreground, Some(&mut foreground_pid));
    let ex_style = GetWindowLongPtrW(foreground, GWL_EXSTYLE) as u32;
    let topmost = (ex_style & WS_EX_TOPMOST.0) != 0;
    let mut window_rect = RECT::default();
    let bounds = if GetWindowRect(foreground, &mut window_rect).is_ok() {
        rect_to_screen_rect(window_rect)
    } else {
        ScreenRect::new(0.0, 0.0, 0.0, 0.0)
    };
    let monitor_handle = MonitorFromWindow(foreground, MONITOR_DEFAULTTONEAREST);
    let mut monitor_info = MONITORINFO {
        cbSize: core::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let monitor = if !monitor_handle.0.is_null()
        && GetMonitorInfoW(monitor_handle, &mut monitor_info).as_bool()
    {
        rect_to_screen_rect(monitor_info.rcMonitor)
    } else {
        bounds
    };
    Some(WindowsForegroundCandidate {
        pid: foreground_pid,
        process_name: process_name(foreground_pid),
        topmost,
        bounds,
        monitor,
    })
}

pub fn should_dismiss_on_blur(_own_id: &str) -> bool {
    unsafe {
        let own_pid = GetCurrentProcessId();
        let candidate = foreground_candidate();
        should_dismiss_on_windows_blur(own_pid, candidate.as_ref())
    }
}

static OUTSIDE_MONITOR_GEN: AtomicU64 = AtomicU64::new(0);

pub fn stop_outside_dismiss_monitor() {
    OUTSIDE_MONITOR_GEN.fetch_add(1, Ordering::SeqCst);
}

pub fn start_outside_dismiss_monitor(
    panel_window: *mut core::ffi::c_void,
    own_id: String,
    _previous_app_id: Option<String>,
    on_dismiss: impl Fn() + Send + Sync + 'static,
) {
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, VK_LBUTTON, VK_MBUTTON, VK_RBUTTON,
    };

    let generation = OUTSIDE_MONITOR_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    let panel_addr = panel_window as usize;
    let _ = std::thread::Builder::new()
        .name("flickdash-blur-watch".into())
        .spawn(move || unsafe {
            let panel_hwnd = HWND(panel_addr as *mut core::ffi::c_void);
            let buttons_down = || {
                let left = (GetAsyncKeyState(VK_LBUTTON.0 as i32) as u16 & 0x8000) != 0;
                let right = (GetAsyncKeyState(VK_RBUTTON.0 as i32) as u16 & 0x8000) != 0;
                let middle = (GetAsyncKeyState(VK_MBUTTON.0 as i32) as u16 & 0x8000) != 0;
                left || right || middle
            };
            let mut prev_down = buttons_down();
            while OUTSIDE_MONITOR_GEN.load(Ordering::SeqCst) == generation {
                std::thread::sleep(Duration::from_millis(50));
                if OUTSIDE_MONITOR_GEN.load(Ordering::SeqCst) != generation {
                    break;
                }
                if !panel_hwnd.0.is_null() {
                    if !IsWindowVisible(panel_hwnd).as_bool() {
                        break;
                    }
                    if GetForegroundWindow() == panel_hwnd {
                        break;
                    }
                }
                let down = buttons_down();
                let clicked = down && !prev_down;
                prev_down = down;
                if !clicked {
                    continue;
                }
                if !should_dismiss_on_blur(&own_id) {
                    continue;
                }
                if !panel_hwnd.0.is_null() {
                    let mut cursor = POINT::default();
                    let mut rect = RECT::default();
                    if GetCursorPos(&mut cursor).is_ok()
                        && GetWindowRect(panel_hwnd, &mut rect).is_ok()
                        && cursor.x >= rect.left
                        && cursor.x < rect.right
                        && cursor.y >= rect.top
                        && cursor.y < rect.bottom
                    {
                        continue;
                    }
                }
                if OUTSIDE_MONITOR_GEN
                    .compare_exchange(
                        generation,
                        generation + 1,
                        Ordering::SeqCst,
                        Ordering::SeqCst,
                    )
                    .is_ok()
                {
                    on_dismiss();
                }
                break;
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn icon_size_matches_the_front_end_expectation() {
        assert_eq!(REQUESTED_ICON_SIZE, crate::ICON_SIZE);
    }

    #[test]
    fn rejects_paths_that_are_not_shortcuts() {
        assert!(shortcut_info("C:\\Program Files\\App\\App.exe").is_none());
        assert!(shortcut_info("").is_none());
    }

    // The layout of a Shell Link file, as far as the parser needs it.
    //
    // The constants and the byte layout live in `crate::lnk`, but they are
    // private to that module, so the pieces a fixture needs are repeated
    // here. Only the parts the parser reads are written: the header, a local
    // link information block, the name string and a terminator.
    const FIXTURE_HEADER_SIZE: usize = 76;
    const FIXTURE_LINK_CLSID: [u8; 16] = [
        0x01, 0x14, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00, 0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
        0x46,
    ];
    const FIXTURE_HAS_LINK_INFO: u32 = 0x0000_0002;
    const FIXTURE_HAS_NAME: u32 = 0x0000_0004;
    const FIXTURE_IS_UNICODE: u32 = 0x0000_0080;
    const FIXTURE_VOLUME_ID_AND_LOCAL_BASE_PATH: u32 = 0x0000_0001;
    const FIXTURE_LINK_INFO_MIN_SIZE: u32 = 28;

    /// Header of a synthetic Shell Link file.
    fn fixture_header(flags: u32, icon_index: i32) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(FIXTURE_HEADER_SIZE);
        bytes.extend_from_slice(&(FIXTURE_HEADER_SIZE as u32).to_le_bytes());
        bytes.extend_from_slice(&FIXTURE_LINK_CLSID);
        bytes.extend_from_slice(&flags.to_le_bytes());
        // File attributes, the three timestamps and the file size.
        bytes.extend_from_slice(&0u32.to_le_bytes());
        bytes.extend_from_slice(&[0u8; 24]);
        bytes.extend_from_slice(&0u32.to_le_bytes());
        bytes.extend_from_slice(&(icon_index as u32).to_le_bytes());
        // Show command, hot key and the reserved bytes.
        bytes.extend_from_slice(&1u32.to_le_bytes());
        bytes.extend_from_slice(&[0u8; 12]);
        assert_eq!(bytes.len(), FIXTURE_HEADER_SIZE, "header layout changed");
        bytes
    }

    /// Link information block with a local base path, in the classic layout.
    fn fixture_local_link_info(base: &str, suffix: &str) -> Vec<u8> {
        let header_size = FIXTURE_LINK_INFO_MIN_SIZE;
        let base_offset = header_size as usize;
        let suffix_offset = base_offset + base.len() + 1;
        let mut strings = Vec::new();
        strings.extend_from_slice(base.as_bytes());
        strings.push(0);
        strings.extend_from_slice(suffix.as_bytes());
        strings.push(0);

        let mut bytes = Vec::new();
        bytes.extend_from_slice(&0u32.to_le_bytes());
        bytes.extend_from_slice(&header_size.to_le_bytes());
        bytes.extend_from_slice(&FIXTURE_VOLUME_ID_AND_LOCAL_BASE_PATH.to_le_bytes());
        bytes.extend_from_slice(&header_size.to_le_bytes());
        bytes.extend_from_slice(&(base_offset as u32).to_le_bytes());
        bytes.extend_from_slice(&0u32.to_le_bytes());
        bytes.extend_from_slice(&(suffix_offset as u32).to_le_bytes());
        bytes.extend_from_slice(&strings);
        let size = bytes.len() as u32;
        bytes[0..4].copy_from_slice(&size.to_le_bytes());
        bytes
    }

    /// A `StringData` section: a 16 bit character count followed by the text.
    fn fixture_string_data(text: &str) -> Vec<u8> {
        let units: Vec<u16> = text.encode_utf16().collect();
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&(units.len() as u16).to_le_bytes());
        for unit in units {
            bytes.extend_from_slice(&unit.to_le_bytes());
        }
        bytes
    }

    /// Terminator of the extra data section: a size below the minimum.
    fn fixture_terminator() -> Vec<u8> {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&0u32.to_le_bytes());
        bytes
    }

    /// A synthetic shortcut file pointing at a file in the system directory.
    fn fixture_shortcut_bytes(label: &str) -> Vec<u8> {
        let mut bytes = fixture_header(
            FIXTURE_HAS_LINK_INFO | FIXTURE_HAS_NAME | FIXTURE_IS_UNICODE,
            0,
        );
        bytes.extend_from_slice(&fixture_local_link_info(
            "C:\\Windows\\System32",
            "notepad.exe",
        ));
        bytes.extend_from_slice(&fixture_string_data(label));
        bytes.extend_from_slice(&fixture_terminator());
        bytes
    }

    /// Writes a synthetic shortcut into a temporary directory.
    ///
    /// The directory is created by `tempfile`, so it lives below the
    /// system's temporary directory and is removed when the value is
    /// dropped.
    fn write_fixture_shortcut(directory: &Path, name: &str, label: &str) -> std::path::PathBuf {
        let path = directory.join(name);
        std::fs::write(&path, fixture_shortcut_bytes(label)).expect("writes the fixture");
        path
    }

    #[test]
    fn default_search_scopes_point_at_real_start_menu_locations() {
        let scopes = default_search_scopes();
        assert!(!scopes.is_empty(), "no Start Menu scope was found");

        let mut seen: Vec<String> = Vec::new();
        for scope in &scopes {
            let text = scope.to_string_lossy().replace('/', "\\");
            assert!(
                text.to_lowercase().contains("start menu"),
                "scope is not a Start Menu directory: {text}"
            );
            assert!(
                text.len() > 3
                    && text.as_bytes()[1] == b':'
                    && text.as_bytes()[0].is_ascii_alphabetic(),
                "scope is not an absolute drive path: {text}"
            );
            assert!(!seen.contains(&text), "scope listed twice: {text}");
            seen.push(text);
        }
    }

    #[test]
    fn shortcut_info_parses_a_synthetic_shortcut_file() {
        let directory = tempfile::tempdir().expect("creates a temporary directory");
        let path = write_fixture_shortcut(directory.path(), "Flickdash Fixture.lnk", "Flickdash");
        let text = path.to_string_lossy().to_string();

        let info = shortcut_info(&text).expect("the fixture is a shortcut");
        assert_eq!(info.label.as_deref(), Some("Flickdash"));
        assert_eq!(
            info.target.as_deref(),
            Some("C:\\Windows\\System32\\notepad.exe")
        );
    }

    #[test]
    fn shortcut_info_rejects_files_that_are_not_shortcuts() {
        let directory = tempfile::tempdir().expect("creates a temporary directory");
        let plain = directory.path().join("plain.txt");
        std::fs::write(&plain, b"not a shortcut").expect("writes the file");

        assert!(shortcut_info(&plain.to_string_lossy()).is_none());
        assert!(shortcut_info(&directory.path().to_string_lossy()).is_none());

        let missing = directory.path().join("Missing.lnk");
        assert!(shortcut_info(&missing.to_string_lossy()).is_none());
    }

    #[test]
    fn scan_shortcuts_finds_a_fixture_in_a_synthetic_directory() {
        let directory = tempfile::tempdir().expect("creates a temporary directory");
        write_fixture_shortcut(directory.path(), "Flickdash Fixture.lnk", "Flickdash");

        let found = scan_shortcuts(&LocalFileSystem, &[directory.path().to_path_buf()]);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].title, "Flickdash Fixture");
        assert_eq!(
            found[0].target.as_deref(),
            Some("C:\\Windows\\System32\\notepad.exe")
        );
    }

    #[test]
    fn scan_applications_only_reports_shortcut_entries() {
        // The real Start Menu is read here, so only the shape of the result
        // is checked: every entry names a shortcut file.
        for entry in scan_applications() {
            assert!(
                entry.path.to_lowercase().ends_with(".lnk"),
                "entry is not a shortcut: {path}",
                path = entry.path
            );
            assert!(!entry.title.is_empty(), "entry has no title");
        }
    }

    #[test]
    fn window_ids_that_are_not_handles_are_rejected() {
        // Only the parsing is exercised; no window is shown or activated.
        assert_eq!(window_handle_from_id("1441792"), Some(1441792));
        assert_eq!(window_handle_from_id("0"), None);
        assert_eq!(window_handle_from_id(""), None);
        assert_eq!(window_handle_from_id("-1"), None);
        assert_eq!(window_handle_from_id("not-a-window"), None);
        assert_eq!(window_handle_from_id("0x1000"), None);
    }

    #[test]
    fn a_null_window_handle_is_reported_as_missing() {
        let window = HWND(core::ptr::null_mut());
        let info = unsafe { window_info(window) };
        assert_eq!(info, WindowInfo::MISSING);
    }

    #[test]
    fn the_current_process_image_name_is_an_executable() {
        // The process is this one, opened for reading only.
        let handle = unsafe {
            OpenProcess(
                PROCESS_QUERY_LIMITED_INFORMATION,
                false,
                GetCurrentProcessId(),
            )
        };
        assert!(handle.is_ok(), "the current process can be opened");
        let handle = handle.expect("the current process can be opened");
        let name = unsafe { query_image_name(handle) };
        let _ = unsafe { CloseHandle(handle) };

        let name = name.expect("the image name is readable");
        assert!(!name.is_empty());
        assert!(
            name.to_lowercase().ends_with(".exe"),
            "the image name is not an executable: {name}"
        );
    }
}
