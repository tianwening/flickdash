use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::model::PluginMode;
use serde_json::{Map, Value};

#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum PreferenceType {
    Textfield,
    Password,
    Checkbox,
    Dropdown,
    File,
    Directory,
    #[serde(rename = "appPicker")]
    AppPicker,
}

impl PreferenceType {
    /// The name a manifest uses for this kind of field.
    ///
    /// The spelling is the one `serde` accepts, so a manifest that is read
    /// can be handed back without a translation step.
    pub fn as_str(&self) -> String {
        match self {
            PreferenceType::Textfield => "textfield".to_string(),
            PreferenceType::Password => "Password".to_lowercase(),
            PreferenceType::Checkbox => "checkbox".to_string(),
            PreferenceType::Dropdown => "dropdown".to_string(),
            PreferenceType::File => "file".to_string(),
            PreferenceType::Directory => "directory".to_string(),
            PreferenceType::AppPicker => "appPicker".to_string(),
        }
    }
}

/// One option of a choice field.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct PreferenceOption {
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub value: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Preference {
    pub name: String,
    #[serde(rename = "type")]
    pub kind: PreferenceType,
    #[serde(default)]
    pub required: bool,
    pub default: Option<Value>,
    pub label: Option<String>,
    pub placeholder: Option<String>,
    pub title: Option<String>,
    pub description: Option<String>,
    #[serde(default)]
    pub data: Option<Vec<PreferenceOption>>,
}

impl Preference {
    fn accepts(&self, value: &Value) -> bool {
        match self.kind {
            PreferenceType::Checkbox => value.is_boolean(),
            PreferenceType::AppPicker => value.is_string() || value.is_object(),
            _ => value.is_string(),
        }
    }

    /// The value a field has when the user set nothing.
    ///
    /// A plugin reads its preferences as plain values, and it expects every
    /// declared field to be there. A text field that was never filled in is
    /// an empty text, a box that was never ticked is unchecked and a choice
    /// that was never made is its first option — the same values Raycast
    /// hands out. A field without a neutral value (a password, a choice
    /// without options) stays absent, so the plugin can tell that it has
    /// nothing.
    fn neutral_value(&self) -> Option<Value> {
        match self.kind {
            PreferenceType::Textfield | PreferenceType::File | PreferenceType::Directory => {
                Some(Value::String(String::new()))
            }
            PreferenceType::AppPicker => Some(Value::String(String::new())),
            PreferenceType::Checkbox => Some(Value::Bool(false)),
            PreferenceType::Dropdown => self
                .data
                .as_ref()
                .and_then(|options| options.first())
                .map(|option| Value::String(option.value.clone())),
            PreferenceType::Password => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    MacOs,
    Windows,
}

impl Platform {
    pub fn current() -> Self {
        if cfg!(target_os = "windows") {
            Platform::Windows
        } else {
            Platform::MacOs
        }
    }

    pub fn manifest_name(self) -> &'static str {
        match self {
            Platform::MacOs => "macOS",
            Platform::Windows => "Windows",
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ManifestCommand {
    pub name: String,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub mode: Option<String>,
    #[serde(default)]
    pub platforms: Option<Vec<String>>,
    #[serde(default)]
    pub keywords: Vec<String>,
    #[serde(default)]
    pub disabled_by_default: bool,
    /// The fields this command declares on its own.
    #[serde(default)]
    pub preferences: Vec<Preference>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtensionManifest {
    #[serde(default)]
    pub preferences: Vec<Preference>,
    pub name: String,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub platforms: Option<Vec<String>>,
    /// Present on native SDK extensions. Its absence marks a trusted
    /// pre-SDK Raycast-compatible manifest.
    #[serde(default)]
    pub sdk: Option<String>,
    /// Sensitive capabilities declared by the extension. A native manifest
    /// without this field declares none.
    #[serde(default)]
    pub permissions: Option<Vec<String>>,
    /// Exact host names or `*.example.com` wildcard domains allowed for
    /// Network.fetch.
    #[serde(default)]
    pub network: Vec<String>,
    #[serde(default)]
    pub commands: Vec<ManifestCommand>,
}

#[derive(Debug, thiserror::Error)]
pub enum ManifestError {
    #[error("invalid preference: {0}")]
    InvalidPreference(String),
    #[error("missing required preference: {0}")]
    MissingPreference(String),
    #[error("invalid manifest json: {0}")]
    Json(#[from] serde_json::Error),
    #[error("invalid command name: {0}")]
    InvalidCommandName(String),
    #[error("unsupported command mode: {0}")]
    UnsupportedMode(String),
    #[error("invalid permissions: {0}")]
    InvalidPermissions(String),
    #[error("unsupported sdk: {0}")]
    UnsupportedSdk(String),
}

fn validate_command_name(name: &str) -> Result<(), ManifestError> {
    let valid = !name.is_empty()
        && name.len() <= 64
        && name
            .chars()
            .all(|value| value.is_ascii_alphanumeric() || value == '-' || value == '_');
    if valid {
        Ok(())
    } else {
        Err(ManifestError::InvalidCommandName(name.to_string()))
    }
}

impl ExtensionManifest {
    pub fn parse(json: &str) -> Result<Self, ManifestError> {
        let manifest: ExtensionManifest = serde_json::from_str(json)?;
        if let Some(sdk) = &manifest.sdk {
            if sdk != crate::store_registry::SDK_NAME {
                return Err(ManifestError::UnsupportedSdk(sdk.clone()));
            }
        }
        crate::permissions::validate_manifest_permissions(
            manifest.permissions.as_deref(),
            &manifest.network,
        )
        .map_err(ManifestError::InvalidPermissions)?;
        let mut names = std::collections::HashSet::new();
        for field in &manifest.preferences {
            if field.name.trim().is_empty()
                || !names.insert(&field.name)
                || field
                    .default
                    .as_ref()
                    .is_some_and(|value| !field.accepts(value))
            {
                return Err(ManifestError::InvalidPreference(field.name.clone()));
            }
        }
        for command in &manifest.commands {
            validate_command_name(&command.name)?;
        }
        Ok(manifest)
    }

    pub fn resolve_preferences(
        &self,
        supplied: &Map<String, Value>,
    ) -> Result<Map<String, Value>, ManifestError> {
        let mut result = Map::new();
        for field in &self.preferences {
            let value = supplied
                .get(&field.name)
                .filter(|value| !value.is_null())
                .or(field.default.as_ref());
            if let Some(value) = value {
                if !field.accepts(value) {
                    return Err(ManifestError::InvalidPreference(field.name.clone()));
                }
                if !field.required || !value.as_str().is_some_and(|text| text.trim().is_empty()) {
                    result.insert(field.name.clone(), value.clone());
                    continue;
                }
            }
            if field.required {
                return Err(ManifestError::MissingPreference(field.name.clone()));
            }
            if let Some(neutral) = field.neutral_value() {
                result.insert(field.name.clone(), neutral);
            }
        }
        Ok(result)
    }

    /// The preferences of one command.
    ///
    /// A command may declare fields of its own, next to the fields the
    /// extension declares. A plugin reads them all with the same call, so
    /// both sets are resolved together: the fields of the command come last
    /// and win over a field of the same name.
    pub fn resolve_command_preferences(
        &self,
        supplied: &Map<String, Value>,
        command: &str,
    ) -> Result<Map<String, Value>, ManifestError> {
        let mut merged = self.clone();
        if let Some(found) = self.commands.iter().find(|entry| entry.name == command) {
            for field in &found.preferences {
                merged
                    .preferences
                    .retain(|existing| existing.name != field.name);
                merged.preferences.push(field.clone());
            }
        }
        merged.resolve_preferences(supplied)
    }

    pub fn display_title(&self) -> &str {
        self.title.as_deref().unwrap_or(&self.name)
    }

    /// The preference definitions of the extension and of its commands.
    ///
    /// The result is the shape the panel draws: the fields of the extension
    /// itself, and the fields every command declares. Only the definition of
    /// a field is handed out, never a value the user typed.
    pub fn preferences_payload(&self) -> Value {
        let mut root = Map::new();
        root.insert("name".into(), Value::String(self.name.clone()));
        if let Some(title) = &self.title {
            root.insert("title".into(), Value::String(title.clone()));
        }
        if let Some(sdk) = &self.sdk {
            root.insert("sdk".into(), Value::String(sdk.clone()));
        }
        root.insert(
            "permissions".into(),
            Value::Array(
                self.permissions
                    .clone()
                    .unwrap_or_default()
                    .into_iter()
                    .map(Value::String)
                    .collect(),
            ),
        );
        root.insert(
            "network".into(),
            Value::Array(self.network.iter().cloned().map(Value::String).collect()),
        );
        root.insert(
            "preferences".into(),
            Value::Array(
                self.preferences
                    .iter()
                    .map(preference_payload)
                    .collect::<Vec<_>>(),
            ),
        );
        root.insert(
            "commands".into(),
            Value::Array(
                self.commands
                    .iter()
                    .map(|command| {
                        let mut entry = Map::new();
                        entry.insert("name".into(), Value::String(command.name.clone()));
                        if let Some(title) = &command.title {
                            entry.insert("title".into(), Value::String(title.clone()));
                        }
                        entry.insert(
                            "preferences".into(),
                            Value::Array(
                                command
                                    .preferences
                                    .iter()
                                    .map(preference_payload)
                                    .collect::<Vec<_>>(),
                            ),
                        );
                        Value::Object(entry)
                    })
                    .collect::<Vec<_>>(),
            ),
        );
        Value::Object(root)
    }

    pub fn command_mode(&self, command: &ManifestCommand) -> Result<PluginMode, ManifestError> {
        match command.mode.as_deref() {
            None => Ok(PluginMode::View),
            Some(value) => PluginMode::parse(value)
                .ok_or_else(|| ManifestError::UnsupportedMode(value.to_string())),
        }
    }

    pub fn supports_platform(&self, platform: Platform) -> bool {
        match &self.platforms {
            None => true,
            Some(values) => values
                .iter()
                .any(|value| value.eq_ignore_ascii_case(platform.manifest_name())),
        }
    }

    pub fn command_supports_platform(&self, command: &ManifestCommand, platform: Platform) -> bool {
        if !self.supports_platform(platform) {
            return false;
        }
        match &command.platforms {
            None => true,
            Some(values) => values
                .iter()
                .any(|value| value.eq_ignore_ascii_case(platform.manifest_name())),
        }
    }

    pub fn available_commands(&self, platform: Platform) -> Vec<&ManifestCommand> {
        self.commands
            .iter()
            .filter(|command| self.command_supports_platform(command, platform))
            .collect()
    }

    pub fn entry_path(
        &self,
        root: &Path,
        command: &ManifestCommand,
    ) -> Result<PathBuf, ManifestError> {
        validate_command_name(&command.name)?;
        Ok(root.join(format!("{}.js", command.name)))
    }
}

/// One field of the payload, without the keys the manifest left out.
fn preference_payload(preference: &Preference) -> Value {
    let mut map = Map::new();
    map.insert("name".into(), Value::String(preference.name.clone()));
    map.insert("type".into(), Value::String(preference.kind.as_str()));
    map.insert("required".into(), Value::Bool(preference.required));
    if let Some(default) = &preference.default {
        map.insert("default".into(), default.clone());
    }
    if let Some(label) = &preference.label {
        map.insert("label".into(), Value::String(label.clone()));
    }
    if let Some(title) = &preference.title {
        map.insert("title".into(), Value::String(title.clone()));
    }
    if let Some(placeholder) = &preference.placeholder {
        map.insert("placeholder".into(), Value::String(placeholder.clone()));
    }
    if let Some(description) = &preference.description {
        map.insert("description".into(), Value::String(description.clone()));
    }
    if let Some(data) = &preference.data {
        map.insert(
            "data".into(),
            serde_json::to_value(data).unwrap_or(Value::Null),
        );
    }
    Value::Object(map)
}

#[cfg(test)]
mod tests {
    #[test]
    fn preference_defaults_and_overrides() {
        let manifest = ExtensionManifest::parse(
            r#"{"name":"demo","preferences":[
            {"name":"enabled","type":"checkbox","required":true,"default":false},
            {"name":"note","type":"textfield","label":"Note","placeholder":"Enter"}
        ]}"#,
        )
        .unwrap();
        assert_eq!(
            manifest.resolve_preferences(&Map::new()).unwrap()["enabled"],
            false
        );
        let mut values = Map::new();
        values.insert("enabled".into(), Value::Bool(true));
        assert_eq!(
            manifest.resolve_preferences(&values).unwrap()["enabled"],
            true
        );
        values.insert("enabled".into(), Value::String("true".into()));
        assert!(manifest.resolve_preferences(&values).is_err());
    }

    #[test]
    fn required_preference_missing() {
        let manifest = ExtensionManifest::parse(
            r#"{"name":"demo","preferences":[
            {"name":"token","type":"textfield","required":true}]}"#,
        )
        .unwrap();
        assert!(matches!(
            manifest.resolve_preferences(&Map::new()),
            Err(ManifestError::MissingPreference(_))
        ));
    }

    #[test]
    fn rejects_unknown_preference_type_and_invalid_default() {
        for kind in ["unknown", "checkbox"] {
            let json = serde_json::json!({"name":"demo","preferences":[
                {"name":"flag","type":kind,"default":"bad"}]});
            assert!(ExtensionManifest::parse(&json.to_string()).is_err());
        }
    }
    use super::*;

    const MANIFEST: &str = r#"{
        "name": "hello-world",
        "title": "Hello World",
        "description": "Sample extension",
        "commands": [
            { "name": "greet", "title": "Greet", "description": "Say hello", "mode": "view" },
            { "name": "quiet", "title": "Quiet", "mode": "no-view", "keywords": ["silent"] },
            { "name": "apple-script", "title": "Apple Script", "platforms": ["macOS"] }
        ]
    }"#;

    #[test]
    fn parses_raycast_style_manifest() {
        let manifest = ExtensionManifest::parse(MANIFEST).expect("manifest");
        assert_eq!(manifest.name, "hello-world");
        assert_eq!(manifest.display_title(), "Hello World");
        assert_eq!(manifest.commands.len(), 3);
        assert_eq!(
            manifest.command_mode(&manifest.commands[1]).expect("mode"),
            PluginMode::NoView
        );
        assert_eq!(
            manifest.command_mode(&manifest.commands[2]).expect("mode"),
            PluginMode::View
        );
    }

    #[test]
    fn filters_commands_by_platform() {
        let manifest = ExtensionManifest::parse(MANIFEST).expect("manifest");
        let mac = manifest.available_commands(Platform::MacOs);
        let windows = manifest.available_commands(Platform::Windows);
        assert_eq!(mac.len(), 3);
        assert_eq!(windows.len(), 2);
        assert!(windows.iter().all(|command| command.name != "apple-script"));
    }

    #[test]
    fn native_sdk_manifest_matches_store_ids_entries_and_platforms() {
        let source = include_str!("../../../../sdk/examples/package.json");
        let manifest = ExtensionManifest::parse(source).unwrap();
        let raw: Value = serde_json::from_str(source).unwrap();
        assert_eq!(raw["id"], manifest.name);
        for platform in [Platform::MacOs, Platform::Windows] {
            let commands = manifest.available_commands(platform);
            assert_eq!(commands.len(), 2);
            for (command, row) in commands.iter().zip(raw["commands"].as_array().unwrap()) {
                let entry = manifest.entry_path(Path::new(""), command).unwrap();
                assert_eq!(entry, Path::new(row["entry"].as_str().unwrap()));
            }
        }
    }

    #[test]
    fn extension_level_platforms_apply() {
        let manifest = ExtensionManifest::parse(
            r#"{"name":"mac-only","platforms":["macOS"],"commands":[{"name":"run"}]}"#,
        )
        .expect("manifest");
        assert!(manifest.supports_platform(Platform::MacOs));
        assert!(!manifest.supports_platform(Platform::Windows));
        assert!(manifest.available_commands(Platform::Windows).is_empty());
    }

    #[test]
    fn rejects_path_traversal_command_names() {
        let error =
            ExtensionManifest::parse(r#"{"name":"evil","commands":[{"name":"../escape"}]}"#)
                .expect_err("invalid");
        assert!(matches!(error, ManifestError::InvalidCommandName(_)));
    }

    #[test]
    fn rejects_unknown_mode() {
        let manifest = ExtensionManifest::parse(
            r#"{"name":"x","commands":[{"name":"run","mode":"telepathy"}]}"#,
        )
        .expect("manifest");
        assert!(matches!(
            manifest.command_mode(&manifest.commands[0]),
            Err(ManifestError::UnsupportedMode(_))
        ));
    }

    #[test]
    fn entry_path_is_command_js_in_root() {
        let manifest = ExtensionManifest::parse(MANIFEST).expect("manifest");
        let path = manifest
            .entry_path(Path::new("/plugins/hello-world"), &manifest.commands[0])
            .expect("path");
        assert_eq!(path, PathBuf::from("/plugins/hello-world/greet.js"));
    }

    #[test]
    fn the_preference_payload_holds_the_definitions_of_the_extension() {
        let manifest = ExtensionManifest::parse(
            r#"{
                "name": "demo",
                "title": "Demo",
                "preferences": [
                    {"name": "host", "type": "textfield", "required": true,
                     "label": "Host", "placeholder": "https://example.invalid"},
                    {"name": "mode", "type": "dropdown", "default": "fast",
                     "data": [{"title": "Fast", "value": "fast"}]}
                ],
                "commands": [
                    {"name": "sync", "title": "Sync",
                     "preferences": [{"name": "every", "type": "checkbox", "default": true}]}
                ]
            }"#,
        )
        .expect("manifest");
        let payload = manifest.preferences_payload();
        assert_eq!(payload["name"], "demo");
        assert_eq!(payload["title"], "Demo");
        assert_eq!(payload["preferences"][0]["type"], "textfield");
        assert_eq!(payload["preferences"][0]["required"], true);
        assert_eq!(payload["preferences"][0]["label"], "Host");
        assert_eq!(
            payload["preferences"][0]["placeholder"],
            "https://example.invalid"
        );
        assert_eq!(payload["preferences"][1]["default"], "fast");
        assert_eq!(payload["preferences"][1]["data"][0]["value"], "fast");
        assert_eq!(payload["commands"][0]["name"], "sync");
        assert_eq!(payload["commands"][0]["preferences"][0]["type"], "checkbox");
        assert_eq!(payload["commands"][0]["preferences"][0]["default"], true);
    }

    #[test]
    fn a_field_without_a_default_has_none_in_the_payload() {
        let manifest = ExtensionManifest::parse(
            r#"{"name":"demo","preferences":[{"name":"host","type":"textfield"}]}"#,
        )
        .expect("manifest");
        let payload = manifest.preferences_payload();
        assert!(payload["preferences"][0].get("default").is_none());
        assert!(payload["preferences"][0].get("label").is_none());
    }

    #[test]
    fn native_manifest_payload_carries_sdk_permissions_and_network_hosts() {
        let manifest = ExtensionManifest::parse(
            r#"{
                "name": "native-demo",
                "sdk": "@flickdash/api",
                "permissions": ["clipboard.write", "network"],
                "network": ["api.example.com"],
                "commands": [{"name": "run"}]
            }"#,
        )
        .expect("manifest");
        let payload = manifest.preferences_payload();
        assert_eq!(payload["sdk"], "@flickdash/api");
        assert_eq!(payload["permissions"][0], "clipboard.write");
        assert_eq!(payload["permissions"][1], "network");
        assert_eq!(payload["network"][0], "api.example.com");
    }

    #[test]
    fn unknown_sdk_is_rejected() {
        assert!(matches!(
            ExtensionManifest::parse(
                r#"{"name":"bad","sdk":"@raycast/api","commands":[{"name":"run"}]}"#
            ),
            Err(ManifestError::UnsupportedSdk(_))
        ));
    }
}
