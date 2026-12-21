use tauri_plugin_global_shortcut::{Code, Modifiers};

/// Result of comparing the requested shortcut with the one in effect.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HotkeyChange {
    /// The requested shortcut is already registered; nothing was done.
    Unchanged(String),
    /// The new shortcut was registered while the previous one stayed active.
    Changed { previous: String, next: String },
}

/// The small part of the global shortcut API the switching logic needs. It is
/// a trait so the failure branches can be tested without a running app.
pub trait HotkeyRegistry {
    fn register(&mut self, spec: &str) -> Result<(), String>;
    fn unregister(&mut self, spec: &str) -> Result<(), String>;
}

/// Normalises a shortcut into the canonical `modifier+key` form.
pub fn normalize(spec: &str) -> Result<String, String> {
    let (modifiers, code) = parse(spec)?;
    Ok(format(modifiers, code))
}

/// Registers a new shortcut *before* releasing the old one.
///
/// If the new shortcut is already taken, registration fails and the previous
/// shortcut is still active — the user never ends up without a working hotkey.
/// The old registration is only released after the new setting was persisted,
/// which `commit` does.
pub fn switch(
    registry: &mut dyn HotkeyRegistry,
    current: &str,
    requested: &str,
) -> Result<HotkeyChange, String> {
    let next = normalize(requested)?;
    if next == normalize(current).unwrap_or_else(|_| current.trim().to_lowercase()) {
        return Ok(HotkeyChange::Unchanged(next));
    }
    registry.register(&next)?;
    Ok(HotkeyChange::Changed {
        previous: current.to_string(),
        next,
    })
}

/// Releases the previously registered shortcut after the new one was stored.
///
/// A failure to release the old shortcut is reported, but it never undoes
/// the new one: the user would end up without a working shortcut.
pub fn commit(registry: &mut dyn HotkeyRegistry, change: &HotkeyChange) -> Option<String> {
    if let HotkeyChange::Changed { previous, .. } = change {
        // The stored value may be malformed on disk; failure to release it
        // must not undo a working new shortcut.
        return registry.unregister(previous).err();
    }
    None
}

/// Undoes a successful `switch` when persisting the new value failed.
///
/// A failure to release the new shortcut is reported, because then the old
/// and the new shortcut are both registered.
pub fn rollback(registry: &mut dyn HotkeyRegistry, change: &HotkeyChange) -> Option<String> {
    if let HotkeyChange::Changed { next, .. } = change {
        return registry.unregister(next).err();
    }
    None
}

/// Parses a shortcut written as `modifier+modifier+key`, for example
/// `alt+space` or `cmd+shift+k`.
pub fn parse(spec: &str) -> Result<(Modifiers, Code), String> {
    let mut modifiers = Modifiers::empty();
    let mut code = None;

    for part in spec.split(['+', '-']) {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        if let Some(modifier) = parse_modifier(part) {
            modifiers.insert(modifier);
            continue;
        }
        if code.is_some() {
            return Err(format!("unexpected key in shortcut: {part}"));
        }
        code = Some(parse_code(part)?);
    }

    let code = code.ok_or_else(|| "a shortcut needs a key".to_string())?;
    if modifiers.is_empty() {
        return Err("a global shortcut needs at least one modifier".to_string());
    }
    Ok((modifiers, code))
}

fn parse_modifier(part: &str) -> Option<Modifiers> {
    match part.to_lowercase().as_str() {
        "alt" | "option" | "opt" => Some(Modifiers::ALT),
        "ctrl" | "control" => Some(Modifiers::CONTROL),
        "cmd" | "command" | "super" | "meta" | "win" => Some(Modifiers::SUPER),
        "shift" => Some(Modifiers::SHIFT),
        _ => None,
    }
}

fn parse_code(part: &str) -> Result<Code, String> {
    let lower = part.to_lowercase();
    match lower.as_str() {
        "space" => return Ok(Code::Space),
        "enter" | "return" => return Ok(Code::Enter),
        "tab" => return Ok(Code::Tab),
        "escape" | "esc" => return Ok(Code::Escape),
        "backspace" => return Ok(Code::Backspace),
        _ => {}
    }
    if let Some(digit) = lower
        .strip_prefix('f')
        .and_then(|rest| rest.parse::<u8>().ok())
    {
        if (1..=12).contains(&digit) {
            return Ok(match digit {
                1 => Code::F1,
                2 => Code::F2,
                3 => Code::F3,
                4 => Code::F4,
                5 => Code::F5,
                6 => Code::F6,
                7 => Code::F7,
                8 => Code::F8,
                9 => Code::F9,
                10 => Code::F10,
                11 => Code::F11,
                _ => Code::F12,
            });
        }
    }
    if let Some(digit) = lower.strip_prefix("digit") {
        if let Ok(number) = digit.parse::<u8>() {
            if number <= 9 {
                return Ok(match number {
                    0 => Code::Digit0,
                    1 => Code::Digit1,
                    2 => Code::Digit2,
                    3 => Code::Digit3,
                    4 => Code::Digit4,
                    5 => Code::Digit5,
                    6 => Code::Digit6,
                    7 => Code::Digit7,
                    8 => Code::Digit8,
                    _ => Code::Digit9,
                });
            }
        }
    }
    if lower.len() == 1 {
        if let Some(digit) = lower.chars().next().and_then(|value| value.to_digit(10)) {
            return Ok(match digit {
                0 => Code::Digit0,
                1 => Code::Digit1,
                2 => Code::Digit2,
                3 => Code::Digit3,
                4 => Code::Digit4,
                5 => Code::Digit5,
                6 => Code::Digit6,
                7 => Code::Digit7,
                8 => Code::Digit8,
                _ => Code::Digit9,
            });
        }
    }
    let letter = lower
        .chars()
        .next()
        .filter(|_| lower.len() == 1)
        .ok_or_else(|| format!("unsupported shortcut key: {part}"))?;
    let code = match letter {
        'a' => Code::KeyA,
        'b' => Code::KeyB,
        'c' => Code::KeyC,
        'd' => Code::KeyD,
        'e' => Code::KeyE,
        'f' => Code::KeyF,
        'g' => Code::KeyG,
        'h' => Code::KeyH,
        'i' => Code::KeyI,
        'j' => Code::KeyJ,
        'k' => Code::KeyK,
        'l' => Code::KeyL,
        'm' => Code::KeyM,
        'n' => Code::KeyN,
        'o' => Code::KeyO,
        'p' => Code::KeyP,
        'q' => Code::KeyQ,
        'r' => Code::KeyR,
        's' => Code::KeyS,
        't' => Code::KeyT,
        'u' => Code::KeyU,
        'v' => Code::KeyV,
        'w' => Code::KeyW,
        'x' => Code::KeyX,
        'y' => Code::KeyY,
        'z' => Code::KeyZ,
        _ => return Err(format!("unsupported shortcut key: {part}")),
    };
    Ok(code)
}

/// Renders a shortcut back into the `modifier+key` notation.
pub fn format(modifiers: Modifiers, code: Code) -> String {
    let mut parts = Vec::new();
    if modifiers.contains(Modifiers::SUPER) {
        parts.push("cmd");
    }
    if modifiers.contains(Modifiers::CONTROL) {
        parts.push("ctrl");
    }
    if modifiers.contains(Modifiers::ALT) {
        parts.push("alt");
    }
    if modifiers.contains(Modifiers::SHIFT) {
        parts.push("shift");
    }
    let key = match code {
        Code::Space => "space".to_string(),
        Code::Enter => "enter".to_string(),
        Code::Tab => "tab".to_string(),
        Code::Escape => "escape".to_string(),
        Code::Backspace => "backspace".to_string(),
        Code::KeyA => "a".to_string(),
        Code::KeyB => "b".to_string(),
        Code::KeyC => "c".to_string(),
        Code::KeyD => "d".to_string(),
        Code::KeyE => "e".to_string(),
        Code::KeyF => "f".to_string(),
        Code::KeyG => "g".to_string(),
        Code::KeyH => "h".to_string(),
        Code::KeyI => "i".to_string(),
        Code::KeyJ => "j".to_string(),
        Code::KeyK => "k".to_string(),
        Code::KeyL => "l".to_string(),
        Code::KeyM => "m".to_string(),
        Code::KeyN => "n".to_string(),
        Code::KeyO => "o".to_string(),
        Code::KeyP => "p".to_string(),
        Code::KeyQ => "q".to_string(),
        Code::KeyR => "r".to_string(),
        Code::KeyS => "s".to_string(),
        Code::KeyT => "t".to_string(),
        Code::KeyU => "u".to_string(),
        Code::KeyV => "v".to_string(),
        Code::KeyW => "w".to_string(),
        Code::KeyX => "x".to_string(),
        Code::KeyY => "y".to_string(),
        Code::KeyZ => "z".to_string(),
        Code::Digit0 => "0".to_string(),
        Code::Digit1 => "1".to_string(),
        Code::Digit2 => "2".to_string(),
        Code::Digit3 => "3".to_string(),
        Code::Digit4 => "4".to_string(),
        Code::Digit5 => "5".to_string(),
        Code::Digit6 => "6".to_string(),
        Code::Digit7 => "7".to_string(),
        Code::Digit8 => "8".to_string(),
        Code::Digit9 => "9".to_string(),
        Code::F1 => "f1".to_string(),
        Code::F2 => "f2".to_string(),
        Code::F3 => "f3".to_string(),
        Code::F4 => "f4".to_string(),
        Code::F5 => "f5".to_string(),
        Code::F6 => "f6".to_string(),
        Code::F7 => "f7".to_string(),
        Code::F8 => "f8".to_string(),
        Code::F9 => "f9".to_string(),
        Code::F10 => "f10".to_string(),
        Code::F11 => "f11".to_string(),
        Code::F12 => "f12".to_string(),
        other => format!("{other:?}").to_lowercase(),
    };
    parts.push(&key);
    parts.join("+")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_modifier_combinations() {
        let (modifiers, code) = parse("alt+space").expect("parse");
        assert!(modifiers.contains(Modifiers::ALT));
        assert_eq!(code, Code::Space);

        let (modifiers, code) = parse("cmd+shift+k").expect("parse");
        assert!(modifiers.contains(Modifiers::SUPER));
        assert!(modifiers.contains(Modifiers::SHIFT));
        assert_eq!(code, Code::KeyK);

        let (modifiers, code) = parse("CTRL + ALT + F5").expect("parse");
        assert!(modifiers.contains(Modifiers::CONTROL));
        assert!(modifiers.contains(Modifiers::ALT));
        assert_eq!(code, Code::F5);

        let (_, code) = parse("alt+digit7").expect("parse");
        assert_eq!(code, Code::Digit7);
    }

    #[test]
    fn rejects_incomplete_or_unsafe_shortcuts() {
        assert!(parse("").is_err());
        assert!(parse("space").is_err());
        assert!(parse("alt+").is_err());
        assert!(parse("alt+space+space").is_err());
        assert!(parse("alt+nope").is_err());
    }

    #[test]
    fn formats_round_trip() {
        let (modifiers, code) = parse("cmd+shift+a").expect("parse");
        assert_eq!(format(modifiers, code), "cmd+shift+a");
        let (modifiers, code) = parse("alt+space").expect("parse");
        assert_eq!(format(modifiers, code), "alt+space");
    }

    #[test]
    fn default_shortcut_is_available_and_keeps_raycast_free() {
        // The default must stay Ctrl+Option+Space: plain Option+Space belongs
        // to Raycast on this machine.
        let spec = crate::DEFAULT_HOTKEY;
        let (modifiers, code) = parse(spec).expect("default parses");
        assert!(modifiers.contains(Modifiers::CONTROL));
        assert!(modifiers.contains(Modifiers::ALT));
        assert!(!modifiers.contains(Modifiers::SUPER));
        assert_eq!(code, Code::Space);
        assert_eq!(format(modifiers, code), spec);
        assert_ne!(spec, "alt+space");
    }

    #[test]
    fn digit_and_function_keys_round_trip() {
        for spec in [
            "ctrl+alt+0",
            "ctrl+alt+9",
            "ctrl+alt+digit7",
            "ctrl+shift+f12",
            "cmd+option+f1",
        ] {
            let (modifiers, code) = parse(spec).expect("parse");
            let rendered = format(modifiers, code);
            let (again, _) = parse(&rendered).expect("reparse");
            assert_eq!(format(again, code), rendered);
        }
        let (modifiers, code) = parse("ctrl+alt+9").expect("parse");
        assert_eq!(format(modifiers, code), "ctrl+alt+9");
    }

    struct FakeRegistry {
        registered: Vec<String>,
        taken: Vec<String>,
        calls: Vec<String>,
    }

    impl FakeRegistry {
        fn new(initial: &str, taken: &[&str]) -> Self {
            FakeRegistry {
                registered: vec![initial.to_string()],
                taken: taken.iter().map(|value| value.to_string()).collect(),
                calls: Vec::new(),
            }
        }
    }

    impl HotkeyRegistry for FakeRegistry {
        fn register(&mut self, spec: &str) -> Result<(), String> {
            self.calls.push(format!("register:{spec}"));
            if self.taken.iter().any(|value| value == spec) {
                return Err("taken".into());
            }
            if self.registered.iter().any(|value| value == spec) {
                return Err("already registered".into());
            }
            self.registered.push(spec.to_string());
            Ok(())
        }

        fn unregister(&mut self, spec: &str) -> Result<(), String> {
            self.calls.push(format!("unregister:{spec}"));
            let Ok((modifiers, code)) = parse(spec) else {
                return Err("unparseable".into());
            };
            let normalized = format(modifiers, code);
            self.registered
                .retain(|value| value != &normalized && value != spec);
            Ok(())
        }
    }

    #[test]
    fn switching_registers_the_new_key_before_releasing_the_old_one() {
        let mut registry = FakeRegistry::new("ctrl+alt+space", &[]);
        let change = switch(&mut registry, "ctrl+alt+space", "Ctrl+Alt+K").expect("switch");
        assert_eq!(
            change,
            HotkeyChange::Changed {
                previous: "ctrl+alt+space".into(),
                next: "ctrl+alt+k".into()
            }
        );
        assert!(registry
            .registered
            .iter()
            .any(|value| value == "ctrl+alt+k"));
        // The old key is still registered until the setting was persisted.
        assert!(registry
            .registered
            .iter()
            .any(|value| value == "ctrl+alt+space"));
        assert!(commit(&mut registry, &change).is_none());
        assert!(!registry
            .registered
            .iter()
            .any(|value| value == "ctrl+alt+space"));
        assert_eq!(
            registry.calls.first().map(String::as_str),
            Some("register:ctrl+alt+k")
        );
    }

    #[test]
    fn a_taken_shortcut_keeps_the_previous_registration() {
        let mut registry = FakeRegistry::new("ctrl+alt+space", &["cmd+space"]);
        let error = switch(&mut registry, "ctrl+alt+space", "cmd+space").expect_err("taken");
        assert_eq!(error, "taken");
        assert!(registry
            .registered
            .iter()
            .any(|value| value == "ctrl+alt+space"));
        assert!(!registry.registered.iter().any(|value| value == "cmd+space"));
        assert!(registry
            .calls
            .iter()
            .all(|call| !call.starts_with("unregister")));
    }

    #[test]
    fn reapplying_the_same_shortcut_is_a_no_op() {
        let mut registry = FakeRegistry::new("ctrl+alt+space", &[]);
        let change = switch(&mut registry, "ctrl+alt+space", "Ctrl+Alt+Space").expect("switch");
        assert_eq!(change, HotkeyChange::Unchanged("ctrl+alt+space".into()));
        assert!(registry.calls.is_empty());
    }

    #[test]
    fn rollback_releases_only_the_new_shortcut() {
        let mut registry = FakeRegistry::new("ctrl+alt+space", &[]);
        let change = switch(&mut registry, "ctrl+alt+space", "ctrl+alt+k").expect("switch");
        assert!(rollback(&mut registry, &change).is_none());
        assert!(!registry
            .registered
            .iter()
            .any(|value| value == "ctrl+alt+k"));
        assert!(registry
            .registered
            .iter()
            .any(|value| value == "ctrl+alt+space"));
    }

    #[test]
    fn malformed_stored_shortcut_does_not_block_a_new_one() {
        let mut registry = FakeRegistry::new("garbage", &[]);
        let change = switch(&mut registry, "garbage", "ctrl+alt+k").expect("switch");
        // The old value cannot be released, so the failure is reported. It
        // must not undo the new registration.
        assert!(commit(&mut registry, &change).is_some());
        assert!(registry
            .registered
            .iter()
            .any(|value| value == "ctrl+alt+k"));
    }
}
