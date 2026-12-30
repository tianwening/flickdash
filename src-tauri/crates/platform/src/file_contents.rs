//! Local operating-system document index adapters. Only result paths leave the
//! adapter. Spotlight and Windows Search retain ownership of the indexed text.

#[cfg(any(target_os = "windows", test))]
use std::path::Path;
use std::path::PathBuf;

#[cfg(target_os = "macos")]
mod macos;

/// Dedicated CLI flag used when spawning Flickdash itself as an isolated
/// Windows Search COM/OLE DB query helper subprocess.
pub const WINDOWS_SEARCH_HELPER_ARG: &str = "--flickdash-wsearch-helper";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchError {
    Unavailable,
    TimedOut,
    TooBroad,
    Cancelled,
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
use std::{
    io::{Read, Write},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

#[cfg(any(target_os = "macos", target_os = "windows"))]
const QUERY_TIMEOUT: Duration = Duration::from_secs(12);
#[cfg(any(target_os = "macos", target_os = "windows"))]
const MAX_OUTPUT_BYTES: usize = 24 * 1024 * 1024;
#[cfg(target_os = "windows")]
const MAX_HELPER_SQL_BYTES: usize = 128 * 1024;

#[cfg(any(target_os = "macos", target_os = "windows"))]
fn read_result_paths(
    mut command: Command,
    stdin_bytes: Option<&[u8]>,
    deadline: Instant,
    remaining: usize,
    cancelled: &impl Fn() -> bool,
) -> Result<Vec<u8>, SearchError> {
    if cancelled() {
        return Err(SearchError::Cancelled);
    }
    if Instant::now() >= deadline {
        return Err(SearchError::TimedOut);
    }
    if stdin_bytes.is_some() {
        command.stdin(Stdio::piped());
    } else {
        command.stdin(Stdio::null());
    }
    let mut child = command
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| SearchError::Unavailable)?;
    let stdout = child.stdout.take().expect("piped stdout");
    let reader = thread::spawn(move || {
        let mut bytes = Vec::new();
        stdout
            .take((remaining + 1) as u64)
            .read_to_end(&mut bytes)?;
        Ok::<_, std::io::Error>(bytes)
    });
    let writer = stdin_bytes.map(|payload| {
        let mut stdin = child.stdin.take().expect("piped stdin");
        let owned = payload.to_vec();
        thread::spawn(move || {
            let _ = stdin.write_all(&owned);
            let _ = stdin.flush();
        })
    });
    let status = loop {
        let result = if cancelled() {
            Err(SearchError::Cancelled)
        } else if Instant::now() >= deadline {
            Err(SearchError::TimedOut)
        } else {
            match child.try_wait() {
                Ok(Some(status)) => break Ok(status),
                Ok(None) => {
                    thread::sleep(Duration::from_millis(15));
                    continue;
                }
                Err(_) => Err(SearchError::Unavailable),
            }
        };
        let _ = child.kill();
        let _ = child.wait();
        break result;
    };
    if let Some(handle) = writer {
        let _ = handle.join();
    }
    let output = reader.join();
    let status = status?;
    let bytes = output
        .map_err(|_| SearchError::Unavailable)?
        .map_err(|_| SearchError::Unavailable)?;
    if bytes.len() > remaining {
        // Keep the result complete or return a visible error. Never return the
        // first part of a too-large response as though it were the whole set.
        return Err(SearchError::TooBroad);
    }
    if !status.success() {
        return Err(SearchError::Unavailable);
    }
    Ok(bytes)
}

#[cfg(any(target_os = "windows", test))]
fn parse_null_separated_paths(bytes: &[u8]) -> Result<Vec<PathBuf>, SearchError> {
    let text = std::str::from_utf8(bytes).map_err(|_| SearchError::Unavailable)?;
    Ok(text
        .split('\0')
        .filter(|record| !record.is_empty())
        .map(PathBuf::from)
        .collect())
}

/// Converts a Windows Search `System.ItemUrl` value (such as
/// `file:C:/Users/me/Desktop/a.txt`, `file:///C:/Users/me/a.txt`, or
/// `file://server/share/a.txt`) to its real filesystem path.
///
/// Using `System.ItemUrl` instead of `System.ItemPathDisplay` avoids localized
/// display folder names on non-English Windows installations.
#[cfg(any(target_os = "windows", test))]
pub(crate) fn path_of_item_url(url: &str) -> Option<PathBuf> {
    let prefix = url.get(..5)?;
    if !prefix.eq_ignore_ascii_case("file:") {
        return None;
    }
    let rest = &url[5..];
    if rest.contains('\0') {
        return None;
    }
    let path = if let Some(local) = rest.strip_prefix("///") {
        local.replace('/', "\\")
    } else if let Some(unc) = rest.strip_prefix("//") {
        if unc.is_empty() {
            return None;
        }
        format!(r"\\{}", unc.replace('/', "\\"))
    } else {
        rest.replace('/', "\\")
    };
    if path.is_empty() {
        return None;
    }
    Some(PathBuf::from(path))
}

#[cfg(any(target_os = "macos", test))]
fn spotlight_query(query: &str) -> String {
    // `mdfind`'s query parser returns no matches for the `[cd]` modifier on
    // current macOS, so the fallback lowercases the query and uses a plain
    // wildcard comparison. The native `NSMetadataQuery` path uses
    // `CONTAINS[cd]` directly and is the normal path.
    let mut expression = String::from("kMDItemTextContent == \"*");
    for character in query.chars().flat_map(char::to_lowercase) {
        if matches!(character, '\\' | '"' | '*' | '?') {
            expression.push('\\');
        }
        expression.push(character);
    }
    expression.push_str("*\"");
    expression
}

#[cfg(any(target_os = "windows", test))]
fn search_scope(root: &Path) -> Option<String> {
    let value = root.to_str()?;
    let value = value.strip_prefix(r"\\?\").unwrap_or(value);
    // SYSTEMINDEX is local. Do not construct provider scopes for UNC shares
    // or Windows device namespaces.
    let bytes = value.as_bytes();
    if bytes.len() < 3
        || !bytes[0].is_ascii_alphabetic()
        || bytes[1] != b':'
        || !matches!(bytes[2], b'\\' | b'/')
    {
        return None;
    }
    let path = value.replace('\\', "/");
    Some(format!(
        "SCOPE='file:{}/'",
        path.trim_end_matches('/').replace('\'', "''")
    ))
}

#[cfg(any(target_os = "windows", test))]
fn windows_query(roots: &[PathBuf], query: &str, pdf_only: bool) -> Result<String, SearchError> {
    let scopes: Vec<_> = roots.iter().filter_map(|root| search_scope(root)).collect();
    if scopes.is_empty() {
        return Err(SearchError::Unavailable);
    }
    // Double quotes toggle phrase handling in FREETEXT. The UI uses a plain
    // search string. Apostrophes must be doubled inside the SQL literal.
    let query = query.replace('"', " ").replace('\'', "''");
    let extension_filter = if pdf_only {
        " AND System.FileExtension = '.pdf'"
    } else {
        ""
    };
    let sql = format!(
        "SELECT System.ItemUrl FROM SYSTEMINDEX \
         WHERE System.ItemUrl IS NOT NULL \
         AND ({}) AND FREETEXT(System.Search.Contents, '{}'){}",
        scopes.join(" OR "),
        query,
        extension_filter
    );
    if sql.encode_utf16().count() >= 32_000 {
        return Err(SearchError::TooBroad);
    }
    Ok(sql)
}

/// Runs the isolated Windows Search COM/OLE DB helper when the current process
/// was spawned with [`WINDOWS_SEARCH_HELPER_ARG`]. Must be checked before any
/// UI or Tauri initialization.
pub fn run_windows_search_helper_if_requested() -> Option<i32> {
    if !std::env::args()
        .skip(1)
        .any(|arg| arg == WINDOWS_SEARCH_HELPER_ARG)
    {
        return None;
    }
    #[cfg(target_os = "windows")]
    {
        let outcome = std::panic::catch_unwind(windows_helper::run_from_stdio);
        Some(match outcome {
            Ok(Ok(())) => 0,
            Ok(Err(windows_helper::HelperError::BrokenPipe)) => 0,
            Ok(Err(windows_helper::HelperError::Failed)) | Err(_) => 1,
        })
    }
    #[cfg(not(target_os = "windows"))]
    {
        Some(1)
    }
}

#[cfg(target_os = "windows")]
mod windows_helper {
    use std::io::{self, BufWriter, Read, Write};
    use std::mem::size_of;

    use windows::core::{Interface, GUID, PCWSTR};
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER,
        COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE,
    };
    use windows::Win32::System::Search::{
        IAccessor, ICommandText, IDBCreateCommand, IDBCreateSession, IDBInitialize, IRowset,
        DBACCESSOR_ROWDATA, DBBINDING, DBMEMOWNER_CLIENTOWNED, DBPARAMIO_NOTPARAM, DBPART_LENGTH,
        DBPART_STATUS, DBPART_VALUE, DBSTATUS_S_OK, DBTYPE_WSTR, HACCESSOR,
    };

    use super::{path_of_item_url, MAX_HELPER_SQL_BYTES};

    const CLSID_COLLATOR_DSO: GUID = GUID::from_u128(0x9e175b8b_f52a_11d8_b9a5_505054503030);
    const DBGUID_DEFAULT: GUID = GUID::from_u128(0xc8b521fb_5cf3_11ce_ade5_00aa0044773d);
    const PATH_CHARS: usize = 4096;
    const OFF_PATH: usize = 0;
    const OFF_PATH_LEN: usize = PATH_CHARS * 2;
    const OFF_PATH_STATUS: usize = OFF_PATH_LEN + size_of::<usize>();
    const ROW_BYTES: usize = OFF_PATH_STATUS + 8;
    const ROW_CHUNK: usize = 64;

    pub(super) enum HelperError {
        BrokenPipe,
        Failed,
    }

    impl From<windows::core::Error> for HelperError {
        fn from(_: windows::core::Error) -> Self {
            Self::Failed
        }
    }

    impl From<io::Error> for HelperError {
        fn from(error: io::Error) -> Self {
            if error.kind() == io::ErrorKind::BrokenPipe {
                Self::BrokenPipe
            } else {
                Self::Failed
            }
        }
    }

    struct ComGuard(bool);

    impl ComGuard {
        fn init() -> Self {
            // SAFETY: Initializes COM on the helper's main thread; paired with
            // `CoUninitialize` in Drop only when `CoInitializeEx` succeeded.
            let hr =
                unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) };
            Self(hr.is_ok())
        }
    }

    impl Drop for ComGuard {
        fn drop(&mut self) {
            if self.0 {
                // SAFETY: Matches the successful `CoInitializeEx` call above.
                unsafe {
                    CoUninitialize();
                }
            }
        }
    }

    struct AccessorGuard<'a> {
        accessor: &'a IAccessor,
        handle: HACCESSOR,
    }

    impl Drop for AccessorGuard<'_> {
        fn drop(&mut self) {
            // SAFETY: Releases the OLE DB accessor created on `self.accessor`.
            unsafe {
                let _ = self.accessor.ReleaseAccessor(self.handle, None);
            }
        }
    }

    fn read_unaligned<T: Copy>(buffer: &[u8], offset: usize) -> T {
        debug_assert!(offset + size_of::<T>() <= buffer.len());
        // SAFETY: Caller guarantees `offset + size_of::<T>() <= buffer.len()`.
        unsafe { std::ptr::read_unaligned(buffer.as_ptr().add(offset) as *const T) }
    }

    fn parse_item_url_row(buffer: &[u8]) -> Option<String> {
        let status = read_unaligned::<u32>(buffer, OFF_PATH_STATUS);
        if status != DBSTATUS_S_OK.0 as u32 {
            return None;
        }
        let byte_len = read_unaligned::<usize>(buffer, OFF_PATH_LEN).min((PATH_CHARS - 1) * 2);
        let unit_count = byte_len / 2;
        let mut units = Vec::with_capacity(unit_count);
        for index in 0..unit_count {
            let unit = read_unaligned::<u16>(buffer, OFF_PATH + index * 2);
            if unit == 0 {
                break;
            }
            units.push(unit);
        }
        let url = String::from_utf16_lossy(&units);
        let path = path_of_item_url(&url)?;
        Some(path.to_string_lossy().into_owned())
    }

    pub(super) fn run_from_stdio() -> Result<(), HelperError> {
        let mut sql_bytes = Vec::new();
        io::stdin()
            .take((MAX_HELPER_SQL_BYTES + 1) as u64)
            .read_to_end(&mut sql_bytes)?;
        if sql_bytes.is_empty() || sql_bytes.len() > MAX_HELPER_SQL_BYTES {
            return Err(HelperError::Failed);
        }
        let sql = std::str::from_utf8(&sql_bytes).map_err(|_| HelperError::Failed)?;
        let stdout = io::stdout();
        let mut writer = BufWriter::new(stdout.lock());
        execute_sql(sql, &mut writer)?;
        writer.flush()?;
        Ok(())
    }

    fn execute_sql(sql: &str, writer: &mut impl Write) -> Result<(), HelperError> {
        let _com = ComGuard::init();
        let wide_sql: Vec<u16> = sql.encode_utf16().chain(std::iter::once(0)).collect();
        // SAFETY: All COM interfaces are created and released in LIFO order on
        // this COM-initialized thread, with stack/heap buffers strictly sized
        // to match the single `DBBINDING` specification.
        unsafe {
            let data_source: IDBInitialize =
                CoCreateInstance(&CLSID_COLLATOR_DSO, None, CLSCTX_INPROC_SERVER)?;
            data_source.Initialize()?;
            let session: IDBCreateCommand = data_source
                .cast::<IDBCreateSession>()?
                .CreateSession(None, &IDBCreateCommand::IID)?
                .cast()?;
            let command: ICommandText = session.CreateCommand(None, &ICommandText::IID)?.cast()?;
            command.SetCommandText(&DBGUID_DEFAULT, PCWSTR(wide_sql.as_ptr()))?;
            let mut rowset_unknown: Option<windows::core::IUnknown> = None;
            command.Execute(None, &IRowset::IID, None, None, Some(&mut rowset_unknown))?;
            let rowset: IRowset = rowset_unknown.ok_or(HelperError::Failed)?.cast()?;
            let accessor: IAccessor = rowset.cast()?;
            let binding = DBBINDING {
                iOrdinal: 1,
                obValue: OFF_PATH,
                obLength: OFF_PATH_LEN,
                obStatus: OFF_PATH_STATUS,
                dwPart: (DBPART_VALUE.0 | DBPART_LENGTH.0 | DBPART_STATUS.0) as u32,
                dwMemOwner: DBMEMOWNER_CLIENTOWNED.0 as u32,
                eParamIO: DBPARAMIO_NOTPARAM.0 as u32,
                cbMaxLen: PATH_CHARS * 2,
                wType: DBTYPE_WSTR.0 as u16,
                ..Default::default()
            };
            let mut handle = HACCESSOR::default();
            accessor.CreateAccessor(
                DBACCESSOR_ROWDATA.0 as u32,
                1,
                &binding,
                ROW_BYTES,
                &mut handle,
                None,
            )?;
            let _accessor_guard = AccessorGuard {
                accessor: &accessor,
                handle,
            };
            let mut row_buffer = vec![0u8; ROW_BYTES];
            let mut row_handles = [0usize; ROW_CHUNK];
            loop {
                let mut out_ptr: [*mut usize; ROW_CHUNK] = [std::ptr::null_mut(); ROW_CHUNK];
                out_ptr[0] = row_handles.as_mut_ptr();
                let mut obtained = 0usize;
                let fetch_result = rowset.GetNextRows(0, 0, &mut obtained, &mut out_ptr);
                if obtained == 0 {
                    break;
                }
                let mut write_error: Option<HelperError> = None;
                for &row_handle in row_handles.iter().take(obtained) {
                    row_buffer.fill(0);
                    if rowset
                        .GetData(row_handle, handle, row_buffer.as_mut_ptr() as *mut _)
                        .is_ok()
                    {
                        if let Some(path) = parse_item_url_row(&row_buffer) {
                            if let Err(err) = writer
                                .write_all(path.as_bytes())
                                .and_then(|_| writer.write_all(b"\0"))
                            {
                                write_error = Some(HelperError::from(err));
                                break;
                            }
                        }
                    }
                }
                let _ = rowset.ReleaseRows(
                    obtained,
                    row_handles.as_ptr(),
                    std::ptr::null(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                );
                if let Some(err) = write_error {
                    return Err(err);
                }
                if fetch_result.is_err() {
                    break;
                }
            }
        }
        Ok(())
    }
}

#[cfg(target_os = "macos")]
fn search_with_mdfind(
    roots: &[PathBuf],
    query: &str,
    deadline: Instant,
    cancelled: &impl Fn() -> bool,
) -> Result<Vec<PathBuf>, SearchError> {
    let expression = spotlight_query(query);
    let mut remaining = MAX_OUTPUT_BYTES;
    let mut paths = Vec::new();
    for root in roots {
        let mut command = Command::new("/usr/bin/mdfind");
        command.args(["-0", "-onlyin"]).arg(root).arg(&expression);
        let bytes = read_result_paths(command, None, deadline, remaining, cancelled)?;
        remaining -= bytes.len();
        paths.extend(
            bytes
                .split(|byte| *byte == 0)
                .filter_map(|record| std::str::from_utf8(record).ok())
                .filter(|record| !record.is_empty())
                .map(PathBuf::from),
        );
    }
    Ok(paths)
}

#[cfg(target_os = "windows")]
fn search_windows(
    roots: &[PathBuf],
    query: &str,
    pdf_only: bool,
    cancelled: impl Fn() -> bool,
) -> Result<Vec<PathBuf>, SearchError> {
    use std::os::windows::process::CommandExt;
    use windows::Win32::System::Threading::CREATE_NO_WINDOW;
    let sql = windows_query(roots, query, pdf_only)?;
    let executable = std::env::current_exe().map_err(|_| SearchError::Unavailable)?;
    let mut command = Command::new(executable);
    command
        .creation_flags(CREATE_NO_WINDOW.0)
        .arg(WINDOWS_SEARCH_HELPER_ARG);
    let bytes = read_result_paths(
        command,
        Some(sql.as_bytes()),
        Instant::now() + QUERY_TIMEOUT,
        MAX_OUTPUT_BYTES,
        &cancelled,
    )?;
    parse_null_separated_paths(&bytes)
}

/// Searches document contents under the supplied roots, with a shared deadline
/// and output budget for all roots. The caller revalidates the result paths.
pub fn search(
    roots: &[PathBuf],
    query: &str,
    cancelled: impl Fn() -> bool,
) -> Result<Vec<PathBuf>, SearchError> {
    if roots.is_empty() || query.trim().is_empty() {
        return Ok(Vec::new());
    }
    #[cfg(target_os = "macos")]
    {
        let deadline = Instant::now() + QUERY_TIMEOUT;
        match macos::search(roots, query, deadline, MAX_OUTPUT_BYTES, &cancelled) {
            Err(SearchError::Unavailable) => search_with_mdfind(roots, query, deadline, &cancelled),
            outcome => outcome,
        }
    }
    #[cfg(target_os = "windows")]
    {
        search_windows(roots, query, false, cancelled)
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = cancelled;
        Err(SearchError::Unavailable)
    }
}

/// Searches only PDF document contents via Windows Search so local FTS indexing
/// can serve non-PDF formats at sub-millisecond latency without losing PDF hits.
pub fn search_pdfs(
    roots: &[PathBuf],
    query: &str,
    cancelled: impl Fn() -> bool,
) -> Result<Vec<PathBuf>, SearchError> {
    if roots.is_empty() || query.trim().is_empty() {
        return Ok(Vec::new());
    }
    #[cfg(target_os = "windows")]
    {
        search_windows(roots, query, true, cancelled)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (roots, query, cancelled);
        Ok(Vec::new())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spotlight_only_searches_the_document_body_and_escapes_meta_characters() {
        assert_eq!(
            spotlight_query(r#"文档 "quote"*?\text"#),
            r#"kMDItemTextContent == "*文档 \"quote\"\*\?\\text*""#
        );
    }

    #[test]
    fn windows_search_limits_a_body_query_to_local_folders() {
        let roots = [
            PathBuf::from(r"\\?\C:\User's Files"),
            PathBuf::from(r"\\server\share"),
        ];
        let expression = windows_query(&roots, r#"a' OR "b" 中文"#, false).unwrap();
        assert!(expression.starts_with("SELECT System.ItemUrl FROM SYSTEMINDEX"));
        assert!(!expression.contains("ItemPathDisplay"));
        assert!(expression.contains("SCOPE='file:C:/User''s Files/'"));
        assert!(expression.contains("FREETEXT(System.Search.Contents, 'a'' OR  b  中文')"));
        assert!(!expression.contains("System.FileExtension"));
        assert!(!expression.contains("server"));
        let pdf_expression = windows_query(&roots, "quarterly report", true).unwrap();
        assert!(pdf_expression.contains("AND System.FileExtension = '.pdf'"));
        assert_eq!(
            windows_query(&roots[1..], "test", false),
            Err(SearchError::Unavailable)
        );
    }

    #[test]
    fn item_url_converts_local_localized_and_unc_paths_and_rejects_non_file_schemes() {
        assert_eq!(
            path_of_item_url("file:C:/Users/张三/桌面/报告 1.docx"),
            Some(PathBuf::from(r"C:\Users\张三\桌面\报告 1.docx"))
        );
        assert_eq!(
            path_of_item_url("file:///C:/Users/name%20literal/a.txt"),
            Some(PathBuf::from(r"C:\Users\name%20literal\a.txt"))
        );
        assert_eq!(
            path_of_item_url("FILE:D:/Docs/notes.md"),
            Some(PathBuf::from(r"D:\Docs\notes.md"))
        );
        assert_eq!(
            path_of_item_url("file://nas/share/team/plan.pdf"),
            Some(PathBuf::from(r"\\nas\share\team\plan.pdf"))
        );
        assert_eq!(path_of_item_url("mapi://mail/item"), None);
        assert_eq!(path_of_item_url("file:"), None);
        assert_eq!(path_of_item_url("file://"), None);
        assert_eq!(path_of_item_url("file:C:/a\0b.txt"), None);
    }

    #[test]
    fn null_separated_paths_parses_valid_utf8_and_rejects_invalid_bytes() {
        let parsed = parse_null_separated_paths(
            b"C:\\Docs\\a.txt\0\0C:\\Docs\\\xE6\x96\x87\xE6\xA1\xA3.md\0",
        )
        .unwrap();
        assert_eq!(
            parsed,
            vec![
                PathBuf::from(r"C:\Docs\a.txt"),
                PathBuf::from(r"C:\Docs\文档.md"),
            ]
        );
        assert_eq!(
            parse_null_separated_paths(&[0xFF, 0xFE]),
            Err(SearchError::Unavailable)
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn native_metadata_query_finishes_and_returns_within_deadline() {
        let temp = tempfile::tempdir().unwrap();
        let outcome = macos::search(
            &[temp.path().to_path_buf()],
            "flickdash-synthetic-token",
            Instant::now() + Duration::from_secs(5),
            MAX_OUTPUT_BYTES,
            &|| false,
        );
        assert!(
            !matches!(outcome, Err(SearchError::Unavailable)),
            "native NSMetadataQuery must be available: {outcome:?}"
        );
        assert!(
            !matches!(outcome, Err(SearchError::TimedOut)),
            "native NSMetadataQuery should finish promptly: {outcome:?}"
        );
        assert!(
            !matches!(outcome, Err(SearchError::TooBroad)),
            "unexpected output cap: {outcome:?}"
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn native_metadata_query_honors_cancel_and_expired_deadline() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().to_path_buf();
        assert_eq!(
            macos::search(
                std::slice::from_ref(&root),
                "anything",
                Instant::now() + Duration::from_secs(5),
                MAX_OUTPUT_BYTES,
                &|| true,
            ),
            Err(SearchError::Cancelled)
        );
        assert_eq!(
            macos::search(
                std::slice::from_ref(&root),
                "anything",
                Instant::now(),
                MAX_OUTPUT_BYTES,
                &|| false,
            ),
            Err(SearchError::TimedOut)
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn mdfind_fallback_finishes_for_a_temporary_root() {
        let temp = tempfile::tempdir().unwrap();
        let outcome = search_with_mdfind(
            &[temp.path().to_path_buf()],
            "flickdash-synthetic-token",
            Instant::now() + Duration::from_secs(5),
            &|| false,
        );
        assert!(outcome.is_ok(), "mdfind fallback failed: {outcome:?}");
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn helper_subprocess_handles_stdin_crash_cancel_and_output_cap() {
        let ok = read_result_paths(
            Command::new("/bin/cat"),
            Some(b"/tmp/a.txt\0/tmp/b.txt\0"),
            Instant::now() + Duration::from_secs(3),
            1024,
            &|| false,
        )
        .unwrap();
        assert_eq!(
            parse_null_separated_paths(&ok).unwrap(),
            vec![PathBuf::from("/tmp/a.txt"), PathBuf::from("/tmp/b.txt")]
        );

        let mut fail_cmd = Command::new("/bin/sh");
        fail_cmd.args(["-c", "exit 42"]);
        assert_eq!(
            read_result_paths(
                fail_cmd,
                None,
                Instant::now() + Duration::from_secs(3),
                1024,
                &|| false,
            ),
            Err(SearchError::Unavailable)
        );

        assert_eq!(
            read_result_paths(
                Command::new("/bin/cat"),
                Some(b"0123456789abcdef"),
                Instant::now() + Duration::from_secs(3),
                8,
                &|| false,
            ),
            Err(SearchError::TooBroad)
        );

        let mut sleep_cmd = Command::new("/bin/sleep");
        sleep_cmd.arg("5");
        assert_eq!(
            read_result_paths(
                sleep_cmd,
                None,
                Instant::now() + Duration::from_secs(3),
                1024,
                &|| true,
            ),
            Err(SearchError::Cancelled)
        );
    }
}
