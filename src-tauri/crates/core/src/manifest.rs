use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::model::PluginMode;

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
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtensionManifest {
    pub name: String,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub platforms: Option<Vec<String>>,
    #[serde(default)]
    pub commands: Vec<ManifestCommand>,
}

#[derive(Debug, thiserror::Error)]
pub enum ManifestError {
    #[error("invalid manifest json: {0}")]
    Json(#[from] serde_json::Error),
    #[error("invalid command name: {0}")]
    InvalidCommandName(String),
    #[error("unsupported command mode: {0}")]
    UnsupportedMode(String),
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
        for command in &manifest.commands {
            validate_command_name(&command.name)?;
        }
        Ok(manifest)
    }

    pub fn display_title(&self) -> &str {
        self.title.as_deref().unwrap_or(&self.name)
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
            Some(values) => values.iter().any(|value| value == platform.manifest_name()),
        }
    }

    pub fn command_supports_platform(
        &self,
        command: &ManifestCommand,
        platform: Platform,
    ) -> bool {
        if !self.supports_platform(platform) {
            return false;
        }
        match &command.platforms {
            None => true,
            Some(values) => values.iter().any(|value| value == platform.manifest_name()),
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

#[cfg(test)]
mod tests {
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
        let error = ExtensionManifest::parse(
            r#"{"name":"evil","commands":[{"name":"../escape"}]}"#,
        )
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
}
