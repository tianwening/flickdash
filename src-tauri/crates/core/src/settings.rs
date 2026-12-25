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
            "default" | "sage" | "dawn" | "mist" | "sand" => Ok(()),
            _ => Err("error.setting.invalid_theme_preset"),
        },
        "appearance.dark_theme" => match value {
            "default" | "midnight" | "forest" | "ocean" | "ember" => Ok(()),
            _ => Err("error.setting.invalid_theme_preset"),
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
        "packages.provider" => match value {
            "auto" | "brew" | "winget" | "scoop" | "choco" => Ok(()),
            _ => Err("error.setting.invalid_packages_provider"),
        },
        "hotkey" => Err("error.setting.hotkey_read_only"),
        "appearance.material" => Err("error.setting.material_read_only"),
        "bookmarks.browsers" => {
            if is_string_list(value) {
                Ok(())
            } else {
                Err("error.setting.invalid_bookmark_browsers")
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
    let Ok(serde_json::Value::Array(items)) = serde_json::from_str::<serde_json::Value>(value) else {
        return false;
    };
    items
        .iter()
        .all(|item| item.as_str().is_some_and(|text| !text.is_empty() && text.len() <= 32))
}

/// A BCP 47 language tag such as `zh-CN`, `en-US` or `ja-JP`.
///
/// The backend does not know which languages exist — that is the front
/// end's business — so it only checks the shape of the tag.
fn is_locale_tag(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 35
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-')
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
                &["default", "sage", "dawn", "mist", "sand"],
            ),
            (
                "appearance.dark_theme",
                &["default", "midnight", "forest", "ocean", "ember"],
            ),
            ("history.enabled", &["true", "false"]),
            ("tray.enabled", &["true", "false"]),
            ("apps.enabled", &["true", "false"]),
            ("apps.include_system_settings", &["true", "false"]),
            ("packages.provider", &["auto", "brew", "winget", "scoop", "choco"]),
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
