//! Local operating-system document index adapters. Only result paths leave the
//! adapter. Spotlight and Windows Search retain ownership of the indexed text.

#[cfg(any(target_os = "windows", test))]
use std::path::Path;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchError {
    Unavailable,
    TimedOut,
    TooBroad,
    Cancelled,
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
use std::{
    io::Read,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

#[cfg(any(target_os = "macos", target_os = "windows"))]
const QUERY_TIMEOUT: Duration = Duration::from_secs(12);
#[cfg(any(target_os = "macos", target_os = "windows"))]
const MAX_OUTPUT_BYTES: usize = 24 * 1024 * 1024;

#[cfg(any(target_os = "macos", target_os = "windows"))]
fn read_result_paths(
    mut command: Command,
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
    let mut child = command
        .stdin(Stdio::null())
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

#[cfg(any(target_os = "macos", test))]
fn spotlight_query(query: &str) -> String {
    let mut expression = String::from("kMDItemTextContent ==[cd] \"*");
    for character in query.chars() {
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
fn windows_query(roots: &[PathBuf], query: &str) -> Result<String, SearchError> {
    let scopes: Vec<_> = roots.iter().filter_map(|root| search_scope(root)).collect();
    if scopes.is_empty() {
        return Err(SearchError::Unavailable);
    }
    // Double quotes toggle phrase handling in FREETEXT. The UI uses a plain
    // search string. Apostrophes must be doubled inside the SQL literal.
    let query = query.replace('"', " ").replace('\'', "''");
    let sql = format!(
        "SELECT System.ItemPathDisplay FROM SYSTEMINDEX \
         WHERE System.ItemPathDisplay IS NOT NULL \
         AND ({}) AND FREETEXT(System.Search.Contents, '{}')",
        scopes.join(" OR "),
        query
    );
    if sql.encode_utf16().count() >= 32_000 {
        return Err(SearchError::TooBroad);
    }
    Ok(sql)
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
        let expression = spotlight_query(query);
        let mut remaining = MAX_OUTPUT_BYTES;
        let mut paths = Vec::new();
        for root in roots {
            let mut command = Command::new("/usr/bin/mdfind");
            command.args(["-0", "-onlyin"]).arg(root).arg(&expression);
            let bytes = read_result_paths(command, deadline, remaining, &cancelled)?;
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
    {
        use std::os::windows::process::CommandExt;
        use windows::Win32::System::Threading::CREATE_NO_WINDOW;
        let sql = windows_query(roots, query)?;
        let system_root = std::env::var_os("SystemRoot")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .ok_or(SearchError::Unavailable)?;
        let executable = system_root.join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
        // A fixed script talks to the local Search OLE DB provider. SQL is
        // passed as data through the environment, never evaluated as script.
        const SCRIPT: &str = r#"
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [System.Text.UTF8Encoding]::new($false)
$connection = New-Object -ComObject ADODB.Connection
try {
    $connection.ConnectionTimeout = 4
    $connection.CommandTimeout = 8
    $connection.Open("Provider=Search.CollatorDSO;Extended Properties='Application=Windows';")
    $rows = $connection.Execute($env:FLICKDASH_DOCUMENT_SEARCH_SQL)
    try {
        while (!$rows.EOF) {
            [Console]::Write([string]($rows.Fields.Item(0).Value))
            [Console]::Write([char]0)
            $rows.MoveNext()
        }
    } finally {
        $rows.Close()
    }
} finally {
    if ($connection.State -ne 0) { $connection.Close() }
}
"#;
        let mut command = Command::new(executable);
        command
            .creation_flags(CREATE_NO_WINDOW.0)
            .args([
                "-NoLogo",
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                SCRIPT,
            ])
            .env("FLICKDASH_DOCUMENT_SEARCH_SQL", sql);
        let bytes = read_result_paths(
            command,
            Instant::now() + QUERY_TIMEOUT,
            MAX_OUTPUT_BYTES,
            &cancelled,
        )?;
        let text = std::str::from_utf8(&bytes).map_err(|_| SearchError::Unavailable)?;
        Ok(text
            .split('\0')
            .filter(|record| !record.is_empty())
            .map(PathBuf::from)
            .collect())
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = cancelled;
        Err(SearchError::Unavailable)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spotlight_only_searches_the_document_body_and_escapes_meta_characters() {
        assert_eq!(
            spotlight_query(r#"文档 "quote"*?\text"#),
            r#"kMDItemTextContent ==[cd] "*文档 \"quote\"\*\?\\text*""#
        );
    }

    #[test]
    fn windows_search_limits_a_body_query_to_local_folders() {
        let roots = [
            PathBuf::from(r"\\?\C:\User's Files"),
            PathBuf::from(r"\\server\share"),
        ];
        let expression = windows_query(&roots, r#"a' OR "b" 中文"#).unwrap();
        assert!(expression.contains("SCOPE='file:C:/User''s Files/'"));
        assert!(expression.contains("FREETEXT(System.Search.Contents, 'a'' OR  b  中文')"));
        assert!(!expression.contains("server"));
        assert_eq!(
            windows_query(&roots[1..], "test"),
            Err(SearchError::Unavailable)
        );
    }
}
