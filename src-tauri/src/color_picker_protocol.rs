//! The small, versioned protocol between the launcher and the isolated
//! color-picker helper.
//!
//! Pixel data never crosses this boundary. The helper sends an allowlisted
//! color and format, while the launcher validates them, writes the clipboard
//! and acknowledges the result.

use serde::{Deserialize, Serialize};

pub const PROTOCOL_VERSION: u8 = 2;
pub const HELPER_FAILED_CODE: &str = "error.color_picker.helper_failed";
pub const CLIPBOARD_FAILED_CODE: &str = "error.clipboard.write_failed";

use flickdash_core::color_picker::{ColorFormat, Rgb8, RECENT_COLOR_LIMIT};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NativeStrings {
    pub copy: String,
    pub cancel: String,
    pub copied: String,
    pub copying: String,
    pub left_click: String,
    pub right_click: String,
    pub cycle_format: String,
    pub format: String,
    pub move_pixel: String,
    pub freeze: String,
    pub unfreeze: String,
    pub frozen: String,
    pub recent: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StartConfig {
    pub version: u8,
    pub format: String,
    pub recent: Vec<String>,
    pub strings: NativeStrings,
}

impl StartConfig {
    pub fn valid(&self) -> bool {
        self.version == PROTOCOL_VERSION
            && ColorFormat::parse(&self.format).is_some()
            && self.recent.len() <= RECENT_COLOR_LIMIT
            && self
                .recent
                .iter()
                .all(|value| Rgb8::parse_hex(value).is_some())
            && self.strings.valid()
    }
}

impl NativeStrings {
    fn valid(&self) -> bool {
        [
            &self.copy,
            &self.cancel,
            &self.copied,
            &self.copying,
            &self.left_click,
            &self.right_click,
            &self.cycle_format,
            &self.format,
            &self.move_pixel,
            &self.freeze,
            &self.unfreeze,
            &self.frozen,
            &self.recent,
        ]
        .into_iter()
        .all(|value| {
            !value.trim().is_empty()
                && value.chars().count() <= 64
                && !value.chars().any(char::is_control)
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum HelperEvent {
    Format { format: String },
    Commit { format: String, rgb: String },
    Cancelled,
    Error { code: String },
}

impl HelperEvent {
    pub fn parse(line: &str) -> Result<Self, String> {
        if line.len() > 4096 {
            return Err("helper message is too long".to_string());
        }
        let event: Self = serde_json::from_str(line).map_err(|error| error.to_string())?;
        let valid = match &event {
            Self::Format { format } => ColorFormat::parse(format).is_some(),
            Self::Commit { format, rgb } => {
                ColorFormat::parse(format).is_some() && Rgb8::parse_hex(rgb).is_some()
            }
            Self::Error { code } => known_error_code(code),
            Self::Cancelled => true,
        };
        if valid {
            Ok(event)
        } else {
            Err("helper message contains an unsupported value".to_string())
        }
    }
}

pub fn parse_rgb(value: &str) -> Option<Rgb8> {
    Rgb8::parse_hex(value)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum HostMessage {
    Start(Box<StartConfig>),
    Ack { ok: bool },
}

pub fn known_error_code(code: &str) -> bool {
    matches!(
        code,
        "error.color_picker.permission_denied"
            | "error.color_picker.unsupported"
            | "error.color_picker.capture_failed"
            | "error.color_picker.helper_failed"
            | "error.clipboard.write_failed"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strings() -> NativeStrings {
        NativeStrings {
            copy: "Copy".to_string(),
            cancel: "Cancel".to_string(),
            copied: "Copied".to_string(),
            copying: "Copying".to_string(),
            left_click: "Left click".to_string(),
            right_click: "Right click".to_string(),
            cycle_format: "Cycle format".to_string(),
            format: "Format".to_string(),
            move_pixel: "Move 1 px".to_string(),
            freeze: "Freeze".to_string(),
            unfreeze: "Unfreeze".to_string(),
            frozen: "Frozen".to_string(),
            recent: "Recent".to_string(),
        }
    }

    #[test]
    fn accepts_only_versioned_configs_and_known_events() {
        let config = StartConfig {
            version: PROTOCOL_VERSION,
            format: "rgb".to_string(),
            recent: vec!["#112233".to_string(), "#a0ff10".to_string()],
            strings: strings(),
        };
        assert!(config.valid());
        let mut bad_color = config.clone();
        bad_color.recent = vec!["#12345".to_string()];
        assert!(!bad_color.valid());
        let mut too_many = config.clone();
        too_many.recent = vec!["#112233".to_string(); RECENT_COLOR_LIMIT + 1];
        assert!(!too_many.valid());
        let mut old_version = config.clone();
        old_version.version = PROTOCOL_VERSION - 1;
        assert!(!old_version.valid());

        assert_eq!(
            HelperEvent::parse(r##"{"type":"commit","format":"hsl","rgb":"#123456"}"##),
            Ok(HelperEvent::Commit {
                format: "hsl".to_string(),
                rgb: "#123456".to_string(),
            })
        );
        assert!(
            HelperEvent::parse(r##"{"type":"commit","format":"oklch","rgb":"#123456"}"##).is_err()
        );
        assert!(
            HelperEvent::parse(r##"{"type":"commit","format":"hex","rgb":"not-a-color"}"##)
                .is_err()
        );
        assert!(HelperEvent::parse(r#"{"type":"error","code":"arbitrary"}"#).is_err());
        let start = HostMessage::Start(Box::new(StartConfig {
            version: PROTOCOL_VERSION,
            format: "hex".to_string(),
            recent: vec!["#123456".to_string()],
            strings: strings(),
        }));
        let encoded = serde_json::to_string(&start).unwrap();
        assert!(encoded.starts_with(r#"{"type":"start","version":2"#));
        assert_eq!(
            serde_json::from_str::<HostMessage>(&encoded).unwrap(),
            start
        );
        assert_eq!(
            parse_rgb("#a0Ff10"),
            Some(flickdash_core::color_picker::Rgb8::new(160, 255, 16))
        );
        assert_eq!(parse_rgb("red"), None);
    }
}
