pub fn validate(key: &str, value: &str) -> Result<(), &'static str> {
    match key {
        "search.sensitivity" => match value {
            "low" | "medium" | "high" => Ok(()),
            _ => Err("error.setting.invalid_sensitivity"),
        },
        "search.escape_behavior" => match value {
            "clear-or-back" | "navigate-back" | "close-window" => Ok(()),
            _ => Err("error.setting.invalid_escape_behavior"),
        },
        "appearance" => match value {
            "auto" | "light" | "dark" => Ok(()),
            _ => Err("error.setting.invalid_theme"),
        },
        "appearance.light_theme" => match value {
            "default" | "slate" | "teal" | "sage" | "sand" | "dawn" | "rose" | "mist" | "peach" => {
                Ok(())
            }
            _ => Err("error.setting.invalid_theme_preset"),
        },
        "appearance.dark_theme" => match value {
            "default" | "obsidian" | "ocean" | "forest" | "midnight" | "ember" | "rosewood"
            | "nord" | "graphite" => Ok(()),
            _ => Err("error.setting.invalid_theme_preset"),
        },
        "appearance.high_refresh" => match value {
            "true" | "false" => Ok(()),
            _ => Err("error.setting.invalid_high_refresh_flag"),
        },
        "history.enabled" => match value {
            "true" | "false" => Ok(()),
            _ => Err("error.setting.invalid_history_flag"),
        },
        "tray.enabled" => match value {
            "true" | "false" => Ok(()),
            _ => Err("error.setting.invalid_tray_flag"),
        },
        "apps.enabled" | "apps.include_system_settings" => match value {
            "true" | "false" => Ok(()),
            _ => Err("error.setting.invalid_apps_flag"),
        },
        "apple_shortcuts.enabled" => match value {
            "true" | "false" => Ok(()),
            _ => Err("error.setting.invalid_apple_shortcuts_flag"),
        },
        "powertoys.enabled" => match value {
            "true" | "false" => Ok(()),
            _ => Err("error.setting.invalid_powertoys_flag"),
        },
        "packages.provider" => match value {
            "auto" | "brew" | "winget" | "scoop" | "choco" => Ok(()),
            _ => Err("error.setting.invalid_packages_provider"),
        },
        "window.gap" => match value {
            "0" | "4" | "8" | "12" | "16" => Ok(()),
            _ => Err("error.setting.invalid_window_gap"),
        },
        "emoji.skin_tone" => match value {
            "default" | "light" | "medium-light" | "medium" | "medium-dark" | "dark" => Ok(()),
            _ => Err("error.setting.invalid_emoji_skin_tone"),
        },
        "emoji.primary_action" => match value {
            "paste" | "copy" => Ok(()),
            _ => Err("error.setting.invalid_emoji_primary_action"),
        },
        "emoji.pinned" => {
            if is_emoji_list(value, 64) {
                Ok(())
            } else {
                Err("error.setting.invalid_emoji_list")
            }
        }
        "emoji.recent" => {
            if is_emoji_list(value, 48) {
                Ok(())
            } else {
                Err("error.setting.invalid_emoji_list")
            }
        }
        "hotkey" => Err("error.setting.hotkey_read_only"),
        "appearance.material" => Err("error.setting.material_read_only"),
        "bookmarks.browsers" => {
            if is_string_list(value) {
                Ok(())
            } else {
                Err("error.setting.invalid_bookmark_browsers")
            }
        }
        "browser.blocked_sites" | "browser.forgotten" => {
            if is_string_list(value) {
                Ok(())
            } else {
                Err("error.setting.invalid_browser_list")
            }
        }
        "browser.nicknames" => {
            if serde_json::from_str::<std::collections::HashMap<String, String>>(value).is_ok() {
                Ok(())
            } else {
                Err("error.setting.invalid_browser_nicknames")
            }
        }
        "appearance.locale" => {
            if value == "system" || is_locale_tag(value) {
                Ok(())
            } else {
                Err("error.setting.invalid_locale")
            }
        }
        _ => Err("error.setting.unknown_key"),
    }
}

/// A JSON array of short strings, for example `["chrome","firefox"]`.
fn is_string_list(value: &str) -> bool {
    let Ok(serde_json::Value::Array(items)) = serde_json::from_str::<serde_json::Value>(value)
    else {
        return false;
    };
    items.iter().all(|item| {
        item.as_str()
            .is_some_and(|text| !text.is_empty() && text.len() <= 32)
    })
}

/// A bounded JSON array of emoji or symbol strings (ZWJ sequences can be up to ~48 UTF-8 bytes).
fn is_emoji_list(value: &str, max_items: usize) -> bool {
    let Ok(serde_json::Value::Array(items)) = serde_json::from_str::<serde_json::Value>(value)
    else {
        return false;
    };
    items.len() <= max_items
        && items.iter().all(|item| {
            item.as_str()
                .is_some_and(|text| !text.is_empty() && text.len() <= 48)
        })
}

/// A BCP 47 language tag such as `zh-CN`, `en-US` or `ja-JP`.
///
/// The backend does not know which languages exist — that is the front
/// end's business — so it only checks the shape of the tag.
fn is_locale_tag(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 35
        && value.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
        && !value.starts_with('-')
        && !value.ends_with('-')
}

pub fn validate_material(value: &str) -> Result<(), &'static str> {
    match value {
        "glass" | "solid" => Ok(()),
        _ => Err("error.setting.invalid_material"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_language_setting_accepts_system_or_a_language_tag() {
        assert!(validate("appearance.locale", "system").is_ok());
        assert!(validate("appearance.locale", "zh-CN").is_ok());
        assert!(validate("appearance.locale", "ja-JP").is_ok());
        assert!(validate("appearance.locale", "ko-KR").is_ok());
        assert!(validate("appearance.locale", "").is_err());
        assert!(validate("appearance.locale", "not a tag").is_err());
        assert!(validate("appearance.locale", "-leading").is_err());
    }

    #[test]
    fn accepts_only_values_for_their_own_key() {
        let domains: &[(&str, &[&str])] = &[
            ("search.sensitivity", &["low", "medium", "high"]),
            (
                "search.escape_behavior",
                &["clear-or-back", "navigate-back", "close-window"],
            ),
            ("appearance", &["auto", "light", "dark"]),
            (
                "appearance.light_theme",
                &["default", "slate", "teal", "sage", "sand", "dawn", "rose"],
            ),
            (
                "appearance.dark_theme",
                &[
                    "default", "obsidian", "ocean", "forest", "midnight", "ember", "rosewood",
                ],
            ),
            ("history.enabled", &["true", "false"]),
            ("tray.enabled", &["true", "false"]),
            ("appearance.high_refresh", &["true", "false"]),
            ("apps.enabled", &["true", "false"]),
            ("apps.include_system_settings", &["true", "false"]),
            ("apple_shortcuts.enabled", &["true", "false"]),
            ("powertoys.enabled", &["true", "false"]),
            (
                "packages.provider",
                &["auto", "brew", "winget", "scoop", "choco"],
            ),
            ("window.gap", &["0", "4", "8", "12", "16"]),
            (
                "emoji.skin_tone",
                &[
                    "default",
                    "light",
                    "medium-light",
                    "medium",
                    "medium-dark",
                    "dark",
                ],
            ),
            ("emoji.primary_action", &["paste", "copy"]),
        ];
        for &(key, allowed) in domains {
            for &(_, values) in domains {
                for &value in values {
                    assert_eq!(validate(key, value).is_ok(), allowed.contains(&value));
                }
            }
            for value in [
                "", "HIGH", "system", "1", "True", " false", "dark\n", "glass",
            ] {
                assert!(validate(key, value).is_err());
            }
        }
    }

    #[test]
    fn requires_dedicated_commands() {
        assert!(validate("hotkey", "Alt+Space").is_err());
        for material in ["glass", "solid"] {
            assert!(validate("appearance.material", material).is_err());
            assert!(validate_material(material).is_ok());
        }
        for material in ["", "Glass", "solid ", "auto", "unknown"] {
            assert!(validate_material(material).is_err());
        }
    }

    #[test]
    fn validates_emoji_pinned_and_recent_lists() {
        assert!(validate("emoji.pinned", "[]").is_ok());
        assert!(validate("emoji.pinned", r#"["🚀","🧑‍💻","⌘"]"#).is_ok());
        assert!(validate("emoji.recent", r#"["😀","→"]"#).is_ok());
        assert!(validate("emoji.pinned", "not-json").is_err());
        assert!(validate("emoji.pinned", r#"[""]"#).is_err());
        assert!(validate("emoji.pinned", "[123]").is_err());
        let too_many = serde_json::to_string(&vec!["😀"; 65]).unwrap();
        assert!(validate("emoji.pinned", &too_many).is_err());
        let too_many_recent = serde_json::to_string(&vec!["😀"; 49]).unwrap();
        assert!(validate("emoji.recent", &too_many_recent).is_err());
    }

    #[test]
    fn rejects_unknown_keys_and_extended_inputs() {
        for key in [
            "",
            "theme",
            "Appearance",
            "appearance ",
            "search.sensitivity\0",
        ] {
            assert!(validate(key, "dark").is_err());
        }
        assert!(validate("search.sensitivity", "medium").is_ok());
        assert!(validate("search.sensitivityx", "medium").is_err());
        assert!(validate("search.sensitivity", "mediumx").is_err());
        let oversized = "x".repeat(65_536);
        assert!(validate(&oversized, "dark").is_err());
        assert!(validate("appearance", &oversized).is_err());
        assert!(validate_material(&oversized).is_err());
    }
}
