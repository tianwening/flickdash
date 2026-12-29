use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandHotkey {
    pub command_id: String,
    pub shortcut: String,
    pub enabled: bool,
    pub updated_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HotkeyValidationError {
    Empty,
    MissingKey,
    MissingModifier,
    MultipleKeys(String),
    UnsupportedKey(String),
    ConflictsWithLauncher(String),
    ConflictsWithCommand {
        command_id: String,
        shortcut: String,
    },
}

impl std::fmt::Display for HotkeyValidationError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Empty => write!(formatter, "shortcut cannot be empty"),
            Self::MissingKey => write!(formatter, "a shortcut needs a key"),
            Self::MissingModifier => {
                write!(formatter, "a global shortcut needs at least one modifier")
            }
            Self::MultipleKeys(key) => write!(formatter, "unexpected key in shortcut: {key}"),
            Self::UnsupportedKey(key) => write!(formatter, "unsupported shortcut key: {key}"),
            Self::ConflictsWithLauncher(spec) => {
                write!(formatter, "conflicts with launcher hotkey ({spec})")
            }
            Self::ConflictsWithCommand {
                command_id,
                shortcut,
            } => write!(
                formatter,
                "conflicts with command {command_id} ({shortcut})"
            ),
        }
    }
}

impl std::error::Error for HotkeyValidationError {}

#[derive(Default)]
struct ModFlags {
    cmd: bool,
    ctrl: bool,
    alt: bool,
    shift: bool,
}

impl ModFlags {
    fn is_empty(&self) -> bool {
        !self.cmd && !self.ctrl && !self.alt && !self.shift
    }
}

fn parse_modifier(part: &str, mods: &mut ModFlags) -> bool {
    match part.to_lowercase().as_str() {
        "cmd" | "command" | "super" | "meta" | "win" => {
            mods.cmd = true;
            true
        }
        "ctrl" | "control" => {
            mods.ctrl = true;
            true
        }
        "alt" | "option" | "opt" => {
            mods.alt = true;
            true
        }
        "shift" => {
            mods.shift = true;
            true
        }
        _ => false,
    }
}

fn parse_key(part: &str) -> Result<String, HotkeyValidationError> {
    let lower = part.to_lowercase();
    match lower.as_str() {
        "space" => return Ok("space".to_string()),
        "enter" | "return" => return Ok("enter".to_string()),
        "tab" => return Ok("tab".to_string()),
        "escape" | "esc" => return Ok("escape".to_string()),
        "backspace" => return Ok("backspace".to_string()),
        _ => {}
    }
    if let Some(digit) = lower
        .strip_prefix('f')
        .and_then(|rest| rest.parse::<u8>().ok())
    {
        if (1..=12).contains(&digit) {
            return Ok(format!("f{digit}"));
        }
    }
    if let Some(digit) = lower.strip_prefix("digit") {
        if let Ok(number) = digit.parse::<u8>() {
            if number <= 9 {
                return Ok(number.to_string());
            }
        }
    }
    if lower.len() == 1 {
        if let Some(ch) = lower.chars().next() {
            if ch.is_ascii_alphanumeric() {
                return Ok(ch.to_string());
            }
        }
    }
    Err(HotkeyValidationError::UnsupportedKey(part.to_string()))
}

/// Normalises a shortcut string into the canonical `modifier+key` form
/// matching `src-tauri/src/hotkey.rs`.
pub fn normalize_shortcut(spec: &str) -> Result<String, HotkeyValidationError> {
    let trimmed = spec.trim();
    if trimmed.is_empty() {
        return Err(HotkeyValidationError::Empty);
    }
    let mut mods = ModFlags::default();
    let mut key: Option<String> = None;

    for part in trimmed.split(['+', '-']) {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        if parse_modifier(part, &mut mods) {
            continue;
        }
        if key.is_some() {
            return Err(HotkeyValidationError::MultipleKeys(part.to_string()));
        }
        key = Some(parse_key(part)?);
    }

    let key = key.ok_or(HotkeyValidationError::MissingKey)?;
    if mods.is_empty() {
        return Err(HotkeyValidationError::MissingModifier);
    }

    let mut parts = Vec::new();
    if mods.cmd {
        parts.push("cmd");
    }
    if mods.ctrl {
        parts.push("ctrl");
    }
    if mods.alt {
        parts.push("alt");
    }
    if mods.shift {
        parts.push("shift");
    }
    parts.push(&key);
    Ok(parts.join("+"))
}

/// Validates a command hotkey binding against the launcher main hotkey and
/// all existing bindings. Returns the normalised shortcut string when valid.
pub fn validate_binding(
    command_id: &str,
    requested: &str,
    launcher_hotkey: &str,
    existing: &[CommandHotkey],
) -> Result<String, HotkeyValidationError> {
    let normalized = normalize_shortcut(requested)?;
    if let Ok(main_norm) = normalize_shortcut(launcher_hotkey) {
        if main_norm == normalized {
            return Err(HotkeyValidationError::ConflictsWithLauncher(main_norm));
        }
    }
    for binding in existing {
        if !binding.enabled || binding.command_id == command_id {
            continue;
        }
        if let Ok(other_norm) = normalize_shortcut(&binding.shortcut) {
            if other_norm == normalized {
                return Err(HotkeyValidationError::ConflictsWithCommand {
                    command_id: binding.command_id.clone(),
                    shortcut: other_norm,
                });
            }
        }
    }
    Ok(normalized)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_valid_shortcuts() {
        assert_eq!(normalize_shortcut("Cmd+Shift+K").unwrap(), "cmd+shift+k");
        assert_eq!(
            normalize_shortcut("OPTION + CTRL + Space").unwrap(),
            "ctrl+alt+space"
        );
        assert_eq!(normalize_shortcut("win+digit7").unwrap(), "cmd+7");
        assert_eq!(normalize_shortcut("ctrl+alt+F12").unwrap(), "ctrl+alt+f12");
    }

    #[test]
    fn rejects_invalid_shortcuts() {
        assert_eq!(normalize_shortcut(""), Err(HotkeyValidationError::Empty));
        assert_eq!(
            normalize_shortcut("alt+"),
            Err(HotkeyValidationError::MissingKey)
        );
        assert_eq!(
            normalize_shortcut("space"),
            Err(HotkeyValidationError::MissingModifier)
        );
        assert_eq!(
            normalize_shortcut("alt+a+b"),
            Err(HotkeyValidationError::MultipleKeys("b".into()))
        );
        assert_eq!(
            normalize_shortcut("alt+nope"),
            Err(HotkeyValidationError::UnsupportedKey("nope".into()))
        );
    }

    #[test]
    fn detects_conflicts_with_launcher_and_other_commands() {
        let existing = vec![
            CommandHotkey {
                command_id: "app:safari".into(),
                shortcut: "cmd+shift+s".into(),
                enabled: true,
                updated_at: 1,
            },
            CommandHotkey {
                command_id: "app:disabled".into(),
                shortcut: "cmd+shift+d".into(),
                enabled: false,
                updated_at: 1,
            },
        ];

        assert!(matches!(
            validate_binding("app:notes", "ctrl+alt+space", "ctrl+alt+space", &existing),
            Err(HotkeyValidationError::ConflictsWithLauncher(_))
        ));
        assert!(matches!(
            validate_binding("app:notes", "CMD+SHIFT+S", "ctrl+alt+space", &existing),
            Err(HotkeyValidationError::ConflictsWithCommand { command_id, .. }) if command_id == "app:safari"
        ));
        assert!(validate_binding("app:safari", "cmd+shift+s", "ctrl+alt+space", &existing).is_ok());
        assert!(validate_binding("app:notes", "cmd+shift+d", "ctrl+alt+space", &existing).is_ok());
    }
}
