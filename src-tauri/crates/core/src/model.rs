use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CommandKind {
    App,
    Plugin,
    Builtin,
    Link,
}

impl CommandKind {
    pub fn priority(self) -> u8 {
        match self {
            CommandKind::Link => 4,
            CommandKind::App => 3,
            CommandKind::Plugin => 2,
            CommandKind::Builtin => 1,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PluginMode {
    #[serde(rename = "view")]
    View,
    #[serde(rename = "no-view")]
    NoView,
    #[serde(rename = "menu-bar")]
    MenuBar,
}

impl PluginMode {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "view" => Some(PluginMode::View),
            "no-view" => Some(PluginMode::NoView),
            "menu-bar" => Some(PluginMode::MenuBar),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            PluginMode::View => "view",
            PluginMode::NoView => "no-view",
            PluginMode::MenuBar => "menu-bar",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum CommandPayload {
    App {
        path: String,
        bundle_id: Option<String>,
    },
    Plugin {
        extension: String,
        command: String,
        entry: String,
        mode: PluginMode,
    },
    Builtin {
        action: String,
    },
    Link {
        target: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Command {
    pub id: String,
    pub kind: CommandKind,
    pub title: String,
    pub subtitle: Option<String>,
    /// Keywords that come from the application itself (bundle names, other
    /// localised names, plugin keywords).
    pub keywords: Vec<String>,
    /// User-defined aliases. They are kept apart from `keywords` so removing an
    /// alias never removes a keyword the platform layer provided.
    #[serde(default)]
    pub aliases: Vec<String>,
    pub payload: CommandPayload,
}

impl Command {
    pub fn app(
        path: impl Into<String>,
        bundle_id: Option<String>,
        title: impl Into<String>,
    ) -> Self {
        let path = path.into();
        let id = match &bundle_id {
            Some(bundle) => format!("app:{bundle}"),
            None => format!("app:{path}"),
        };
        Command {
            id,
            kind: CommandKind::App,
            title: title.into(),
            subtitle: None,
            keywords: Vec::new(),
            aliases: Vec::new(),
            payload: CommandPayload::App { path, bundle_id },
        }
    }

    pub fn with_keywords(mut self, keywords: Vec<String>) -> Self {
        self.keywords = keywords;
        self
    }

    /// Replaces the user-defined aliases of this command.
    pub fn with_aliases(mut self, aliases: Vec<String>) -> Self {
        self.aliases = aliases;
        self
    }

    pub fn plugin(
        extension: impl Into<String>,
        command: impl Into<String>,
        entry: impl Into<String>,
        mode: PluginMode,
        title: impl Into<String>,
        subtitle: Option<String>,
        keywords: Vec<String>,
    ) -> Self {
        let extension = extension.into();
        let command = command.into();
        Command {
            id: format!("plugin:{extension}/{command}"),
            kind: CommandKind::Plugin,
            title: title.into(),
            subtitle,
            keywords,
            aliases: Vec::new(),
            payload: CommandPayload::Plugin {
                extension,
                command,
                entry: entry.into(),
                mode,
            },
        }
    }

    pub fn builtin(
        action: impl Into<String>,
        title: impl Into<String>,
        subtitle: Option<String>,
        keywords: Vec<String>,
    ) -> Self {
        let action = action.into();
        Command {
            id: format!("builtin:{action}"),
            kind: CommandKind::Builtin,
            title: title.into(),
            subtitle,
            keywords,
            aliases: Vec::new(),
            payload: CommandPayload::Builtin { action },
        }
    }

    pub fn link(
        id: impl Into<String>,
        title: impl Into<String>,
        target: impl Into<String>,
        keywords: Vec<String>,
    ) -> Self {
        let target = target.into();
        Command {
            id: id.into(),
            kind: CommandKind::Link,
            title: title.into(),
            subtitle: Some(target.clone()),
            keywords,
            aliases: Vec::new(),
            payload: CommandPayload::Link { target },
        }
    }
}
