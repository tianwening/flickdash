use std::ffi::{OsStr, OsString};

fn needs_quotes(value: &str) -> bool {
    value.is_empty()
        || value
            .chars()
            .any(|character| matches!(character, ' ' | '\t' | '"'))
}

/// Quotes one argument for the MSVC command-line parser used by Node on Windows.
pub fn quote_windows_arg(value: &str) -> String {
    if !needs_quotes(value) {
        return value.to_string();
    }
    let mut quoted = String::with_capacity(value.len() + 2);
    quoted.push('"');
    let mut backslashes = 0usize;
    for character in value.chars() {
        match character {
            '\\' => backslashes += 1,
            '"' => {
                for _ in 0..backslashes * 2 + 1 {
                    quoted.push('\\');
                }
                quoted.push('"');
                backslashes = 0;
            }
            other => {
                for _ in 0..backslashes {
                    quoted.push('\\');
                }
                quoted.push(other);
                backslashes = 0;
            }
        }
    }
    for _ in 0..backslashes * 2 {
        quoted.push('\\');
    }
    quoted.push('"');
    quoted
}

/// Builds the mutable UTF-16 command line passed to `CreateProcessW`.
pub fn windows_command_line(program: &OsStr, args: &[OsString]) -> Vec<u16> {
    let mut line = quote_windows_arg(&program.to_string_lossy());
    for arg in args {
        line.push(' ');
        line.push_str(&quote_windows_arg(&arg.to_string_lossy()));
    }
    line.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Builds a sorted, double-NUL-terminated UTF-16 environment block.
pub fn windows_environment_block(vars: &[(&str, String)]) -> Vec<u16> {
    let mut entries: Vec<String> = vars
        .iter()
        .map(|(key, value)| format!("{key}={value}"))
        .collect();
    entries.sort_by_key(|entry| entry.to_ascii_lowercase());

    let mut block = Vec::new();
    for entry in entries {
        block.extend(entry.encode_utf16());
        block.push(0);
    }
    block.push(0);
    if block.len() == 1 {
        block.push(0);
    }
    block
}

pub fn to_wide_null(value: &OsStr) -> Vec<u16> {
    value
        .to_string_lossy()
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_arguments_follow_the_msvc_quoting_rules() {
        assert_eq!(quote_windows_arg("plain"), "plain");
        assert_eq!(quote_windows_arg(""), "\"\"");
        assert_eq!(quote_windows_arg("a b"), "\"a b\"");
        assert_eq!(quote_windows_arg("a\"b"), "\"a\\\"b\"");
        assert_eq!(
            quote_windows_arg("C:\\Program Files\\"),
            "\"C:\\Program Files\\\\\""
        );
        assert_eq!(quote_windows_arg("a\\\\\"b"), "\"a\\\\\\\\\\\"b\"");
    }

    #[test]
    fn windows_command_line_quotes_program_and_arguments() {
        let line = windows_command_line(
            OsStr::new("C:\\Program Files\\nodejs\\node.exe"),
            &[
                OsString::from("--permission"),
                OsString::from("C:\\Flickdash\\runtime\\runtime.cjs"),
            ],
        );
        let line = String::from_utf16(&line[..line.len() - 1]).expect("utf16");
        assert_eq!(
            line,
            "\"C:\\Program Files\\nodejs\\node.exe\" --permission C:\\Flickdash\\runtime\\runtime.cjs"
        );
    }

    #[test]
    fn windows_environment_block_is_sorted_and_double_terminated() {
        let block = windows_environment_block(&[
            ("WINDIR", "C:\\Windows".into()),
            ("SystemRoot", "C:\\Windows".into()),
        ]);
        let entries: Vec<String> = block
            .split(|unit| *unit == 0)
            .filter(|part| !part.is_empty())
            .map(|part| String::from_utf16(part).expect("utf16"))
            .collect();
        assert_eq!(entries, ["SystemRoot=C:\\Windows", "WINDIR=C:\\Windows"]);
        assert_eq!(&block[block.len() - 2..], &[0, 0]);
    }

    #[test]
    fn an_empty_environment_block_is_two_nul_units() {
        assert_eq!(windows_environment_block(&[]), [0, 0]);
    }

    #[test]
    fn wide_strings_end_with_one_nul_unit() {
        assert_eq!(
            to_wide_null(OsStr::new("node.exe")),
            vec![110, 111, 100, 101, 46, 101, 120, 101, 0]
        );
    }
}
