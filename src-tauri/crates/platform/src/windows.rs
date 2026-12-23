use std::path::PathBuf;

use windows::core::{HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GdiFlush, GetObjectW,
    SelectObject, BITMAP, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HBITMAP, HDC,
    HGDIOBJ,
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
    DestroyIcon, DrawIconEx, EnumWindows, GetForegroundWindow, GetIconInfo, GetWindow,
    GetWindowLongPtrW, GetWindowThreadProcessId, IsIconic, IsWindowVisible, SetForegroundWindow,
    ShowWindow, DI_NORMAL, GWL_EXSTYLE, GW_OWNER, HICON, ICONINFO, SW_RESTORE, SW_SHOW,
    SW_SHOWNORMAL, WS_EX_TOOLWINDOW,
};

use crate::focus::{
    choose_own_window, focus_restore_window, friendly_process_name, needs_input_attach,
    process_display_name, show_action, window_handle_from_id, ShowAction, WindowInfo,
    MAX_OWNER_HOPS,
};
use crate::icon::{self, icon_bitmaps_to_release, icon_destination, DibLayout};
use crate::lnk::{parse_shortcut, read_shortcut_bytes, scan_shortcuts, LocalFileSystem};
use crate::paths::{is_shortcut_file_name, normalize_windows_path, start_menu_scopes};
use crate::png::{dib_to_rgba, encode_rgba};
use crate::{AppEntry, FrontmostApp, PlatformError};

/// Edge length, in pixels, requested from the shell for an application icon.
/// Must stay equal to [`crate::ICON_SIZE`], which the front end relies on.
pub(crate) const REQUESTED_ICON_SIZE: u32 = 64;
/// Width of the buffer `QueryFullProcessImageNameW` fills in. Windows paths
/// can be up to 32767 characters, but the name shown to users only needs the
/// file name, so a much smaller buffer is enough and a longer path is simply
/// truncated by the API rather than overflowing.
const IMAGE_NAME_BUFFER: usize = 1024;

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
    scan_shortcuts(&LocalFileSystem, &scopes)
        .into_iter()
        .map(|shortcut| AppEntry {
            path: shortcut.path.to_string_lossy().to_string(),
            bundle_id: None,
            title: shortcut.title,
            version: None,
            keywords: shortcut.keywords,
        })
        .collect()
}

/// Reads a shortcut file if `path` names one, otherwise nothing to read.
fn shortcut_info(path: &str) -> Option<crate::lnk::ShortcutInfo> {
    let name = path.rsplit(['\\', '/']).next()?;
    if !is_shortcut_file_name(name) {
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

unsafe fn query_image_name(handle: HANDLE) -> Option<String> {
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
    let length = (length as usize).min(buffer.len());
    Some(String::from_utf16_lossy(&buffer[..length]))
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
    let source = icon_source(path)?;
    unsafe { render_icon_png(&source.path, source.index) }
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
    let rgba = dib_to_rgba(pixels, layout.width, layout.height, layout.stride, false)?;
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

pub fn should_dismiss_on_blur(_own_id: &str) -> bool {
    unsafe {
        use windows::Win32::UI::Input::KeyboardAndMouse::{
            GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON,
        };
        use windows::Win32::UI::WindowsAndMessaging::{
            GetForegroundWindow, GetWindowLongW, GetWindowThreadProcessId, GWL_EXSTYLE,
            WS_EX_TOOLWINDOW,
        };

        if (GetAsyncKeyState(VK_LBUTTON.0 as i32) as u16 & 0x8000) != 0
            || (GetAsyncKeyState(VK_RBUTTON.0 as i32) as u16 & 0x8000) != 0
        {
            return true;
        }
        let foreground = GetForegroundWindow();
        if foreground.0.is_null() {
            return false;
        }
        let mut foreground_pid = 0u32;
        GetWindowThreadProcessId(foreground, Some(&mut foreground_pid));
        if foreground_pid == GetCurrentProcessId() {
            return false;
        }
        let ex_style = GetWindowLongW(foreground, GWL_EXSTYLE) as u32;
        (ex_style & WS_EX_TOOLWINDOW.0) == 0
    }
}
