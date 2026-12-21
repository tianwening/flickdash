pub fn validate(key: &str, value: &str) -> Result<(), &'static str> {
    match key {
        "search.sensitivity" => match value {
            "low" | "medium" | "high" => Ok(()),
            _ => Err("无效的搜索灵敏度"),
        },
        "appearance" => match value {
            "auto" | "light" | "dark" => Ok(()),
            _ => Err("无效的主题"),
        },
        "history.enabled" => match value {
            "true" | "false" => Ok(()),
            _ => Err("无效的历史记录开关"),
        },
        "tray.enabled" => match value {
            "true" | "false" => Ok(()),
            _ => Err("无效的托盘开关"),
        },
        "hotkey" => Err("快捷键只能通过“应用”写入"),
        "appearance.material" => Err("面板材质只能通过专用接口设置"),
        _ => Err("未知设置项"),
    }
}

pub fn validate_material(value: &str) -> Result<(), &'static str> {
    match value {
        "glass" | "solid" => Ok(()),
        _ => Err("无效的面板材质"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_only_values_for_their_own_key() {
        let domains: &[(&str, &[&str])] = &[
            ("search.sensitivity", &["low", "medium", "high"]),
            ("appearance", &["auto", "light", "dark"]),
            ("history.enabled", &["true", "false"]),
            ("tray.enabled", &["true", "false"]),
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
