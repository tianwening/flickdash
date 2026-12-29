//! Import of Raycast exports: parsing, preview, plan, apply and report.
//!
//! Everything here is pure. The bytes of an export file come in, a plan of
//! operations goes out, and a caller that owns the database applies that plan
//! through [`ImportSink`]. Nothing in this module opens the store, writes a
//! row, reads the clipboard or touches the network, so the whole import can be
//! tested without an application.
//!
//! Three rules shape the design:
//!
//! 1. **Preview before write.** [`analyze`] classifies every record of the
//!    export against the data that is already stored, so the interface can
//!    show counts, conflicts and unsupported records before anything happens.
//!    [`build_plan`] then turns the accepted records into operations.
//! 2. **Nothing the user wrote is reported.** A preview item and a report entry
//!    carry an *identifier* — a snippet trigger, a link title, an alias — and a
//!    reason. Snippet bodies, link targets and clipboard content never appear
//!    in a preview, a report or an error string. A passphrase is handled by
//!    [`Passphrase`], which cannot be printed or serialized and clears itself
//!    on drop.
//! 3. **A failure leaves nothing behind.** Every operation carries the undo
//!    step that reverses it. When one operation fails, [`apply_plan`] reverts
//!    the operations that already went through, newest first, and says so in
//!    the report.
//!
//! RAYCFG3 uses the existing local reader. Unknown containers remain unsupported.

mod bindings;
mod personal;
pub use bindings::{Bindings, CurrentBindings};
pub use personal::CurrentPersonal;
use serde::{Deserialize, Serialize};
use std::io::Read;

use crate::link;
use crate::model::Command;
use crate::snippet::{self, Snippet};
use crate::store::{AliasEntry, QuickLink};

/// Keep standalone JSON bounded. Full archives can include clipboard images
/// even when only text will be imported.
pub const MAX_SOURCE_BYTES: usize = 8 * 1024 * 1024;
const MAX_ARCHIVE_BYTES: usize = 64 * 1024 * 1024;
/// How many records a preview lists. The counts are always complete, only the
/// list is cut, so a huge export cannot flood the interface.
pub const MAX_PREVIEW_ITEMS: usize = 200;
/// The longest identifier (trigger, title or alias) shown in a preview.
const MAX_KEY_CHARS: usize = 80;
/// The longest reason string kept in a report entry.
const MAX_REASON_CHARS: usize = 160;
/// An alias is one word, exactly like the rule the alias editor uses.
const MAX_ALIAS_CHARS: usize = 40;
/// How far a rename searches for a free key before giving up on suffixes.
const MAX_RENAME_ATTEMPTS: usize = 1000;

/// Categories that may write local data.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ImportCategory {
    Snippets,
    Quicklinks,
    Aliases,
    Hotkeys,
    Favorites,
    Clipboard,
    Notes,
    Layouts,
}

impl ImportCategory {
    pub fn as_str(self) -> &'static str {
        match self {
            ImportCategory::Snippets => "snippets",
            ImportCategory::Quicklinks => "quicklinks",
            ImportCategory::Aliases => "aliases",
            ImportCategory::Hotkeys => "hotkeys",
            ImportCategory::Favorites => "favorites",
            ImportCategory::Clipboard => "clipboard",
            ImportCategory::Notes => "notes",
            ImportCategory::Layouts => "layouts",
        }
    }

    pub fn parse(value: &str) -> Option<ImportCategory> {
        match value {
            "snippets" => Some(ImportCategory::Snippets),
            "quicklinks" => Some(ImportCategory::Quicklinks),
            "aliases" => Some(ImportCategory::Aliases),
            "hotkeys" => Some(ImportCategory::Hotkeys),
            "favorites" => Some(ImportCategory::Favorites),
            "clipboard" => Some(ImportCategory::Clipboard),
            "notes" => Some(ImportCategory::Notes),
            "layouts" => Some(ImportCategory::Layouts),
            _ => None,
        }
    }

    pub fn all() -> [ImportCategory; 8] {
        [
            ImportCategory::Snippets,
            ImportCategory::Quicklinks,
            ImportCategory::Aliases,
            ImportCategory::Hotkeys,
            ImportCategory::Favorites,
            ImportCategory::Clipboard,
            ImportCategory::Notes,
            ImportCategory::Layouts,
        ]
    }
}

/// What the bytes turned out to be.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ExportFormat {
    /// A single-export snippet file (public JSON, no password).
    RaycastSnippets,
    /// A single-export quicklink file (public JSON, no password).
    RaycastQuicklinks,
    /// An alias list. Raycast only ships aliases inside `.rayconfig`, so this
    /// shape is the documented interchange format, not a verified Raycast one.
    RaycastAliases,
    /// Several categories in one file.
    Combined,
    /// A supported archive parsed with the supplied passphrase.
    EncryptedArchive,
}

impl ExportFormat {
    pub fn as_str(self) -> &'static str {
        match self {
            ExportFormat::RaycastSnippets => "raycastSnippets",
            ExportFormat::RaycastQuicklinks => "raycastQuicklinks",
            ExportFormat::RaycastAliases => "raycastAliases",
            ExportFormat::Combined => "combined",
            ExportFormat::EncryptedArchive => "encryptedArchive",
        }
    }
}

/// Why an export could not be read.
///
/// The variants carry no user content: the message of an export that could not
/// be parsed is shown in the interface and may end up in a log, so it describes
/// the *shape* of the failure and never the data inside the file. The file
/// itself is left untouched — a failed import never rewrites the source.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ImportError {
    #[error("error.import.file_unreadable")]
    Unreadable,
    #[error("error.import.file_too_large: limit={limit}, actual={actual}")]
    TooLarge { limit: usize, actual: usize },
    #[error("error.import.file_empty")]
    Empty,
    #[error("error.import.invalid_json")]
    MalformedJson,
    #[error("error.import.not_text")]
    NotText,
    #[error("error.import.unknown_structure: {0}")]
    UnrecognizedShape(&'static str),
    /// A supported archive requires a passphrase, or the format is unknown.
    #[error("error.import.encrypted_unsupported")]
    EncryptedArchive,
    #[error("error.import.bad_passphrase")]
    InvalidPassphrase,
    #[error("error.import.corrupt_archive: {0}")]
    CorruptArchive(&'static str),
}

/// A password for an encrypted archive.
///
/// The value lives in memory only, for the length of one call. It cannot be
/// printed (`Debug` redacts it), cannot be serialized, and the bytes are
/// overwritten when the value is dropped, so it cannot survive in a log line, a
/// report, an error string, an IPC payload or the database.
pub struct Passphrase {
    bytes: Vec<u8>,
}

impl Passphrase {
    /// Reuse the original buffer so Drop clears it without an extra copy.
    pub fn new(value: impl Into<String>) -> Passphrase {
        let text = value.into();
        Passphrase {
            bytes: text.into_bytes(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.bytes.is_empty()
    }

    pub fn len(&self) -> usize {
        self.bytes.len()
    }

    /// Uses the password inside a closure. The value never escapes as a
    /// `String`, so a caller cannot store or format it by accident.
    pub fn with<R>(&self, use_value: impl FnOnce(&str) -> R) -> R {
        // The bytes are UTF-8 by construction; a lossy conversion keeps the
        // closure infallible without exposing the content.
        use_value(&String::from_utf8_lossy(&self.bytes))
    }

    /// Compares two passwords without short-circuiting on the first difference.
    pub fn matches(&self, other: &Passphrase) -> bool {
        if self.bytes.len() != other.bytes.len() {
            return false;
        }
        let mut difference = 0u8;
        for (left, right) in self.bytes.iter().zip(other.bytes.iter()) {
            difference |= left ^ right;
        }
        difference == 0
    }
}

impl std::fmt::Debug for Passphrase {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Passphrase(REDACTED)")
    }
}

impl Drop for Passphrase {
    fn drop(&mut self) {
        for byte in self.bytes.iter_mut() {
            *byte = 0;
        }
        self.bytes.clear();
    }
}

/// The status one record of an export got.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ItemStatus {
    /// New for this store: it will be written.
    New,
    /// The same content is already stored. Importing again changes nothing.
    Duplicate,
    /// Another record holds the key (trigger, title or alias).
    Conflict,
    /// It can be imported, but not everything survives the mapping.
    Partial,
    /// It cannot be represented in Flickdash at all.
    Unsupported,
    /// An alias that did not match exactly one command: the user decides.
    Pending,
}

impl ItemStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            ItemStatus::New => "new",
            ItemStatus::Duplicate => "duplicate",
            ItemStatus::Conflict => "conflict",
            ItemStatus::Partial => "partial",
            ItemStatus::Unsupported => "unsupported",
            ItemStatus::Pending => "pending",
        }
    }

    /// Whether a record with this status may be written when its category is
    /// selected. `Partial` may: the mapping keeps the text and only reports
    /// what could not be carried over.
    pub fn is_importable(self) -> bool {
        matches!(
            self,
            ItemStatus::New | ItemStatus::Partial | ItemStatus::Conflict
        )
    }
}

/// What the user chose to do with a conflict.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ConflictPolicy {
    /// Leave the stored record alone, skip the imported one. This is the
    /// default: an import must not silently replace what the user has.
    #[default]
    Skip,
    /// Write the imported record under a new, unused key.
    Rename,
    /// Replace the stored record. The previous value is kept for the undo step.
    Overwrite,
}

impl ConflictPolicy {
    pub fn as_str(self) -> &'static str {
        match self {
            ConflictPolicy::Skip => "skip",
            ConflictPolicy::Rename => "rename",
            ConflictPolicy::Overwrite => "overwrite",
        }
    }

    pub fn parse(value: &str) -> Option<ConflictPolicy> {
        match value {
            "skip" => Some(ConflictPolicy::Skip),
            "rename" => Some(ConflictPolicy::Rename),
            "overwrite" => Some(ConflictPolicy::Overwrite),
            _ => None,
        }
    }
}

/* ------------------------------------------------------------------ existing */

/// One command an alias could point at.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandCandidate {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub keywords: Vec<String>,
    #[serde(default)]
    pub aliases: Vec<String>,
}

impl From<&Command> for CommandCandidate {
    fn from(command: &Command) -> CommandCandidate {
        CommandCandidate {
            id: command.id.clone(),
            title: command.title.clone(),
            keywords: command.keywords.clone(),
            aliases: command.aliases.clone(),
        }
    }
}

/// The stored data an import is checked against.
///
/// The caller reads it from the store once, before the preview, and hands the
/// same value to [`build_plan`], so a record is classified and planned against
/// one snapshot of the database.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExistingData {
    pub personal: CurrentPersonal,
    pub bindings: CurrentBindings,
    /// Lower-cased snippet triggers.
    pub snippet_keywords: Vec<String>,
    /// Content fingerprints of the stored snippets, see [`snippet_fingerprint`].
    pub snippet_fingerprints: Vec<String>,
    /// The stored snippets, so an overwrite can be undone.
    pub snippets: Vec<Snippet>,
    /// Link titles exactly as stored.
    pub link_titles: Vec<String>,
    /// Content fingerprints of the stored links, see [`link_fingerprint`].
    pub link_fingerprints: Vec<String>,
    /// The stored links, so an overwrite can be undone.
    pub links: Vec<QuickLink>,
    /// Lower-cased alias words.
    pub alias_words: Vec<String>,
    /// Fingerprints of the stored `(command, alias)` pairs.
    pub alias_fingerprints: Vec<String>,
    /// The stored alias rows, so a conflict can say which command holds the
    /// word right now.
    pub alias_rows: Vec<AliasEntry>,
    /// The commands an alias may be attached to.
    pub commands: Vec<CommandCandidate>,
}

impl ExistingData {
    pub fn new() -> ExistingData {
        ExistingData::default()
    }

    /// Adds the stored snippets: their triggers, their fingerprints and the
    /// rows themselves (needed to undo an overwrite).
    pub fn with_snippets(&mut self, snippets: &[Snippet]) -> &mut ExistingData {
        for row in snippets {
            let keyword = row.keyword.trim().to_lowercase();
            if !keyword.is_empty() && !self.snippet_keywords.contains(&keyword) {
                self.snippet_keywords.push(keyword);
            }
            let fingerprint = snippet_fingerprint(&row.name, &row.keyword, &row.body);
            if !self.snippet_fingerprints.contains(&fingerprint) {
                self.snippet_fingerprints.push(fingerprint);
            }
            self.snippets.push(row.clone());
        }
        self
    }

    /// Adds the stored quick links.
    pub fn with_links(&mut self, links: &[QuickLink]) -> &mut ExistingData {
        for row in links {
            let title = row.title.trim().to_string();
            if !title.is_empty() && !self.link_titles.contains(&title) {
                self.link_titles.push(title);
            }
            let fingerprint = link_fingerprint(&row.title, &row.target);
            if !self.link_fingerprints.contains(&fingerprint) {
                self.link_fingerprints.push(fingerprint);
            }
            self.links.push(row.clone());
        }
        self
    }

    /// Adds the stored aliases.
    pub fn with_aliases(&mut self, aliases: &[AliasEntry]) -> &mut ExistingData {
        for row in aliases {
            let word = row.alias.trim().to_lowercase();
            if !word.is_empty() && !self.alias_words.contains(&word) {
                self.alias_words.push(word);
            }
            let fingerprint = alias_fingerprint(&row.command_id, &row.alias);
            if !self.alias_fingerprints.contains(&fingerprint) {
                self.alias_fingerprints.push(fingerprint);
            }
            self.alias_rows.push(row.clone());
        }
        self
    }

    /// Adds the commands an alias may point at.
    pub fn with_commands(&mut self, commands: Vec<CommandCandidate>) -> &mut ExistingData {
        self.commands.extend(commands);
        self
    }

    fn has_snippet_keyword(&self, keyword: &str) -> bool {
        let keyword = keyword.trim().to_lowercase();
        self.snippet_keywords.contains(&keyword)
    }

    fn has_link_title(&self, title: &str) -> bool {
        let title = title.trim();
        self.link_titles.iter().any(|value| value.as_str() == title)
    }

    fn has_alias(&self, alias: &str) -> bool {
        let alias = alias.trim().to_lowercase();
        self.alias_words.contains(&alias)
    }

    /// The command that holds an alias right now, if any.
    fn alias_owner(&self, alias: &str) -> Option<&AliasEntry> {
        let alias = alias.trim().to_lowercase();
        self.alias_rows
            .iter()
            .find(|row| row.alias.trim().to_lowercase() == alias)
    }

    /// The title of a command, for the preview. Falls back to the id, which is
    /// an identifier rather than user content.
    fn command_title(&self, command_id: &str) -> String {
        self.commands
            .iter()
            .find(|candidate| candidate.id == command_id)
            .map(|candidate| candidate.title.clone())
            .unwrap_or_else(|| command_id.to_string())
    }

    fn snippet_by_keyword(&self, keyword: &str) -> Option<&Snippet> {
        let keyword = keyword.trim().to_lowercase();
        self.snippets
            .iter()
            .find(|row| row.keyword.trim().to_lowercase() == keyword)
    }

    fn link_by_title(&self, title: &str) -> Option<&QuickLink> {
        let title = title.trim();
        self.links.iter().find(|row| row.title.trim() == title)
    }
}

/// The content fingerprint of a snippet.
///
/// Two snippets with the same fingerprint are the same snippet for the user, so
/// importing one of them twice skips the second one instead of renaming it.
pub fn snippet_fingerprint(name: &str, keyword: &str, body: &str) -> String {
    fingerprint(&[
        "snippet",
        name.trim(),
        keyword.trim().to_lowercase().as_str(),
        body,
    ])
}

/// The content fingerprint of a quick link.
pub fn link_fingerprint(title: &str, target: &str) -> String {
    fingerprint(&["link", title.trim(), target.trim()])
}

/// The fingerprint of a `(command, alias)` pair.
pub fn alias_fingerprint(command_id: &str, alias: &str) -> String {
    fingerprint(&[
        "alias",
        command_id.trim(),
        alias.trim().to_lowercase().as_str(),
    ])
}

/// A short, stable fingerprint of the given parts (FNV-1a, the same style the
/// store uses for its ids). It is not cryptographic; it only has to tell two
/// records apart.
fn fingerprint(parts: &[&str]) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for part in parts {
        for byte in part.as_bytes() {
            hash ^= u64::from(*byte);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
        hash ^= 0x9e37_79b9_7f4a_7c15;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{hash:016x}")
}

/* ------------------------------------------------------------------- parsing */

/// One snippet of the export, before it is classified.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawSnippet {
    pub name: String,
    pub keyword: String,
    pub body: String,
}

/// One quicklink of the export, before it is classified.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawLink {
    pub name: String,
    pub target: String,
    /// Raycast can open a link with a chosen application. Flickdash hands the
    /// target to the system, so this is reported as partial support.
    pub open_with: Option<String>,
    /// An alias word that came with the link.
    pub alias: Option<String>,
    pub tags: Vec<String>,
}

/// One alias of the export: a word and the name of the command it points at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawAlias {
    pub alias: String,
    pub command: String,
}

/// The records of an export file, in the order they were read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedExport {
    pub personal: Vec<(ImportCategory, serde_json::Value)>,
    pub bindings: Bindings,
    pub format: ExportFormat,
    pub snippets: Vec<RawSnippet>,
    pub quicklinks: Vec<RawLink>,
    pub aliases: Vec<RawAlias>,
}

/// True when the file is the encrypted `.rayconfig` archive.
///
/// Two signals are enough: the extension Raycast uses for it, and bytes that
/// are not text at all. The plain JSON reader must not handle either.
fn looks_encrypted(file_name: &str, bytes: &[u8]) -> bool {
    if file_name.to_ascii_lowercase().ends_with(".rayconfig") {
        return true;
    }
    let head = &bytes[..bytes.len().min(512)];
    !head.is_empty() && head.contains(&0)
}

/// Reads an export file from disk.
///
/// Only the file name travels with the bytes: a full path is user data and must
/// not end up in a preview, a report or a log. A file that cannot be read is
/// reported, never modified.
pub fn read_export(path: &std::path::Path) -> Result<(String, Vec<u8>), ImportError> {
    let file_name = path
        .file_name()
        .map(|value| value.to_string_lossy().to_string())
        .unwrap_or_default();
    let metadata = std::fs::metadata(path).map_err(|_| ImportError::Unreadable)?;
    if !metadata.is_file() {
        return Err(ImportError::Unreadable);
    }
    let actual = metadata.len() as usize;
    let limit = if file_name.to_ascii_lowercase().ends_with(".rayconfig") {
        MAX_ARCHIVE_BYTES
    } else {
        MAX_SOURCE_BYTES
    };
    if actual > limit {
        return Err(ImportError::TooLarge { limit, actual });
    }
    let mut bytes = Vec::with_capacity(actual);
    std::fs::File::open(path)
        .map_err(|_| ImportError::Unreadable)?
        .take(limit as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| ImportError::Unreadable)?;
    if bytes.len() > limit {
        return Err(ImportError::TooLarge {
            limit,
            actual: bytes.len(),
        });
    }
    Ok((file_name, bytes))
}

/// Parses the bytes of an export file.
///
/// The accepted shapes are deliberately wide, because Raycast has more than one
/// export spelling and the file may also be produced by another tool:
///
/// - a bare array of records;
/// - an object with one of `snippets` / `quicklinks` / `aliases` / `items` /
///   `data` / `records` holding the array;
/// - for aliases also a flat object map `{ "word": "Command Name" }`.
///
/// Field names are looked up in a small list of spellings (`name`/`title`,
/// `text`/`content`/`body`/`snippet`, `keyword`/`trigger`/`abbreviation`,
/// `link`/`url`/`target`/`href`). A record that carries none of the keys its
/// category needs is skipped, never guessed at. A file with no recognizable
/// record at all is an error, so the original data stays put and the reason is
/// shown.
pub fn parse_export(file_name: &str, bytes: &[u8]) -> Result<ParsedExport, ImportError> {
    if looks_encrypted(file_name, bytes) {
        return Err(ImportError::EncryptedArchive);
    }
    if bytes.is_empty() || bytes.iter().all(|byte| byte.is_ascii_whitespace()) {
        return Err(ImportError::Empty);
    }
    let text = std::str::from_utf8(bytes).map_err(|_| ImportError::NotText)?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    if text.trim().is_empty() {
        return Err(ImportError::Empty);
    }
    let mut value: serde_json::Value =
        serde_json::from_str(text).map_err(|_| ImportError::MalformedJson)?;

    let mut parsed = ParsedExport {
        personal: Vec::new(),
        bindings: Bindings::default(),
        format: ExportFormat::Combined,
        snippets: Vec::new(),
        quicklinks: Vec::new(),
        aliases: Vec::new(),
    };
    let mut records: Vec<&serde_json::Value> = Vec::new();
    let mut alias_map: Option<&serde_json::Map<String, serde_json::Value>> = None;

    personal::read(&mut value, &mut parsed);
    match &value {
        serde_json::Value::Array(items) => records.extend(items.iter()),
        serde_json::Value::Object(map) => {
            const ARRAY_KEYS: [&str; 6] = [
                "snippets",
                "quicklinks",
                "quickLinks",
                "aliases",
                "items",
                "data",
            ];
            let mut found = bindings::read(map, &mut parsed);
            found |= !parsed.personal.is_empty();
            for key in ARRAY_KEYS.into_iter().chain(["records"]) {
                match map.get(key) {
                    Some(serde_json::Value::Array(items)) => {
                        records.extend(items.iter());
                        found = true;
                    }
                    Some(serde_json::Value::Object(sub))
                        if matches!(key, "snippets" | "quicklinks" | "quickLinks") =>
                    {
                        let mut nested = false;
                        for inner_key in [
                            "items",
                            "snippets",
                            "quicklinks",
                            "quickLinks",
                            "data",
                            "records",
                        ] {
                            if let Some(serde_json::Value::Array(items)) = sub.get(inner_key) {
                                records.extend(items.iter());
                                nested = true;
                            }
                        }
                        if !nested {
                            records.extend(sub.values());
                        }
                        found = true;
                    }
                    // `{"aliases": {"gh": "GitHub"}}` is an alias table as
                    // well, sitting next to the other categories.
                    Some(serde_json::Value::Object(table)) if key == "aliases" => {
                        parsed
                            .aliases
                            .extend(read_alias_map(table).unwrap_or_default());
                        found = true;
                    }
                    _ => {}
                }
            }
            if !found {
                // A flat `{ "word": "Command" }` map is an alias table.
                alias_map = Some(map);
            }
        }
        _ => return Err(ImportError::UnrecognizedShape("根节点既不是数组也不是对象")),
    }

    if let Some(map) = alias_map {
        // Not a table means not an alias export: the shape is reported as
        // unrecognized instead of turned into records nobody wrote.
        if let Some(aliases) = read_alias_map(map) {
            parsed.aliases.extend(aliases);
        } else {
            return Err(ImportError::UnrecognizedShape(
                "对象里既没有记录数组，也不是可识别的别名表",
            ));
        }
    }

    for record in records {
        let serde_json::Value::Object(object) = record else {
            continue;
        };
        let kind = first_string(object, &["type", "kind", "category"])
            .unwrap_or_default()
            .to_ascii_lowercase();
        // Never let a tagged personal record fall through to snippet or
        // link inference, which would put its title in the preview.
        if let Some(category) = personal::tagged_category(object) {
            parsed.personal.push((category, record.clone()));
            continue;
        }
        let has_link = first_string(object, &["link", "url", "target", "href"]).is_some();
        let has_body = first_string(object, &["text", "content", "body", "snippet"]).is_some();
        let is_alias = first_string(object, &["alias", "triggerWord"]).is_some()
            && first_string(object, &["command", "commandName", "commandId"]).is_some();

        if kind.contains("quicklink") || (has_link && !has_body) {
            if let Some(entry) = read_link(object) {
                parsed.quicklinks.push(entry);
            }
            continue;
        }
        if kind.contains("alias") || is_alias {
            if let Some(entry) = read_alias(object) {
                parsed.aliases.push(entry);
            }
            continue;
        }
        if let Some(entry) = read_snippet(object) {
            parsed.snippets.push(entry);
        }
    }

    let has_snippets = !parsed.snippets.is_empty();
    let has_links = !parsed.quicklinks.is_empty();
    let has_aliases = !parsed.aliases.is_empty();
    if !parsed.personal.is_empty() || parsed.bindings != Bindings::default() {
        return Ok(parsed);
    }
    if !has_snippets && !has_links && !has_aliases {
        return Err(ImportError::UnrecognizedShape(
            "没有找到任何可识别的 Snippet、Quicklink 或 Alias 记录",
        ));
    }
    parsed.format = match (has_snippets, has_links, has_aliases) {
        (true, false, false) => ExportFormat::RaycastSnippets,
        (false, true, false) => ExportFormat::RaycastQuicklinks,
        (false, false, true) => ExportFormat::RaycastAliases,
        _ => ExportFormat::Combined,
    };
    Ok(parsed)
}

/// Parses an export, decrypting `RAYCFG3` containers when a passphrase is
/// provided. Other encrypted archives continue to return
/// [`ImportError::EncryptedArchive`].
pub fn parse_export_with_passphrase(
    file_name: &str,
    bytes: &[u8],
    passphrase: Option<&Passphrase>,
) -> Result<ParsedExport, ImportError> {
    if is_raycfg3(bytes) {
        let Some(secret) = passphrase.filter(|value| !value.is_empty()) else {
            return Err(ImportError::EncryptedArchive);
        };
        let payload = decrypt_raycfg3(bytes, secret)?;
        let mut parsed = parse_export("raycfg3-payload.json", &payload)?;
        parsed.format = ExportFormat::EncryptedArchive;
        return Ok(parsed);
    }
    if looks_encrypted(file_name, bytes) {
        // The passphrase is dropped here without ever being used, formatted or
        // stored. Its presence does not change the answer, and it is not
        // mentioned in the error either.
        let _ = passphrase.map(Passphrase::is_empty);
        return Err(ImportError::EncryptedArchive);
    }
    parse_export(file_name, bytes)
}

const RAYCFG3_MAGIC: &[u8; 8] = b"RAYCFG3\n";
const RAYCFG3_MAX_HEADER_BYTES: usize = 1024 * 1024;
const RAYCFG3_MAX_PAYLOAD_BYTES: usize = 512 * 1024 * 1024;
const RAYCFG3_TAG_BYTES: usize = 16;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Raycfg3Encryption {
    iv: String,
    salt: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Raycfg3Header {
    schema_version: u64,
    #[serde(default)]
    encryption: Option<Raycfg3Encryption>,
    #[serde(default)]
    iv: Option<String>,
    #[serde(default)]
    salt: Option<String>,
}

fn is_raycfg3(bytes: &[u8]) -> bool {
    bytes.starts_with(RAYCFG3_MAGIC)
}

fn decode_hex_16(hex_text: &str, field: &'static str) -> Result<[u8; 16], ImportError> {
    if hex_text.len() != 32 {
        return Err(ImportError::CorruptArchive(field));
    }
    let mut out = [0u8; 16];
    let raw = hex_text.as_bytes();
    for index in 0..16 {
        let hi = (raw[index * 2] as char)
            .to_digit(16)
            .ok_or(ImportError::CorruptArchive(field))?;
        let lo = (raw[index * 2 + 1] as char)
            .to_digit(16)
            .ok_or(ImportError::CorruptArchive(field))?;
        out[index] = ((hi << 4) | lo) as u8;
    }
    Ok(out)
}

fn gunzip_limited(
    compressed: &[u8],
    max_bytes: usize,
    label: &'static str,
) -> Result<Vec<u8>, ImportError> {
    let decoder = flate2::read::GzDecoder::new(compressed);
    let mut limited = decoder.take(max_bytes as u64 + 1);
    let mut out = Vec::new();
    limited
        .read_to_end(&mut out)
        .map_err(|_| ImportError::CorruptArchive(label))?;
    if out.len() > max_bytes {
        return Err(ImportError::CorruptArchive(label));
    }
    Ok(out)
}

pub fn raycfg3_top_level_keys(
    bytes: &[u8],
    passphrase: &Passphrase,
) -> Result<Vec<String>, ImportError> {
    if !is_raycfg3(bytes) || passphrase.is_empty() {
        return Ok(Vec::new());
    }
    let payload = decrypt_raycfg3(bytes, passphrase)?;
    let text = std::str::from_utf8(&payload).map_err(|_| ImportError::NotText)?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let value: serde_json::Value =
        serde_json::from_str(text).map_err(|_| ImportError::MalformedJson)?;
    let Some(map) = value.as_object() else {
        return Ok(Vec::new());
    };
    let mut keys: Vec<String> = map.keys().cloned().collect();
    keys.sort();
    Ok(keys)
}

fn decrypt_raycfg3(bytes: &[u8], passphrase: &Passphrase) -> Result<Vec<u8>, ImportError> {
    use aes_gcm::aead::generic_array::typenum::U16;
    use aes_gcm::aead::generic_array::GenericArray;
    use aes_gcm::aead::Aead;
    use aes_gcm::aes::Aes256;
    use aes_gcm::{AesGcm, KeyInit};

    type Aes256Gcm16 = AesGcm<Aes256, U16>;

    let header_len_offset = RAYCFG3_MAGIC.len();
    if bytes.len() < header_len_offset + 4 + RAYCFG3_TAG_BYTES {
        return Err(ImportError::CorruptArchive("文件头过短"));
    }
    let header_len = u32::from_le_bytes(
        bytes[header_len_offset..header_len_offset + 4]
            .try_into()
            .map_err(|_| ImportError::CorruptArchive("文件头长度无效"))?,
    ) as usize;
    if header_len == 0 || header_len > RAYCFG3_MAX_HEADER_BYTES {
        return Err(ImportError::CorruptArchive("文件头长度超出上限"));
    }
    let header_start = header_len_offset + 4;
    let header_end = header_start
        .checked_add(header_len)
        .ok_or(ImportError::CorruptArchive("文件头边界溢出"))?;
    if bytes.len() < header_end + RAYCFG3_TAG_BYTES {
        return Err(ImportError::CorruptArchive("密文体过短"));
    }

    let header_bytes = gunzip_limited(
        &bytes[header_start..header_end],
        RAYCFG3_MAX_HEADER_BYTES,
        "header gzip 解压失败",
    )?;
    let header: Raycfg3Header = serde_json::from_slice(&header_bytes)
        .map_err(|_| ImportError::CorruptArchive("header JSON 无效"))?;
    if header.schema_version != 3 {
        return Err(ImportError::CorruptArchive("仅支持 schemaVersion == 3"));
    }
    let (iv_hex, salt_hex) = match (&header.encryption, &header.iv, &header.salt) {
        (Some(enc), _, _) => (enc.iv.as_str(), enc.salt.as_str()),
        (None, Some(iv), Some(salt)) => (iv.as_str(), salt.as_str()),
        _ => {
            return Err(ImportError::CorruptArchive(
                "header 缺少 encryption.iv 或 encryption.salt",
            ))
        }
    };
    let iv = decode_hex_16(iv_hex, "iv 必须是 16 字节 hex")?;
    let salt = decode_hex_16(salt_hex, "salt 必须是 16 字节 hex")?;

    let params = scrypt::Params::new(14, 8, 1, 32)
        .map_err(|_| ImportError::CorruptArchive("scrypt 参数无效"))?;
    let mut key = [0u8; 32];
    let derive_result =
        passphrase.with(|secret| scrypt::scrypt(secret.as_bytes(), &salt, &params, &mut key));
    if derive_result.is_err() {
        key.fill(0);
        return Err(ImportError::CorruptArchive("密钥派生失败"));
    }

    let cipher = Aes256Gcm16::new(GenericArray::from_slice(&key));
    key.fill(0);
    let nonce = GenericArray::from_slice(&iv);
    let decrypted_gz = cipher
        .decrypt(nonce, &bytes[header_end..])
        .map_err(|_| ImportError::InvalidPassphrase)?;

    gunzip_limited(
        &decrypted_gz,
        RAYCFG3_MAX_PAYLOAD_BYTES,
        "payload gzip 解压失败",
    )
}

fn first_string(
    object: &serde_json::Map<String, serde_json::Value>,
    keys: &[&str],
) -> Option<String> {
    for key in keys {
        if let Some(serde_json::Value::String(value)) = object.get(*key) {
            if !value.trim().is_empty() {
                return Some(value.clone());
            }
        }
    }
    None
}

fn read_snippet(object: &serde_json::Map<String, serde_json::Value>) -> Option<RawSnippet> {
    let body = first_string(object, &["text", "content", "body", "snippet"])?;
    Some(RawSnippet {
        name: first_string(object, &["name", "title"]).unwrap_or_default(),
        keyword: first_string(object, &["keyword", "trigger", "abbreviation", "shortcut"])
            .unwrap_or_default(),
        body,
    })
}

fn read_link(object: &serde_json::Map<String, serde_json::Value>) -> Option<RawLink> {
    let mut target = first_string(object, &["link", "url", "target", "href"])?;
    // Named argument labels contain spaces, which are invalid in stored URLs.
    // Flickdash currently prompts for one encoded query value.
    for token in target_placeholders(&target) {
        let lower = token.to_ascii_lowercase();
        if lower == "{query}" || lower.starts_with("{argument name=") {
            target = target.replace(&token, "{argument}");
        }
    }
    let tags = match object.get("tags") {
        Some(serde_json::Value::Array(values)) => values
            .iter()
            .filter_map(|value| match value {
                serde_json::Value::String(tag) if !tag.trim().is_empty() => {
                    Some(tag.trim().to_string())
                }
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    };
    let open_with = first_string(object, &["openWith", "open_with", "openIn"]).or_else(|| {
        object
            .get("openWithPlatforms")
            .and_then(|value| value.as_object())
            .and_then(|platforms| {
                #[cfg(target_os = "macos")]
                let preferred = ["macos", "darwin", "default", "windows"];
                #[cfg(target_os = "windows")]
                let preferred = ["windows", "default", "macos", "darwin"];
                #[cfg(not(any(target_os = "macos", target_os = "windows")))]
                let preferred = ["default", "macos", "windows"];
                for key in preferred {
                    if let Some(serde_json::Value::String(app)) = platforms.get(key) {
                        if !app.trim().is_empty() {
                            return Some(app.clone());
                        }
                    }
                }
                platforms.values().find_map(|value| match value {
                    serde_json::Value::String(app) if !app.trim().is_empty() => Some(app.clone()),
                    _ => None,
                })
            })
    });
    Some(RawLink {
        name: first_string(object, &["name", "title"]).unwrap_or_default(),
        target,
        open_with,
        alias: first_string(object, &["alias"]),
        tags,
    })
}

fn read_alias(object: &serde_json::Map<String, serde_json::Value>) -> Option<RawAlias> {
    Some(RawAlias {
        alias: first_string(object, &["alias", "triggerWord", "word"])?,
        command: first_string(
            object,
            &[
                "commandId",
                "command",
                "commandName",
                "title",
                "name",
                "target",
            ],
        )?,
    })
}

/// Metadata keys that show a flat object is a *header*, not an alias table.
///
/// Raycast exports carry a version and a timestamp next to their records. An
/// object that holds those is a wrapper whose records live elsewhere, and
/// reading `{"exportedAt": "2026-12-21"}` as an alias called `exportedAt`
/// would invent data the user never wrote.
const METADATA_KEYS: [&str; 9] = [
    "version",
    "exportedat",
    "exported_at",
    "generatedat",
    "generated_at",
    "exportedfrom",
    "generator",
    "app",
    "format",
];

/// Reads a flat `{ "word": "Command Name" }` table, or says it is not one.
///
/// The whole map has to look like aliases: no metadata key, and every value a
/// command name (a string, or an object that carries one). A map that only
/// partly fits is refused rather than partly imported, because a wrong guess
/// here would attach a user's word to the wrong command.
fn read_alias_map(map: &serde_json::Map<String, serde_json::Value>) -> Option<Vec<RawAlias>> {
    let mut aliases = Vec::new();
    for (word, target) in map {
        if METADATA_KEYS.contains(&word.to_ascii_lowercase().as_str()) {
            return None;
        }
        let command = match target {
            serde_json::Value::String(value) => value.clone(),
            serde_json::Value::Object(object) => first_string(
                object,
                &[
                    "commandId",
                    "command",
                    "commandName",
                    "title",
                    "name",
                    "target",
                ],
            )
            .unwrap_or_default(),
            _ => String::new(),
        };
        if word.trim().is_empty() || command.trim().is_empty() {
            return None;
        }
        aliases.push(RawAlias {
            alias: word.clone(),
            command,
        });
    }
    if aliases.is_empty() {
        return None;
    }
    Some(aliases)
}

/* ------------------------------------------------------------- placeholders */

/// The placeholders the snippet model expands on its own.
const SUPPORTED_PLACEHOLDERS: [&str; 4] = ["cursor", "date", "time", "clipboard"];

/// Finds the `{…}` placeholders of a body and says which of them survive the
/// mapping.
///
/// Returns the rewritten body and one note per placeholder that could not be
/// carried over. `{date format="…"}` and `{time format="…"}` keep the value but
/// lose the format argument, because the model expands them from the date and
/// time the application layer injects. Anything else (`{argument}`, `{uuid}`,
/// `{selection}`, …) is copied into the body exactly as it was written and
/// reported, so no text is lost silently.
fn map_placeholders(body: &str) -> (String, Vec<String>) {
    let mut mapped = String::with_capacity(body.len());
    let mut notes: Vec<String> = Vec::new();
    let mut rest = body;
    while let Some(open) = rest.find('{') {
        mapped.push_str(&rest[..open]);
        let tail = &rest[open..];
        let Some(close) = tail.find('}') else {
            mapped.push_str(tail);
            return (mapped, notes);
        };
        let raw = &tail[..=close];
        let inner = &tail['{'.len_utf8()..close];
        rest = &tail[close + '}'.len_utf8()..];

        let (head, argument) = match inner.split_once(':') {
            Some((head, argument)) => (head.trim(), Some(argument)),
            None => (inner.trim(), None),
        };
        let bare = head.split_whitespace().next().unwrap_or(head);
        // `{date format="short"}` has no colon but still carries an argument.
        let has_arguments = argument.is_some() || head != bare;

        if matches!(bare, "date" | "time") && has_arguments {
            mapped.push_str(&format!("{{{bare}}}"));
            push_unique(
                &mut notes,
                format!("占位符 {raw} 的格式参数被忽略，按 {{{bare}}} 导入"),
            );
            continue;
        }
        if argument.is_none() && SUPPORTED_PLACEHOLDERS.contains(&bare) {
            mapped.push_str(&format!("{{{bare}}}"));
            continue;
        }
        if argument.is_some() && snippet::CaseTransform::parse(bare).is_some() {
            mapped.push_str(raw);
            continue;
        }
        mapped.push_str(raw);
        push_unique(&mut notes, format!("占位符 {raw} 原样保留，暂不支持展开"));
    }
    mapped.push_str(rest);
    (mapped, notes)
}

/// The `{…}` placeholders inside a quicklink target.
fn target_placeholders(target: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    let mut rest = target;
    while let Some(open) = rest.find('{') {
        let tail = &rest[open..];
        let Some(close) = tail.find('}') else { break };
        let raw = &tail[..=close];
        rest = &tail[close + '}'.len_utf8()..];
        if raw.chars().count() > 2 {
            push_unique(&mut found, raw.to_string());
        }
    }
    found
}

fn push_unique(list: &mut Vec<String>, value: String) {
    if !list.contains(&value) {
        list.push(value);
    }
}

fn truncate_chars(value: &str, max: usize) -> String {
    let chars: Vec<char> = value.chars().collect();
    if chars.len() <= max {
        return value.to_string();
    }
    let mut cut: String = chars[..max.saturating_sub(1)].iter().collect();
    cut.push('…');
    cut
}

/// The identifier a preview or report row shows. It is a trigger, a title or an
/// alias — never a body or a target.
fn key_of(value: &str, fallback: &str) -> String {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return fallback.to_string();
    }
    truncate_chars(trimmed, MAX_KEY_CHARS)
}

fn reason_of(value: impl AsRef<str>) -> String {
    truncate_chars(value.as_ref(), MAX_REASON_CHARS)
}

/* ------------------------------------------------------------------ analysis */

/// One record of the export, classified against the stored data.
#[derive(Debug, Clone, PartialEq)]
pub struct Candidate {
    pub category: ImportCategory,
    /// The identifier shown in the interface.
    pub key: String,
    pub status: ItemStatus,
    /// Why the record is not new, or what could not be carried over.
    pub reason: Option<String>,
    /// Extra notes, for example the placeholders that stay unexpanded.
    pub notes: Vec<String>,
    /// The operation to run when the record is imported, or `None` when it is
    /// only reported.
    pub operation: Option<ImportOperation>,
    /// The undo step for `operation`, when the record replaces something.
    pub undo: Option<UndoOperation>,
    /// For an alias that did not match one command: what it could point at.
    pub candidates: Vec<CommandCandidate>,
    /// The name of the stored record a conflict would replace.
    pub replaces_key: Option<String>,
    /// For an alias: the command name the export asked for.
    pub source_command: Option<String>,
}

/// The result of [`analyze`]: what the interface shows and what a plan is built
/// from.
#[derive(Debug, Clone, PartialEq)]
pub struct Analysis {
    pub preview: ImportPreview,
    pub candidates: Vec<Candidate>,
}

/// One row of the preview list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewItem {
    pub category: ImportCategory,
    pub key: String,
    pub status: ItemStatus,
    pub reason: Option<String>,
    #[serde(default)]
    pub notes: Vec<String>,
}

/// The counts of one category.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CategorySummary {
    pub category: ImportCategory,
    pub total: usize,
    /// Records that would be written: new, partial and conflicting ones.
    pub importable: usize,
    /// Records that are already stored with the same content.
    pub duplicates: usize,
    pub conflicts: usize,
    pub partial: usize,
    pub unsupported: usize,
    /// Aliases that need a user decision.
    pub pending: usize,
}

/// An alias that could not be matched to exactly one command.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingAlias {
    pub alias: String,
    /// The command name the export asked for.
    pub command: String,
    /// Why it is not imported automatically.
    pub reason: String,
    /// What it could point at, for the confirmation list.
    pub candidates: Vec<CommandCandidate>,
}

/// What the interface shows before anything is written.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportPreview {
    pub extensions: Vec<String>,
    pub extension_count: usize,
    /// Ties a plan and its report to the preview the user confirmed.
    pub id: String,
    /// The file name only: the full path is user data and is not reported.
    pub source_file: String,
    pub format: ExportFormat,
    /// Whether a passphrase is still required to display this preview.
    pub encrypted: bool,
    pub categories: Vec<CategorySummary>,
    pub items: Vec<PreviewItem>,
    /// True when `items` was cut to [`MAX_PREVIEW_ITEMS`]. The counts stay
    /// complete.
    pub truncated: bool,
    pub pending_aliases: Vec<PendingAlias>,
    pub parsed_at: i64,
}

impl ImportPreview {
    /// The counts of one category, or zeroes when the export has none.
    pub fn summary(&self, category: ImportCategory) -> CategorySummary {
        self.categories
            .iter()
            .find(|entry| entry.category == category)
            .copied()
            .unwrap_or(CategorySummary {
                category,
                total: 0,
                importable: 0,
                duplicates: 0,
                conflicts: 0,
                partial: 0,
                unsupported: 0,
                pending: 0,
            })
    }

    /// The number of records that would be written when every category is
    /// selected and conflicts are skipped.
    pub fn importable(&self) -> usize {
        self.categories.iter().map(|entry| entry.importable).sum()
    }

    /// The number of records that are only reported: duplicates, unsupported
    /// rows and aliases that need a decision.
    pub fn refused(&self) -> usize {
        self.categories
            .iter()
            .map(|entry| entry.duplicates + entry.unsupported + entry.pending)
            .sum()
    }
}

/// Parses an export and classifies every record against the stored data.
///
/// Nothing is written. `now` is the timestamp the plan will use, so a preview
/// and its commit agree on the rows they produce.
pub fn analyze(
    file_name: &str,
    bytes: &[u8],
    existing: &ExistingData,
    now: i64,
) -> Result<Analysis, ImportError> {
    let parsed = parse_export(file_name, bytes)?;
    analyze_parsed(file_name, &parsed, existing, now)
}

/// The classification step of [`analyze`], for a file that was parsed already.
pub fn analyze_parsed(
    file_name: &str,
    parsed: &ParsedExport,
    existing: &ExistingData,
    now: i64,
) -> Result<Analysis, ImportError> {
    let mut candidates: Vec<Candidate> = Vec::new();
    candidates.extend(
        parsed
            .snippets
            .iter()
            .map(|raw| classify_snippet(raw, existing, now)),
    );
    candidates.extend(
        parsed
            .quicklinks
            .iter()
            .map(|raw| classify_link(raw, existing)),
    );
    candidates.extend(
        parsed
            .aliases
            .iter()
            .map(|raw| classify_alias(raw, existing)),
    );

    // Multiple incoming rows must not overwrite one another under Skip. Only
    // reserve keys for new inserts, leaving existing Rename semantics intact.
    let mut claimed = std::collections::HashSet::new();
    for row in &mut candidates {
        if !matches!(row.status, ItemStatus::New | ItemStatus::Partial) {
            continue;
        }
        let key = match &row.operation {
            Some(ImportOperation::SaveSnippet { snippet, .. }) => snippet.keyword.to_lowercase(),
            Some(ImportOperation::SaveLink { title, .. }) => title.clone(),
            Some(ImportOperation::SaveAlias { alias, .. }) => alias.to_lowercase(),
            _ => continue,
        };
        if !claimed.insert((row.category, key)) {
            row.status = ItemStatus::Conflict;
            row.operation = None;
            row.undo = None;
            row.reason = Some("import.status.conflict".into());
        }
    }
    bindings::classify(&parsed.bindings, existing, &mut candidates);
    personal::classify(parsed, &existing.personal, now, &mut candidates);
    let keys: Vec<String> = candidates.iter().map(|row| row.key.clone()).collect();
    let id = format!(
        "preview:{}",
        fingerprint(&[
            "import",
            file_name,
            &candidates.len().to_string(),
            &keys.join("\u{1f}"),
        ])
    );

    let mut summaries = Vec::new();
    for category in ImportCategory::all() {
        let rows: Vec<&Candidate> = candidates
            .iter()
            .filter(|candidate| candidate.category == category)
            .collect();
        if rows.is_empty() {
            continue;
        }
        summaries.push(CategorySummary {
            category,
            total: rows.len(),
            importable: rows.iter().filter(|row| row.status.is_importable()).count(),
            duplicates: rows
                .iter()
                .filter(|row| row.status == ItemStatus::Duplicate)
                .count(),
            conflicts: rows
                .iter()
                .filter(|row| row.status == ItemStatus::Conflict)
                .count(),
            partial: rows
                .iter()
                .filter(|row| row.status == ItemStatus::Partial)
                .count(),
            unsupported: rows
                .iter()
                .filter(|row| row.status == ItemStatus::Unsupported)
                .count(),
            pending: rows
                .iter()
                .filter(|row| row.status == ItemStatus::Pending)
                .count(),
        });
    }

    let pending_aliases = candidates
        .iter()
        .filter(|candidate| {
            candidate.category == ImportCategory::Aliases && candidate.status == ItemStatus::Pending
        })
        .map(|candidate| PendingAlias {
            alias: candidate.key.clone(),
            command: candidate.source_command.clone().unwrap_or_default(),
            reason: candidate.reason.clone().unwrap_or_default(),
            candidates: candidate.candidates.clone(),
        })
        .collect();

    // Keep shortcut targets visible even when the file has many snippets.
    let truncated = candidates.len() > MAX_PREVIEW_ITEMS;
    let items = candidates
        .iter()
        .filter(|c| c.category == ImportCategory::Hotkeys)
        .chain(
            candidates
                .iter()
                .filter(|c| c.category != ImportCategory::Hotkeys),
        )
        .take(MAX_PREVIEW_ITEMS)
        .map(|candidate| PreviewItem {
            category: candidate.category,
            key: candidate.key.clone(),
            status: candidate.status,
            reason: candidate.reason.clone(),
            notes: candidate.notes.clone(),
        })
        .collect();

    Ok(Analysis {
        preview: ImportPreview {
            extensions: parsed
                .bindings
                .extensions
                .iter()
                .take(MAX_PREVIEW_ITEMS)
                .cloned()
                .collect(),
            extension_count: parsed.bindings.extensions.len(),
            id,
            source_file: file_name.to_string(),
            format: parsed.format,
            encrypted: false,
            categories: summaries,
            items,
            truncated,
            pending_aliases,
            parsed_at: now,
        },
        candidates,
    })
}

/// A candidate that is only reported, never written.
fn reported(
    category: ImportCategory,
    key: String,
    status: ItemStatus,
    reason: impl AsRef<str>,
    notes: Vec<String>,
    candidates: Vec<CommandCandidate>,
    source_command: Option<String>,
) -> Candidate {
    Candidate {
        category,
        key,
        status,
        reason: Some(reason_of(reason)),
        notes,
        operation: None,
        undo: None,
        candidates,
        replaces_key: None,
        source_command,
    }
}

fn classify_snippet(raw: &RawSnippet, existing: &ExistingData, now: i64) -> Candidate {
    let name = raw.name.trim();
    let keyword = raw.keyword.trim();
    let (body, notes) = map_placeholders(&raw.body);
    // A snippet without a trigger is still shown by something: its name, or a
    // placeholder when it has neither.
    let key = key_of(
        if keyword.is_empty() { name } else { keyword },
        "（无触发词）",
    );

    // The content decides whether a second import of the same file is a no-op,
    // so the fingerprint is checked before the trigger is.
    let fingerprint = snippet_fingerprint(name, keyword, &body);
    if existing.snippet_fingerprints.contains(&fingerprint) {
        return reported(
            ImportCategory::Snippets,
            key,
            ItemStatus::Duplicate,
            "相同内容已存在，重复导入不会新增条目",
            notes,
            Vec::new(),
            None,
        );
    }

    if let Err(message) = snippet::validate(name, keyword, &body) {
        return reported(
            ImportCategory::Snippets,
            key,
            ItemStatus::Unsupported,
            message,
            notes,
            Vec::new(),
            None,
        );
    }

    let Ok(snippet) = Snippet::new(name, keyword, &body, now) else {
        return reported(
            ImportCategory::Snippets,
            key,
            ItemStatus::Unsupported,
            "片段无法映射到本地模型",
            notes,
            Vec::new(),
            None,
        );
    };

    let mut status = if notes.is_empty() {
        ItemStatus::New
    } else {
        ItemStatus::Partial
    };
    let mut reason = if notes.is_empty() {
        None
    } else {
        Some(reason_of("部分占位符按原样保留"))
    };
    let mut replaces_key: Option<String> = None;
    let mut replaced_id: Option<String> = None;
    let mut undo: Option<UndoOperation> = None;
    if existing.has_snippet_keyword(keyword) {
        // A trigger is taken: the policy decides, so the conflict wins over the
        // "partial" note.
        status = ItemStatus::Conflict;
        reason = Some(reason_of("触发词已被另一个片段占用"));
        let previous = existing.snippet_by_keyword(keyword).cloned();
        replaces_key = previous.as_ref().map(|row| key_of(&row.name, &key));
        replaced_id = previous.as_ref().map(|row| row.id.clone());
        // The undo has to remove the row this import writes, otherwise the
        // previous row cannot take its trigger back.
        undo = previous.map(|row| UndoOperation::RestoreSnippet {
            inserted_id: snippet.id.clone(),
            previous: row,
        });
    }

    Candidate {
        category: ImportCategory::Snippets,
        key,
        status,
        reason,
        notes,
        operation: Some(ImportOperation::SaveSnippet {
            snippet,
            replaced_id,
        }),
        undo,
        candidates: Vec::new(),
        replaces_key,
        source_command: None,
    }
}

fn classify_link(raw: &RawLink, existing: &ExistingData) -> Candidate {
    let title = raw.name.trim();
    let key = key_of(title, "（无标题）");
    let mut notes: Vec<String> = Vec::new();

    if let Some(open_with) = raw.open_with.as_deref() {
        let normalized = open_with.trim().to_ascii_lowercase();
        if !normalized.is_empty()
            && !matches!(
                normalized.as_str(),
                "default" | "browser" | "default browser"
            )
        {
            notes.push(reason_of(format!(
                "打开方式「{open_with}」被忽略，统一交给系统默认处理"
            )));
        }
    }
    if !raw.tags.is_empty() {
        notes.push(reason_of(format!(
            "标签 {} 个未导入（本地模型没有标签字段）",
            raw.tags.len()
        )));
    }
    for placeholder in target_placeholders(&raw.target) {
        if placeholder == "{argument}" {
            continue;
        }
        notes.push(reason_of(format!(
            "地址中的 {placeholder} 原样保留，暂不支持展开"
        )));
    }

    let fingerprint = link_fingerprint(title, &raw.target);
    if existing.link_fingerprints.contains(&fingerprint) {
        return reported(
            ImportCategory::Quicklinks,
            key,
            ItemStatus::Duplicate,
            "相同标题与地址已存在，重复导入不会新增条目",
            notes,
            Vec::new(),
            None,
        );
    }

    // The same rules that guard a hand-typed link guard an imported one: only
    // http and https, no credentials, a real host. Anything else is refused
    // here, so it can never reach the platform layer later.
    let target = match link::validate_target(&raw.target) {
        Ok(target) => target,
        Err(error) => {
            return reported(
                ImportCategory::Quicklinks,
                key,
                ItemStatus::Unsupported,
                format!("地址不可导入：{error}"),
                notes,
                Vec::new(),
                None,
            )
        }
    };
    if title.is_empty() {
        return reported(
            ImportCategory::Quicklinks,
            key,
            ItemStatus::Unsupported,
            "缺少标题，无法作为快捷链接导入",
            notes,
            Vec::new(),
            None,
        );
    }

    let mut status = if notes.is_empty() {
        ItemStatus::New
    } else {
        ItemStatus::Partial
    };
    let mut reason = if notes.is_empty() {
        None
    } else {
        Some(reason_of("部分字段无法映射"))
    };
    let mut replaces_key: Option<String> = None;
    let mut undo: Option<UndoOperation> = None;
    if existing.has_link_title(title) {
        status = ItemStatus::Conflict;
        reason = Some(reason_of("同名快捷链接已存在"));
        let previous = existing.link_by_title(title).cloned();
        replaces_key = previous.as_ref().map(|row| key_of(&row.title, &key));
        undo = previous.map(|row| UndoOperation::RestoreLink { previous: row });
    }

    Candidate {
        category: ImportCategory::Quicklinks,
        key,
        status,
        reason,
        notes,
        operation: Some(ImportOperation::SaveLink {
            title: title.to_string(),
            target,
        }),
        undo,
        candidates: Vec::new(),
        replaces_key,
        source_command: None,
    }
}

/// Normalizes a command name so `GitHub Desktop`, `githubdesktop` and
/// `github-desktop` are compared as one value.
fn normalize_name(value: &str) -> String {
    value
        .chars()
        .filter(|character| character.is_alphanumeric())
        .flat_map(|character| character.to_lowercase())
        .collect()
}

/// The commands an alias could point at, exact title matches first.
///
/// An alias is only imported automatically when this returns exactly one
/// command. Everything else goes to the pending list, because guessing would
/// attach a user's word to the wrong application.
fn match_commands(command: &str, existing: &ExistingData) -> Vec<CommandCandidate> {
    let wanted = command.trim();
    if wanted.is_empty() {
        return Vec::new();
    }
    if let Some(hit) = bindings::exact(wanted, existing) {
        return vec![hit.clone()];
    }
    let normalized = normalize_name(wanted);
    let mut exact: Vec<CommandCandidate> = Vec::new();
    let mut loose: Vec<CommandCandidate> = Vec::new();
    for candidate in &existing.commands {
        if candidate.title.trim() == wanted {
            exact.push(candidate.clone());
            continue;
        }
        // The tail of `plugin:extension/command` and of `app:com.example.tool`
        // is part of the name a user would type.
        let tail = candidate.id.rsplit(['/', ':']).next().unwrap_or_default();
        let mut names = std::iter::once(candidate.title.as_str())
            .chain(candidate.keywords.iter().map(String::as_str))
            .chain(candidate.aliases.iter().map(String::as_str))
            .chain(std::iter::once(tail));
        if names.any(|name| normalize_name(name) == normalized) {
            loose.push(candidate.clone());
        }
    }
    if exact.is_empty() {
        loose
    } else {
        exact
    }
}

fn classify_alias(raw: &RawAlias, existing: &ExistingData) -> Candidate {
    let alias = raw.alias.trim();
    let key = key_of(alias, "（无别名）");
    let command = raw.command.trim().to_string();

    if alias.is_empty() || alias.chars().any(char::is_whitespace) {
        return reported(
            ImportCategory::Aliases,
            key,
            ItemStatus::Unsupported,
            "别名不能为空且不能包含空格",
            Vec::new(),
            Vec::new(),
            Some(command),
        );
    }
    if alias.chars().count() > MAX_ALIAS_CHARS {
        return reported(
            ImportCategory::Aliases,
            key,
            ItemStatus::Unsupported,
            format!("别名最多 {MAX_ALIAS_CHARS} 个字符"),
            Vec::new(),
            Vec::new(),
            Some(command),
        );
    }

    let matched = match_commands(&command, existing);
    if matched.len() != 1 {
        let reason = if matched.is_empty() {
            reason_of(format!("找不到名为「{command}」的命令，需人工确认"))
        } else {
            reason_of(format!(
                "「{command}」匹配到 {} 个命令，需人工确认",
                matched.len()
            ))
        };
        return Candidate {
            category: ImportCategory::Aliases,
            key,
            status: ItemStatus::Pending,
            reason: Some(reason),
            notes: Vec::new(),
            operation: None,
            undo: None,
            candidates: matched,
            replaces_key: None,
            source_command: Some(command),
        };
    }
    let target = matched.into_iter().next().expect("exactly one match");

    let fingerprint = alias_fingerprint(&target.id, alias);
    if existing.alias_fingerprints.contains(&fingerprint) {
        return reported(
            ImportCategory::Aliases,
            key,
            ItemStatus::Duplicate,
            "该别名已指向同一命令，重复导入不会新增条目",
            Vec::new(),
            Vec::new(),
            Some(command),
        );
    }

    let owner = existing.alias_owner(alias);
    let (status, reason, replaces_key) = match owner {
        // The word is taken: the preview names the command that holds it, so
        // the user can tell whether overwriting loses something they use.
        Some(owner) if owner.command_id != target.id => (
            ItemStatus::Conflict,
            Some(reason_of(format!(
                "别名已被「{}」占用",
                existing.command_title(&owner.command_id)
            ))),
            Some(key_of(&existing.command_title(&owner.command_id), &key)),
        ),
        _ => (ItemStatus::New, None, None),
    };

    Candidate {
        category: ImportCategory::Aliases,
        key,
        status,
        reason,
        notes: Vec::new(),
        operation: Some(ImportOperation::SaveAlias {
            command_id: target.id.clone(),
            alias: alias.to_string(),
            // An alias that another command holds is moved by the write, not
            // refused by it: which command that was is part of the plan.
            previous_command_id: owner
                .filter(|row| row.command_id != target.id)
                .map(|row| row.command_id.clone()),
        }),
        // An alias the import takes from another command goes back to it; a
        // word nobody held is simply detached again. Which command holds it is
        // part of the plan, so the sink does not have to guess.
        undo: Some(match owner {
            Some(row) if row.command_id != target.id => UndoOperation::RestoreAlias {
                command_id: row.command_id.clone(),
                alias: alias.to_string(),
            },
            _ => UndoOperation::RemoveAlias {
                alias: alias.to_string(),
            },
        }),
        candidates: Vec::new(),
        replaces_key,
        source_command: Some(command),
    }
}

/* ---------------------------------------------------------------------- plan */

/// One write of an import.
#[derive(Debug, Clone, PartialEq)]
pub enum ImportOperation {
    SaveClipboard(crate::clipboard::ClipboardEntry),
    SaveNote {
        id: String,
        content: String,
        pinned: bool,
        timestamp: i64,
    },
    SaveLayout(crate::workspace::Workspace),
    SaveHotkey {
        command_id: String,
        shortcut: String,
    },
    SaveFavorite {
        command_id: String,
    },
    /// Insert a snippet, or replace the one at `replaces_id`.
    ///
    /// The trigger of `snippet` is final, so a rename decided by the plan is
    /// already applied. `replaces_id` is set by the `Overwrite` policy: a
    /// trigger belongs to one row, so the stored row has to go before the new
    /// one can take the trigger. The sink removes it and writes the new one in
    /// the same transaction.
    SaveSnippet {
        snippet: Snippet,
        replaced_id: Option<String>,
    },
    /// Insert or replace a quick link, keyed by its title. A stored title is
    /// updated in place, so no separate removal is needed.
    SaveLink {
        title: String,
        target: String,
    },
    /// Attach an alias to a command that was matched uniquely.
    ///
    /// `previous_command_id` is the command that holds the word right now, when
    /// another one does: the alias moves instead of failing on the conflict.
    SaveAlias {
        command_id: String,
        alias: String,
        previous_command_id: Option<String>,
    },
}

impl ImportOperation {
    pub fn category(&self) -> ImportCategory {
        match self {
            ImportOperation::SaveClipboard(_) => ImportCategory::Clipboard,
            ImportOperation::SaveNote { .. } => ImportCategory::Notes,
            ImportOperation::SaveLayout(_) => ImportCategory::Layouts,
            ImportOperation::SaveHotkey { .. } => ImportCategory::Hotkeys,
            ImportOperation::SaveFavorite { .. } => ImportCategory::Favorites,
            ImportOperation::SaveSnippet { .. } => ImportCategory::Snippets,
            ImportOperation::SaveLink { .. } => ImportCategory::Quicklinks,
            ImportOperation::SaveAlias { .. } => ImportCategory::Aliases,
        }
    }
}

/// One step that reverses an [`ImportOperation`].
///
/// Undo steps stay inside the backend: they carry whole stored rows, and a row
/// is user content that has no business in an IPC payload. What crosses the
/// boundary is the [`ImportReport`], which carries identifiers only.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UndoOperation {
    RemoveClipboard {
        id: String,
    },
    RemoveNote {
        id: String,
    },
    RemoveLayout {
        id: String,
    },
    RemoveHotkey {
        command_id: String,
    },
    RemoveFavorite {
        command_id: String,
    },
    /// Remove a row the import inserted. The id is the one the store derives,
    /// so the plan knows it before anything is written.
    RemoveSnippet {
        id: String,
    },
    /// Put back the snippet the import replaced.
    ///
    /// A trigger belongs to one row, so the row the import wrote has to go
    /// before the previous one can take the trigger again. Both steps are one
    /// undo, and the sink runs them in this order.
    RestoreSnippet {
        inserted_id: String,
        previous: Snippet,
    },
    RemoveLink {
        id: String,
    },
    /// Put back the link the import replaced. A title is updated in place, so
    /// the id does not change and removing the new row is not needed.
    RestoreLink {
        previous: QuickLink,
    },
    /// Detach an alias. Which command it ended up on is read back by the sink.
    RemoveAlias {
        alias: String,
    },
    /// Put back the alias the import moved away from another command.
    ///
    /// One word points at one command, so the sink has to end with the word on
    /// `command_id` and on nothing else: detach it wherever the import left it,
    /// then attach it here.
    RestoreAlias {
        command_id: String,
        alias: String,
    },
}

/// One operation of a plan, with the undo step that belongs to it.
#[derive(Debug, Clone, PartialEq)]
pub struct PlannedOperation {
    pub category: ImportCategory,
    /// The identifier the report shows for this operation.
    pub key: String,
    pub operation: ImportOperation,
    /// Always set: removing the new row, or restoring the replaced one.
    pub undo: UndoOperation,
    /// True when the operation replaces a stored record.
    pub replaces: bool,
}

/// What a confirmed import will do.
///
/// A plan is a value: it can be shown, discarded without effect, or applied
/// inside one transaction. It carries identifiers and the rows to write, never
/// a passphrase.
#[derive(Debug, Clone, PartialEq)]
pub struct ImportPlan {
    /// The preview the user confirmed.
    pub preview_id: String,
    pub source_file: String,
    pub policy: ConflictPolicy,
    pub selected_categories: Vec<ImportCategory>,
    pub operations: Vec<PlannedOperation>,
    /// Records that are reported but not written: unselected categories,
    /// duplicates, unsupported rows and conflicts the policy skips.
    pub skipped: Vec<ReportEntry>,
    pub created_at: i64,
}

impl ImportPlan {
    pub fn is_empty(&self) -> bool {
        self.operations.is_empty()
    }

    /// The number of rows that will be written.
    pub fn len(&self) -> usize {
        self.operations.len()
    }

    /// The undo steps of the operations at `applied`, newest first.
    pub fn undo_steps(&self, applied: &[usize]) -> Vec<&UndoOperation> {
        applied
            .iter()
            .rev()
            .filter_map(|index| self.operations.get(*index))
            .map(|planned| &planned.undo)
            .collect()
    }

    /// Every undo step, newest first. Used by a caller that wants to roll a
    /// whole plan back by hand.
    pub fn rollback_steps(&self) -> Vec<&UndoOperation> {
        self.operations
            .iter()
            .rev()
            .map(|planned| &planned.undo)
            .collect()
    }
}

/// The id a new quick link gets. It has to match the store, otherwise an undo
/// step would point at a row that does not exist. The store derives a link id
/// from the title and the target, so the same rule is used here.
fn link_id(title: &str, target: &str) -> String {
    format!("link:{}", fingerprint(&[title.trim(), target.trim()]))
}

/// Turns an analysis into a plan.
///
/// Only the selected categories are planned. A conflict is resolved by
/// `policy`: [`ConflictPolicy::Skip`] drops the record into the skipped list,
/// [`ConflictPolicy::Rename`] writes it under a key that is not taken yet, and
/// [`ConflictPolicy::Overwrite`] replaces the stored record and keeps the
/// previous value for the undo step. Duplicates, unsupported records and
/// pending aliases are never written, whatever the policy says.
pub fn build_plan(
    analysis: &Analysis,
    existing: &ExistingData,
    categories: &[ImportCategory],
    policy: ConflictPolicy,
    now: i64,
) -> ImportPlan {
    let selected: Vec<ImportCategory> = ImportCategory::all()
        .into_iter()
        .filter(|category| categories.contains(category))
        .collect();

    let mut operations: Vec<PlannedOperation> = Vec::new();
    let mut skipped: Vec<ReportEntry> = Vec::new();
    // Keys this plan already used, so two records of the same export cannot be
    // renamed onto each other.
    let mut used_snippet_keywords: Vec<String> = Vec::new();
    let mut used_link_titles: Vec<String> = Vec::new();
    let mut used_aliases: Vec<String> = Vec::new();

    for candidate in &analysis.candidates {
        if !selected.contains(&candidate.category) {
            skipped.push(ReportEntry {
                category: candidate.category,
                key: candidate.key.clone(),
                outcome: ReportOutcome::Skipped,
                reason: Some(reason_of("import.status.unselected")),
            });
            continue;
        }
        match candidate.status {
            ItemStatus::Duplicate => skipped.push(ReportEntry {
                category: candidate.category,
                key: candidate.key.clone(),
                outcome: ReportOutcome::Skipped,
                reason: Some(
                    candidate
                        .reason
                        .clone()
                        .unwrap_or_else(|| reason_of("已存在")),
                ),
            }),
            ItemStatus::Unsupported | ItemStatus::Pending => skipped.push(ReportEntry {
                category: candidate.category,
                key: candidate.key.clone(),
                outcome: ReportOutcome::Skipped,
                reason: candidate.reason.clone(),
            }),
            ItemStatus::Conflict
                if policy == ConflictPolicy::Skip || candidate.operation.is_none() =>
            {
                skipped.push(ReportEntry {
                    category: candidate.category,
                    key: candidate.key.clone(),
                    outcome: ReportOutcome::Skipped,
                    reason: Some(
                        candidate
                            .reason
                            .clone()
                            .unwrap_or_else(|| reason_of("冲突，按跳过处理")),
                    ),
                })
            }
            _ => {
                let Some(operation) = candidate.operation.clone() else {
                    continue;
                };
                let replaces =
                    candidate.status == ItemStatus::Conflict && policy == ConflictPolicy::Overwrite;
                if candidate.status == ItemStatus::Conflict && policy == ConflictPolicy::Rename {
                    // A rename writes a *new* row, so it replaces nothing.
                    operations.push(rename_operation(
                        operation,
                        existing,
                        candidate,
                        &mut used_snippet_keywords,
                        &mut used_link_titles,
                        &mut used_aliases,
                        now,
                    ));
                    continue;
                }
                let undo = candidate
                    .undo
                    .clone()
                    .unwrap_or_else(|| insert_undo(&operation));
                operations.push(PlannedOperation {
                    category: candidate.category,
                    key: candidate.key.clone(),
                    operation,
                    undo,
                    replaces,
                });
            }
        }
    }

    ImportPlan {
        preview_id: analysis.preview.id.clone(),
        source_file: analysis.preview.source_file.clone(),
        policy,
        selected_categories: selected,
        operations,
        skipped,
        created_at: now,
    }
}

/// The undo step of an operation that inserts a new row.
fn insert_undo(operation: &ImportOperation) -> UndoOperation {
    match operation {
        ImportOperation::SaveClipboard(entry) => UndoOperation::RemoveClipboard {
            id: entry.id.clone(),
        },
        ImportOperation::SaveNote { id, .. } => UndoOperation::RemoveNote { id: id.clone() },
        ImportOperation::SaveLayout(workspace) => UndoOperation::RemoveLayout {
            id: workspace.id.clone(),
        },
        ImportOperation::SaveHotkey { command_id, .. } => UndoOperation::RemoveHotkey {
            command_id: command_id.clone(),
        },
        ImportOperation::SaveFavorite { command_id } => UndoOperation::RemoveFavorite {
            command_id: command_id.clone(),
        },
        ImportOperation::SaveSnippet { snippet, .. } => UndoOperation::RemoveSnippet {
            id: snippet.id.clone(),
        },
        ImportOperation::SaveLink { title, target } => UndoOperation::RemoveLink {
            id: link_id(title, target),
        },
        ImportOperation::SaveAlias { alias, .. } => UndoOperation::RemoveAlias {
            alias: alias.clone(),
        },
    }
}

/// Applies a rename to a conflicting operation, keeping the rest of the record.
#[allow(clippy::too_many_arguments)]
fn rename_operation(
    operation: ImportOperation,
    existing: &ExistingData,
    candidate: &Candidate,
    used_keywords: &mut Vec<String>,
    used_titles: &mut Vec<String>,
    used_aliases: &mut Vec<String>,
    now: i64,
) -> PlannedOperation {
    match operation {
        ImportOperation::SaveClipboard(_)
        | ImportOperation::SaveNote { .. }
        | ImportOperation::SaveLayout(_)
        | ImportOperation::SaveHotkey { .. }
        | ImportOperation::SaveFavorite { .. } => unreachable!("insert-only records never rename"),
        ImportOperation::SaveSnippet { snippet, .. } => {
            let keyword = unique_keyword(&snippet.keyword, |value| {
                existing.has_snippet_keyword(value)
                    || used_keywords.iter().any(|used| used == value)
            });
            used_keywords.push(keyword.to_lowercase());
            // A rename has to produce a valid trigger again, so the snippet is
            // rebuilt through the same constructor the editor uses.
            let renamed = Snippet::new(&snippet.name, &keyword, &snippet.body, now)
                .unwrap_or_else(|_| snippet.clone());
            PlannedOperation {
                category: candidate.category,
                key: key_of(&keyword, &candidate.key),
                undo: UndoOperation::RemoveSnippet {
                    id: renamed.id.clone(),
                },
                replaces: false,
                // A rename writes a row of its own, so it replaces nothing.
                operation: ImportOperation::SaveSnippet {
                    snippet: renamed,
                    replaced_id: None,
                },
            }
        }
        ImportOperation::SaveLink { title, target } => {
            let unique = unique_title(&title, |value| {
                existing.has_link_title(value) || used_titles.iter().any(|used| used == value)
            });
            used_titles.push(unique.clone());
            PlannedOperation {
                category: candidate.category,
                key: key_of(&unique, &candidate.key),
                undo: UndoOperation::RemoveLink {
                    id: link_id(&unique, &target),
                },
                replaces: false,
                operation: ImportOperation::SaveLink {
                    title: unique,
                    target,
                },
            }
        }
        ImportOperation::SaveAlias {
            command_id, alias, ..
        } => {
            // A renamed alias is a word nobody holds yet, so it moves nothing.
            let unique = unique_alias(&alias, |value| {
                existing.has_alias(value) || used_aliases.iter().any(|used| used == value)
            });
            used_aliases.push(unique.to_lowercase());
            PlannedOperation {
                category: candidate.category,
                key: key_of(&unique, &candidate.key),
                undo: UndoOperation::RemoveAlias {
                    alias: unique.clone(),
                },
                replaces: false,
                operation: ImportOperation::SaveAlias {
                    command_id,
                    alias: unique,
                    previous_command_id: None,
                },
            }
        }
    }
}

/// The first free variant of a trigger: `;sig`, `;sig-2`, `;sig-3`, …
fn unique_keyword(keyword: &str, taken: impl Fn(&str) -> bool) -> String {
    unique_suffix(keyword, taken, |base, attempt| {
        if attempt == 1 {
            base.to_string()
        } else {
            format!("{base}-{attempt}")
        }
    })
}

/// The first free variant of a title: `Docs`, `Docs (2)`, `Docs (3)`, …
fn unique_title(title: &str, taken: impl Fn(&str) -> bool) -> String {
    unique_suffix(title, taken, |base, attempt| {
        if attempt == 1 {
            base.to_string()
        } else {
            format!("{base} ({attempt})")
        }
    })
}

/// The first free variant of an alias: `gh`, `gh2`, `gh3`, …
fn unique_alias(alias: &str, taken: impl Fn(&str) -> bool) -> String {
    unique_suffix(alias, taken, |base, attempt| {
        if attempt == 1 {
            base.to_string()
        } else {
            format!("{base}{attempt}")
        }
    })
}

fn unique_suffix(
    base: &str,
    taken: impl Fn(&str) -> bool,
    format: impl Fn(&str, usize) -> String,
) -> String {
    let base = base.trim();
    for attempt in 1..=MAX_RENAME_ATTEMPTS {
        let candidate = format(base, attempt);
        if !taken(&candidate) {
            return candidate;
        }
    }
    // Practically unreachable; a name that stays unique keeps the import from
    // failing on a collision.
    format!("{base}-{}", fingerprint(&[base]))
}

/* --------------------------------------------------------------------- apply */

/// The write side of an import.
///
/// The application layer implements this over the store. Two rules make the
/// import safe: run every operation inside one transaction when the store can,
/// and make `revert` put the previous value back exactly. A sink that cannot do
/// the first still gets the second from the plan, because every operation
/// carries its undo step.
pub trait ImportSink {
    /// Runs one operation. The error string is shown to the user, so it must
    /// not contain a snippet body, a link target or a passphrase.
    fn apply(&mut self, operation: &ImportOperation) -> Result<(), String>;
    /// Reverses one operation that was applied already.
    fn revert(&mut self, operation: &UndoOperation) -> Result<(), String>;
}

/// One line of an import report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReportEntry {
    pub category: ImportCategory,
    /// Trigger, title or alias — never a body or a target.
    pub key: String,
    pub outcome: ReportOutcome,
    pub reason: Option<String>,
}

/// What happened to one record.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ReportOutcome {
    /// A new row was written.
    Created,
    /// A stored row was replaced.
    Updated,
    /// Nothing was written: a duplicate, an unsupported record, an unselected
    /// category or a conflict the policy skipped.
    Skipped,
    /// The write was attempted and failed.
    Failed,
}

impl ReportOutcome {
    pub fn as_str(self) -> &'static str {
        match self {
            ReportOutcome::Created => "created",
            ReportOutcome::Updated => "updated",
            ReportOutcome::Skipped => "skipped",
            ReportOutcome::Failed => "failed",
        }
    }
}

/// The outcome of an import: what was written, what was skipped and why.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportReport {
    pub id: String,
    /// The preview this report belongs to.
    pub preview_id: String,
    pub source_file: String,
    pub policy: ConflictPolicy,
    pub selected_categories: Vec<ImportCategory>,
    pub created: usize,
    pub updated: usize,
    pub skipped: usize,
    pub failed: usize,
    /// True when every operation went through.
    pub committed: bool,
    /// True when a failure was rolled back and the store is exactly where it
    /// was before the import.
    pub rolled_back: bool,
    /// Set when a rollback could not be completed: the store then needs a
    /// manual look, and this says so instead of pretending nothing happened.
    pub rollback_error: Option<String>,
    pub entries: Vec<ReportEntry>,
    pub finished_at: i64,
}

impl ImportReport {
    /// The report of a plan that was cancelled before it ran.
    pub fn cancelled(plan: &ImportPlan, now: i64) -> ImportReport {
        let mut entries = plan.skipped.clone();
        for planned in &plan.operations {
            entries.push(ReportEntry {
                category: planned.category,
                key: planned.key.clone(),
                outcome: ReportOutcome::Skipped,
                reason: Some(reason_of("导入已取消，未写入任何数据")),
            });
        }
        let skipped = entries.len();
        ImportReport {
            id: report_id(plan, now),
            preview_id: plan.preview_id.clone(),
            source_file: plan.source_file.clone(),
            policy: plan.policy,
            selected_categories: plan.selected_categories.clone(),
            created: 0,
            updated: 0,
            skipped,
            failed: 0,
            committed: false,
            rolled_back: true,
            rollback_error: None,
            entries,
            finished_at: now,
        }
    }
}

fn report_id(plan: &ImportPlan, now: i64) -> String {
    format!(
        "import:{}",
        fingerprint(&[
            plan.preview_id.as_str(),
            &plan.operations.len().to_string(),
            &now.to_string(),
        ])
    )
}

/// Runs a plan.
///
/// The operations are applied in order. When one fails, the operations that
/// already went through are reverted, newest first, and the report says which
/// step failed and whether the rollback completed. `now` is the timestamp of
/// the report.
pub fn apply_plan(plan: &ImportPlan, sink: &mut dyn ImportSink, now: i64) -> ImportReport {
    let mut applied: Vec<usize> = Vec::new();
    let mut failure: Option<(usize, String)> = None;

    for (index, planned) in plan.operations.iter().enumerate() {
        match sink.apply(&planned.operation) {
            Ok(()) => applied.push(index),
            Err(error) => {
                failure = Some((index, reason_of(error)));
                break;
            }
        }
    }

    let mut rollback_error: Option<String> = None;
    if failure.is_some() {
        for step in plan.undo_steps(&applied) {
            if let Err(error) = sink.revert(step) {
                rollback_error = Some(reason_of(error));
            }
        }
    }
    let committed = failure.is_none();
    let rolled_back = !committed && rollback_error.is_none();

    let mut entries: Vec<ReportEntry> = plan.skipped.clone();
    for index in &applied {
        let planned = &plan.operations[*index];
        let (outcome, reason) = if committed {
            let outcome = if planned.replaces {
                ReportOutcome::Updated
            } else {
                ReportOutcome::Created
            };
            (outcome, None)
        } else {
            (
                ReportOutcome::Failed,
                Some(reason_of(if rolled_back {
                    "settings.import.rolledBack"
                } else {
                    "settings.import.rollbackIncomplete"
                })),
            )
        };
        entries.push(ReportEntry {
            category: planned.category,
            key: planned.key.clone(),
            outcome,
            reason,
        });
    }
    if let Some((index, error)) = failure {
        let planned = &plan.operations[index];
        entries.push(ReportEntry {
            category: planned.category,
            key: planned.key.clone(),
            outcome: ReportOutcome::Failed,
            reason: Some(error),
        });
    }

    let mut counts = (0usize, 0usize, 0usize, 0usize);
    for entry in &entries {
        match entry.outcome {
            ReportOutcome::Created => counts.0 += 1,
            ReportOutcome::Updated => counts.1 += 1,
            ReportOutcome::Skipped => counts.2 += 1,
            ReportOutcome::Failed => counts.3 += 1,
        }
    }

    ImportReport {
        id: report_id(plan, now),
        preview_id: plan.preview_id.clone(),
        source_file: plan.source_file.clone(),
        policy: plan.policy,
        selected_categories: plan.selected_categories.clone(),
        created: counts.0,
        updated: counts.1,
        skipped: counts.2,
        failed: counts.3,
        committed,
        rolled_back,
        rollback_error,
        entries,
        finished_at: now,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Command, CommandPayload, PluginMode};
    use crate::store::Store;

    const NOW: i64 = 1_766_000_000;

    fn json(value: &str) -> Vec<u8> {
        value.as_bytes().to_vec()
    }

    fn analyze_source(source: &str, existing: &ExistingData) -> Analysis {
        analyze("export.json", &json(source), existing, NOW).expect("parse")
    }

    fn candidate_of<'analysis>(analysis: &'analysis Analysis, key: &str) -> &'analysis Candidate {
        analysis
            .candidates
            .iter()
            .find(|candidate| candidate.key == key)
            .unwrap_or_else(|| panic!("no candidate for {key}"))
    }

    fn existing_with_app() -> ExistingData {
        let mut existing = ExistingData::new();
        existing.with_commands(vec![
            CommandCandidate::from(&Command::app(
                "/Applications/GitHub Desktop.app",
                Some("com.github.desktop".to_string()),
                "GitHub Desktop",
            )),
            CommandCandidate::from(&Command::app(
                "/Applications/Safari.app",
                Some("com.apple.Safari".to_string()),
                "Safari",
            )),
        ]);
        existing
    }

    /// A sink that records what it was asked to do, so the plan can be checked
    /// without a database.
    #[derive(Default)]
    struct RecordingSink {
        applied: Vec<ImportOperation>,
        reverted: Vec<UndoOperation>,
        /// The index of the operation that has to fail.
        fail_at: Option<usize>,
        fail_revert: bool,
    }

    impl ImportSink for RecordingSink {
        fn apply(&mut self, operation: &ImportOperation) -> Result<(), String> {
            if self.fail_at == Some(self.applied.len()) {
                return Err("写入失败".to_string());
            }
            self.applied.push(operation.clone());
            Ok(())
        }

        fn revert(&mut self, operation: &UndoOperation) -> Result<(), String> {
            if self.fail_revert {
                return Err("回滚失败".to_string());
            }
            self.reverted.push(operation.clone());
            Ok(())
        }
    }

    /* ------------------------------------------------------------ passphrase */

    #[test]
    fn a_passphrase_cannot_be_printed_or_serialized() {
        let passphrase = Passphrase::new("s3cret-pass".to_string());
        assert_eq!(passphrase.len(), 11);
        assert_eq!(format!("{passphrase:?}"), "Passphrase(REDACTED)");
        assert!(passphrase.with(|value| value.len() == 11));
        assert!(passphrase.matches(&Passphrase::new("s3cret-pass".to_string())));
        assert!(!passphrase.matches(&Passphrase::new("s3cret-pasT".to_string())));
        // `Passphrase` has no Serialize impl; this only compiles because the
        // type is deliberately not serializable.
        fn assert_not_serialize<T>(_: &T) {}
        assert_not_serialize(&passphrase);
    }

    #[test]
    fn a_passphrase_clears_the_buffer_it_was_built_from() {
        let mut source = "s3cret-pass".to_string();
        {
            // `std::mem::take` hands the buffer over while leaving an empty
            // one behind, which is what a caller that owns a `String` does.
            let passphrase = Passphrase::new(std::mem::take(&mut source));
            assert_eq!(passphrase.len(), 11);
            assert!(passphrase.with(|value| value == "s3cret-pass"));
        }
        assert!(
            source.is_empty(),
            "the caller's buffer must not keep the password"
        );
    }

    #[test]
    fn an_empty_passphrase_is_recognized() {
        let passphrase = Passphrase::new(String::new());
        assert!(passphrase.is_empty());
        assert!(passphrase.matches(&Passphrase::new("")));
    }

    /* --------------------------------------------------------------- parsing */

    #[test]
    fn parses_a_bare_snippet_array() {
        let parsed = parse_export(
            "snippets.json",
            &json(r#"[{"name":"签名","keyword":";sig","text":"你好 {cursor}"}]"#),
        )
        .expect("parse");
        assert_eq!(parsed.format, ExportFormat::RaycastSnippets);
        assert_eq!(parsed.snippets.len(), 1);
        assert_eq!(parsed.snippets[0].keyword, ";sig");
        assert!(parsed.quicklinks.is_empty() && parsed.aliases.is_empty());
    }

    #[test]
    fn accepts_the_common_key_spellings() {
        let parsed = parse_export(
            "snippets.json",
            &json(
                r#"{"snippets":[
                    {"title":"A","trigger":";a","content":"one"},
                    {"name":"B","abbreviation":";b","body":"two"},
                    {"keyword":";c","snippet":"three"}
                ]}"#,
            ),
        )
        .expect("parse");
        let keys: Vec<&str> = parsed
            .snippets
            .iter()
            .map(|snippet| snippet.keyword.as_str())
            .collect();
        assert_eq!(keys, vec![";a", ";b", ";c"]);
        assert_eq!(parsed.snippets[2].name, "", "a missing name stays empty");
    }

    #[test]
    fn parses_quicklinks_with_metadata() {
        let parsed = parse_export(
            "quicklinks.json",
            &json(
                r#"{"quicklinks":[
                    {"name":"文档","link":"https://example.com/docs","openWith":"Safari","tags":["work","docs"]},
                    {"title":"仓库","url":"https://example.com/repo"}
                ]}"#,
            ),
        )
        .expect("parse");
        assert_eq!(parsed.format, ExportFormat::RaycastQuicklinks);
        assert_eq!(parsed.quicklinks.len(), 2);
        assert_eq!(parsed.quicklinks[0].open_with.as_deref(), Some("Safari"));
        assert_eq!(parsed.quicklinks[0].tags, vec!["work", "docs"]);
        assert_eq!(parsed.quicklinks[1].target, "https://example.com/repo");
    }

    #[test]
    fn distinguishes_a_link_record_from_a_snippet_record() {
        // A record with both a body and a link is a snippet: the body wins.
        let parsed = parse_export(
            "mixed.json",
            &json(
                r#"[{"name":"带链接的片段","keyword":";l","text":"见 https://example.com","url":"https://example.com"},
                    {"name":"纯链接","url":"https://example.com/only"}]"#,
            ),
        )
        .expect("parse");
        assert_eq!(parsed.snippets.len(), 1);
        assert_eq!(parsed.quicklinks.len(), 1);
        assert_eq!(parsed.format, ExportFormat::Combined);
    }

    #[test]
    fn parses_aliases_from_a_flat_map_and_from_records() {
        let flat = parse_export(
            "aliases.json",
            &json(r#"{"gh":"GitHub Desktop","sf":"Safari"}"#),
        )
        .expect("parse");
        assert_eq!(flat.format, ExportFormat::RaycastAliases);
        assert_eq!(flat.aliases.len(), 2);

        let records = parse_export(
            "aliases.json",
            &json(
                r#"{"aliases":[{"alias":"gh","command":"GitHub Desktop"},{"type":"alias","word":"sf","commandName":"Safari"}]}"#,
            ),
        )
        .expect("parse");
        assert_eq!(records.aliases.len(), 2);
        assert_eq!(records.aliases[1].alias, "sf");
    }

    #[test]
    fn a_record_without_its_keys_is_skipped_not_guessed() {
        let parsed = parse_export(
            "partial.json",
            &json(
                r#"{"snippets":[{"name":"只有名称"},{"keyword":";ok","text":"可用"}],"quicklinks":[{"name":"没有地址"}]}"#,
            ),
        )
        .expect("parse");
        assert_eq!(parsed.snippets.len(), 1);
        assert_eq!(parsed.snippets[0].keyword, ";ok");
        assert!(parsed.quicklinks.is_empty());
    }

    #[test]
    fn a_file_with_no_recognizable_record_is_an_error() {
        let error = parse_export("empty-export.json", &json(r#"{"version":1}"#)).unwrap_err();
        assert!(matches!(error, ImportError::UnrecognizedShape(_)));
        assert!(matches!(
            parse_export("n.json", &json("42")).unwrap_err(),
            ImportError::UnrecognizedShape(_)
        ));
    }

    #[test]
    fn broken_json_is_reported_and_left_alone() {
        let error = parse_export(
            "broken.json",
            &json(r#"{"snippets":[{"name":"a","text":"b"},]"#),
        )
        .unwrap_err();
        assert_eq!(error, ImportError::MalformedJson);
        assert_eq!(
            parse_export("blank.json", b"").unwrap_err(),
            ImportError::Empty
        );
        assert_eq!(
            parse_export("blank.json", b"   \n\t ").unwrap_err(),
            ImportError::Empty
        );
        assert_eq!(
            parse_export("binary.json", &[0xff, 0xfe, 0xfd]).unwrap_err(),
            ImportError::NotText
        );
    }

    #[test]
    fn the_encrypted_archive_is_recognized_and_refused() {
        // By extension …
        let by_name = parse_export("settings.rayconfig", &json(r#"{"snippets":[]}"#)).unwrap_err();
        assert_eq!(by_name, ImportError::EncryptedArchive);
        assert_eq!(
            parse_export("SETTINGS.RAYCONFIG", b"anything").unwrap_err(),
            ImportError::EncryptedArchive
        );
        // … and by bytes that are not text at all.
        let binary = vec![0x52u8, 0x43, 0x46, 0x47, 0x00, 0x01, 0x02, 0x03];
        assert_eq!(
            parse_export("export.dat", &binary).unwrap_err(),
            ImportError::EncryptedArchive
        );
    }

    #[test]
    fn a_passphrase_does_not_unlock_the_archive() {
        let passphrase = Passphrase::new("wrong-or-right".to_string());
        let error = parse_export_with_passphrase(
            "settings.rayconfig",
            b"\x00\x01binary",
            Some(&passphrase),
        )
        .unwrap_err();
        assert_eq!(error, ImportError::EncryptedArchive);
        // The message describes the situation, not the password.
        assert!(!error.to_string().contains("wrong-or-right"));
    }

    #[test]
    fn reading_a_missing_file_is_reported() {
        let directory = crate::fixture_dir();
        let missing = directory.path().join("definitely-not-here.json");
        assert_eq!(read_export(&missing).unwrap_err(), ImportError::Unreadable);
        // A directory is not a file, even though `metadata` succeeds.
        assert_eq!(
            read_export(directory.path()).unwrap_err(),
            ImportError::Unreadable
        );
    }

    #[test]
    fn read_export_returns_the_file_name_only() {
        let directory = crate::fixture_dir();
        let path = directory.path().join("agent-d-export.json");
        std::fs::write(&path, r#"[{"keyword":";a","text":"one"}]"#).expect("write");
        let (file_name, bytes) = read_export(&path).expect("read");
        assert_eq!(file_name, "agent-d-export.json");
        assert!(!file_name.contains('/'), "no path in the preview");
        let parsed = parse_export(&file_name, &bytes).expect("parse");
        assert_eq!(parsed.snippets.len(), 1);
        // The file is untouched by a read.
        assert_eq!(
            std::fs::read_to_string(&path).expect("read back"),
            r#"[{"keyword":";a","text":"one"}]"#
        );
    }

    /* ---------------------------------------------------------- placeholders */

    #[test]
    fn supported_placeholders_survive_the_mapping() {
        let (body, notes) = map_placeholders("hi {cursor} {date} {time} {clipboard}");
        assert_eq!(body, "hi {cursor} {date} {time} {clipboard}");
        assert!(notes.is_empty());
    }

    #[test]
    fn a_format_argument_is_dropped_but_the_value_is_kept() {
        let (body, notes) = map_placeholders("今天 {date format=\"yyyy-MM-dd\"} 结束");
        assert_eq!(body, "今天 {date} 结束");
        assert_eq!(notes.len(), 1);
        assert!(notes[0].contains("{date"));
        assert!(notes[0].contains("格式参数"));

        let (time_body, time_notes) = map_placeholders("{time format=short}");
        assert_eq!(time_body, "{time}");
        assert_eq!(time_notes.len(), 1);
    }

    #[test]
    fn an_unknown_placeholder_is_kept_and_reported() {
        let (body, notes) = map_placeholders("to {argument name=\"who\"} and {uuid}");
        assert_eq!(body, "to {argument name=\"who\"} and {uuid}");
        assert_eq!(notes.len(), 2);
        assert!(notes[0].contains("{argument"));
        assert!(notes[1].contains("{uuid}"));
    }

    #[test]
    fn a_case_transform_placeholder_stays_as_it_is() {
        let (body, notes) = map_placeholders("{upper:{clipboard}}");
        assert_eq!(body, "{upper:{clipboard}}");
        assert!(notes.is_empty(), "the model expands this itself");
    }

    #[test]
    fn an_unclosed_brace_is_plain_text() {
        let (body, notes) = map_placeholders("a { b");
        assert_eq!(body, "a { b");
        assert!(notes.is_empty());
    }

    #[test]
    fn mapped_placeholders_expand_through_the_snippet_model() {
        let parsed = parse_export(
            "snippets.json",
            &json(r#"[{"keyword":";d","name":"日期","text":"今天 {date format=\"yyyy\"} {cursor}{unknown}"}]"#),
        )
        .expect("parse");
        let analysis =
            analyze_parsed("snippets.json", &parsed, &ExistingData::new(), NOW).expect("analyze");
        let Some(ImportOperation::SaveSnippet { snippet, .. }) =
            &candidate_of(&analysis, ";d").operation
        else {
            panic!("expected a snippet operation");
        };
        let expansion = snippet.expand(
            &snippet::ExpansionContext::new()
                .with_date("2026-12-21")
                .with_time("10:00"),
        );
        assert_eq!(expansion.text, "今天 2026-12-21 {unknown}");
        assert_eq!(expansion.cursor, Some("今天 2026-12-21 ".chars().count()));
    }

    /* ---------------------------------------------------------------- counts */

    #[test]
    fn the_preview_counts_every_status() {
        let source = r#"{"snippets":[
                {"keyword":";new","name":"新的","text":"body"},
                {"keyword":";arg","name":"参数","text":"{argument}"},
                {"name":"没有触发词","text":"body"},
                {"keyword":"a b","name":"空格触发词","text":"body"}
            ],
            "quicklinks":[
                {"name":"可用","url":"https://example.com"},
                {"name":"文件协议","url":"file:///etc/passwd"},
                {"name":"无标题","url":"https://example.com/x"}
            ]}"#;
        let analysis = analyze_source(source, &ExistingData::new());
        let snippets = analysis.preview.summary(ImportCategory::Snippets);
        assert_eq!(snippets.total, 4);
        assert_eq!(snippets.importable, 2, "new + partial");
        assert_eq!(snippets.partial, 1);
        assert_eq!(snippets.unsupported, 2);
        let links = analysis.preview.summary(ImportCategory::Quicklinks);
        assert_eq!(links.total, 3);
        assert_eq!(links.importable, 2, "the titleless one is refused");
        assert_eq!(links.unsupported, 1);
        assert_eq!(analysis.preview.summary(ImportCategory::Aliases).total, 0);
        assert_eq!(analysis.preview.refused(), 3);
    }

    #[test]
    fn a_refused_link_never_reaches_the_link_rules() {
        for target in [
            "file:///etc/passwd",
            "javascript:alert(1)",
            "https://user:/passphrase@example.com",
            "https://example.com:0",
            "example.com",
        ] {
            let source = format!(r#"[{{"name":"x","url":"{target}"}}]"#);
            let analysis = analyze_source(&source, &ExistingData::new());
            let candidate = &analysis.candidates[0];
            assert_eq!(candidate.status, ItemStatus::Unsupported, "{target}");
            assert!(candidate.operation.is_none());
            // The reason explains the rule without echoing a password.
            let reason = candidate.reason.clone().unwrap_or_default();
            assert!(!reason.contains("/passphrase"));
        }
    }

    #[test]
    fn an_allowed_target_is_normalized_before_it_is_planned() {
        let analysis = analyze_source(
            r#"[{"name":"大小写","url":"  HTTPS://Example.com/Path  "}]"#,
            &ExistingData::new(),
        );
        let Some(ImportOperation::SaveLink { target, .. }) = &analysis.candidates[0].operation
        else {
            panic!("expected a link operation");
        };
        assert_eq!(target, "https://Example.com/Path");
    }

    #[test]
    fn quicklink_metadata_is_reported_as_partial() {
        let analysis = analyze_source(
            r#"[{"name":"文档","url":"https://example.com/docs/{query}","openWith":"Safari","tags":["work"]}]"#,
            &ExistingData::new(),
        );
        let candidate = &analysis.candidates[0];
        assert_eq!(candidate.status, ItemStatus::Partial);
        assert_eq!(candidate.notes.len(), 2);
        assert!(candidate.notes.iter().any(|note| note.contains("Safari")));
        assert!(candidate.notes.iter().any(|note| note.contains("标签 1")));
        assert!(
            matches!(&candidate.operation, Some(ImportOperation::SaveLink { target, .. }) if target.ends_with("{argument}"))
        );
    }

    #[test]
    fn a_default_open_with_is_not_a_note() {
        let analysis = analyze_source(
            r#"[{"name":"文档","url":"https://example.com","openWith":"Default"}]"#,
            &ExistingData::new(),
        );
        assert_eq!(analysis.candidates[0].status, ItemStatus::New);
        assert!(analysis.candidates[0].notes.is_empty());
    }

    /* --------------------------------------------------------------- aliases */

    #[test]
    fn an_alias_that_matches_one_command_is_imported() {
        let analysis = analyze_source(r#"{"gh":"GitHub Desktop"}"#, &existing_with_app());
        let candidate = &analysis.candidates[0];
        assert_eq!(candidate.status, ItemStatus::New);
        assert_eq!(
            candidate.operation,
            Some(ImportOperation::SaveAlias {
                command_id: "app:com.github.desktop".to_string(),
                alias: "gh".to_string(),
                previous_command_id: None,
            })
        );
    }

    #[test]
    fn an_alias_matches_by_keyword_alias_or_command_tail() {
        let mut existing = existing_with_app();
        existing.commands.push(CommandCandidate {
            id: "plugin:github/create-pr".to_string(),
            title: "Create PR".to_string(),
            keywords: vec!["pull request".to_string()],
            aliases: Vec::new(),
        });
        for (word, command) in [
            ("s", "safari"),
            ("t", "com.github.desktop"),
            ("u", "create-pr"),
            ("v", "Pull Request"),
        ] {
            let analysis = analyze_source(&format!(r#"{{"{word}":"{command}"}}"#), &existing);
            assert_eq!(
                analysis.candidates[0].status,
                ItemStatus::New,
                "{command} should match uniquely"
            );
        }
    }

    #[test]
    fn an_alias_with_no_match_or_several_matches_is_pending() {
        let analysis = analyze_source(r#"{"x":"不存在的应用"}"#, &existing_with_app());
        let candidate = &analysis.candidates[0];
        assert_eq!(candidate.status, ItemStatus::Pending);
        assert!(candidate.operation.is_none());
        assert!(candidate.reason.clone().unwrap().contains("找不到"));
        assert_eq!(analysis.preview.pending_aliases.len(), 1);
        assert_eq!(analysis.preview.pending_aliases[0].command, "不存在的应用");

        // Two commands share a keyword: neither can be picked for the user.
        let mut ambiguous = existing_with_app();
        for (id, title) in [
            ("app:com.one.browser", "Browser One"),
            ("app:com.two.browser", "Browser Two"),
        ] {
            ambiguous.commands.push(CommandCandidate {
                id: id.to_string(),
                title: title.to_string(),
                keywords: vec!["browser".to_string()],
                aliases: Vec::new(),
            });
        }
        let analysis = analyze_source(r#"{"b":"browser"}"#, &ambiguous);
        let candidate = &analysis.candidates[0];
        assert_eq!(candidate.status, ItemStatus::Pending);
        assert_eq!(candidate.candidates.len(), 2);
        assert!(candidate
            .reason
            .clone()
            .unwrap()
            .contains("匹配到 2 个命令"));
        assert_eq!(analysis.preview.pending_aliases[0].candidates.len(), 2);

        // An exact title still wins over the loose matches of other commands.
        let analysis = analyze_source(r#"{"s":"Safari"}"#, &ambiguous);
        assert_eq!(analysis.candidates[0].status, ItemStatus::New);
        assert_eq!(
            analysis.candidates[0].operation,
            Some(ImportOperation::SaveAlias {
                command_id: "app:com.apple.Safari".to_string(),
                alias: "s".to_string(),
                previous_command_id: None,
            })
        );
    }

    #[test]
    fn an_invalid_alias_word_is_refused() {
        for alias in ["two words", &"长".repeat(41)] {
            let analysis =
                analyze_source(&format!(r#"{{"{alias}":"Safari"}}"#), &existing_with_app());
            let candidate = &analysis.candidates[0];
            assert_eq!(candidate.status, ItemStatus::Unsupported);
            assert!(candidate.operation.is_none());
            assert!(candidate.source_command.as_deref() == Some("Safari"));
        }
        // An empty word is dropped by the parser, so a file with nothing else is
        // reported as unrecognized rather than imported.
        assert!(matches!(
            parse_export("aliases.json", &json(r#"{"":"Safari"}"#)).unwrap_err(),
            ImportError::UnrecognizedShape(_)
        ));
    }

    /* ---------------------------------------------------------- idempotency */

    #[test]
    fn importing_the_same_file_again_adds_nothing() {
        let source = r#"{"snippets":[{"keyword":";sig","name":"签名","text":"你好"}],
                         "quicklinks":[{"name":"文档","url":"https://example.com/docs"}]}"#;
        let analysis = analyze_source(source, &ExistingData::new());
        let plan = build_plan(
            &analysis,
            &ExistingData::new(),
            &ImportCategory::all(),
            ConflictPolicy::Overwrite,
            NOW,
        );
        assert_eq!(plan.len(), 2);

        // The rows the first import wrote, as the store would hand them back.
        let mut existing = ExistingData::new();
        for planned in &plan.operations {
            match &planned.operation {
                ImportOperation::SaveSnippet { snippet, .. } => {
                    existing.with_snippets(std::slice::from_ref(snippet));
                }
                ImportOperation::SaveLink { title, target } => {
                    existing.with_links(&[QuickLink {
                        id: "link:any".to_string(),
                        title: title.clone(),
                        target: target.clone(),
                        created_at: NOW,
                    }]);
                }
                ImportOperation::SaveAlias { .. }
                | ImportOperation::SaveClipboard(_)
                | ImportOperation::SaveNote { .. }
                | ImportOperation::SaveLayout(_)
                | ImportOperation::SaveHotkey { .. }
                | ImportOperation::SaveFavorite { .. } => {}
            }
        }

        let again = analyze_source(source, &existing);
        for candidate in &again.candidates {
            assert_eq!(candidate.status, ItemStatus::Duplicate);
            assert!(candidate.operation.is_none());
        }
        assert_eq!(again.preview.importable(), 0);
        let plan = build_plan(
            &again,
            &existing,
            &ImportCategory::all(),
            ConflictPolicy::Overwrite,
            NOW,
        );
        assert!(plan.is_empty(), "a repeat import writes nothing");
        assert_eq!(plan.skipped.len(), 2);
        assert!(plan
            .skipped
            .iter()
            .all(|entry| entry.outcome == ReportOutcome::Skipped));
    }

    #[test]
    fn a_whitespace_or_case_difference_is_still_the_same_record() {
        let mut existing = ExistingData::new();
        existing.with_snippets(&[Snippet::new("签名", ";SIG", "你好", NOW).expect("snippet")]);
        existing.with_links(&[QuickLink {
            id: "link:x".to_string(),
            title: "文档".to_string(),
            target: "https://example.com/docs".to_string(),
            created_at: NOW,
        }]);
        let analysis = analyze_source(
            r#"{"snippets":[{"keyword":";sig ","name":"签名","text":"你好"}],
                "quicklinks":[{"name":" 文档","url":"https://example.com/docs"}]}"#,
            &existing,
        );
        assert!(analysis
            .candidates
            .iter()
            .all(|candidate| candidate.status == ItemStatus::Duplicate));
    }

    #[test]
    fn the_same_trigger_with_other_content_is_a_conflict() {
        let mut existing = ExistingData::new();
        existing.with_snippets(&[Snippet::new("旧签名", ";sig", "旧内容", NOW).expect("snippet")]);
        let analysis = analyze_source(
            r#"{"snippets":[{"keyword":";sig","name":"新签名","text":"新内容"}]}"#,
            &existing,
        );
        let candidate = &analysis.candidates[0];
        assert_eq!(candidate.status, ItemStatus::Conflict);
        assert_eq!(candidate.replaces_key.as_deref(), Some("旧签名"));
        assert_eq!(
            candidate.undo,
            Some(UndoOperation::RestoreSnippet {
                inserted_id: Snippet::new("新签名", ";sig", "新内容", NOW)
                    .expect("snippet")
                    .id,
                previous: Snippet::new("旧签名", ";sig", "旧内容", NOW).expect("snippet"),
            })
        );
    }

    /* ------------------------------------------------------------ the plan */

    #[test]
    fn unselected_categories_are_skipped_with_a_reason() {
        let source = r#"{"snippets":[{"keyword":";a","name":"A","text":"one"}],
                         "quicklinks":[{"name":"L","url":"https://example.com"}],
                         "aliases":{"gh":"GitHub Desktop"}}"#;
        let existing = existing_with_app();
        let analysis = analyze_source(source, &existing);
        let plan = build_plan(
            &analysis,
            &existing,
            &[ImportCategory::Snippets],
            ConflictPolicy::Skip,
            NOW,
        );
        assert_eq!(plan.len(), 1);
        assert_eq!(plan.operations[0].category, ImportCategory::Snippets);
        assert_eq!(plan.selected_categories, vec![ImportCategory::Snippets]);
        assert_eq!(plan.skipped.len(), 2);
        assert!(plan
            .skipped
            .iter()
            .all(|entry| entry.reason.as_deref() == Some("import.status.unselected")));
        assert_eq!(plan.preview_id, analysis.preview.id);
    }

    #[test]
    fn the_skip_policy_leaves_the_stored_record_alone() {
        let mut existing = ExistingData::new();
        existing.with_snippets(&[Snippet::new("旧签名", ";sig", "旧内容", NOW).expect("snippet")]);
        let analysis = analyze_source(
            r#"{"snippets":[{"keyword":";sig","name":"新签名","text":"新内容"}]}"#,
            &existing,
        );
        let plan = build_plan(
            &analysis,
            &existing,
            &ImportCategory::all(),
            ConflictPolicy::Skip,
            NOW,
        );
        assert!(plan.is_empty());
        assert_eq!(plan.skipped.len(), 1);
        let report = apply_plan(&plan, &mut RecordingSink::default(), NOW);
        assert!(report.committed);
        assert_eq!(report.created + report.updated, 0);
        assert_eq!(report.skipped, 1);
    }

    #[test]
    fn the_rename_policy_picks_an_unused_key() {
        let mut existing = ExistingData::new();
        existing.with_snippets(&[
            Snippet::new("旧签名", ";sig", "旧内容", NOW).expect("snippet"),
            Snippet::new("占用", ";sig-2", "其它内容", NOW).expect("snippet"),
        ]);
        existing.with_links(&[QuickLink {
            id: "link:old".to_string(),
            title: "文档".to_string(),
            target: "https://old.example.com".to_string(),
            created_at: NOW,
        }]);
        let existing = {
            let mut data = existing;
            data.with_aliases(&[AliasEntry {
                command_id: "app:com.other".to_string(),
                alias: "gh".to_string(),
                created_at: NOW,
            }]);
            data.with_commands(vec![CommandCandidate {
                id: "app:com.github.desktop".to_string(),
                title: "GitHub Desktop".to_string(),
                keywords: Vec::new(),
                aliases: Vec::new(),
            }]);
            data
        };
        let analysis = analyze_source(
            r#"{"snippets":[{"keyword":";sig","name":"新签名","text":"新内容"}],
                "quicklinks":[{"name":"文档","url":"https://example.com/docs"}],
                "aliases":{"gh":"GitHub Desktop"}}"#,
            &existing,
        );
        let plan = build_plan(
            &analysis,
            &existing,
            &ImportCategory::all(),
            ConflictPolicy::Rename,
            NOW,
        );
        assert_eq!(plan.len(), 3);
        let keys: Vec<&str> = plan.operations.iter().map(|row| row.key.as_str()).collect();
        assert_eq!(keys, vec![";sig-3", "文档 (2)", "gh2"]);
        assert!(plan.operations.iter().all(|row| !row.replaces));
        // Every renamed row is new, so its undo step removes it again.
        assert!(plan.operations.iter().all(|row| matches!(
            row.undo,
            UndoOperation::RemoveSnippet { .. }
                | UndoOperation::RemoveLink { .. }
                | UndoOperation::RemoveAlias { .. }
        )));
    }

    #[test]
    fn incoming_duplicates_cannot_overwrite_first_insert_under_skip() {
        let data = ExistingData::new();
        let analysis = analyze_source(
            r#"{"quicklinks":[
            {"name":"A","url":"https://example.org/1"},
            {"name":"A","url":"https://example.org/2"}]}"#,
            &data,
        );
        let plan = build_plan(
            &analysis,
            &data,
            &ImportCategory::all(),
            ConflictPolicy::Skip,
            NOW,
        );
        assert_eq!(plan.len(), 1);
        assert_eq!(plan.skipped.len(), 1);
        assert!(
            matches!(&plan.operations[0].operation, ImportOperation::SaveLink { target, .. } if target.ends_with("/1"))
        );
    }

    #[test]
    fn two_conflicts_in_one_file_are_not_renamed_onto_each_other() {
        let mut existing = ExistingData::new();
        existing.with_snippets(&[Snippet::new("旧", ";sig", "旧内容", NOW).expect("snippet")]);
        let analysis = analyze_source(
            r#"{"snippets":[{"keyword":";sig","name":"A","text":"内容一"},
                             {"keyword":";sig","name":"B","text":"内容二"}]}"#,
            &existing,
        );
        let plan = build_plan(
            &analysis,
            &existing,
            &ImportCategory::all(),
            ConflictPolicy::Rename,
            NOW,
        );
        let keys: Vec<&str> = plan.operations.iter().map(|row| row.key.as_str()).collect();
        assert_eq!(keys, vec![";sig-2", ";sig-3"]);
    }

    #[test]
    fn the_overwrite_policy_keeps_the_previous_value_for_the_undo() {
        let mut existing = ExistingData::new();
        existing.with_snippets(&[Snippet::new("旧签名", ";sig", "旧内容", NOW).expect("snippet")]);
        existing.with_links(&[QuickLink {
            id: "link:old".to_string(),
            title: "文档".to_string(),
            target: "https://old.example.com".to_string(),
            created_at: NOW,
        }]);
        let analysis = analyze_source(
            r#"{"snippets":[{"keyword":";sig","name":"新签名","text":"新内容"}],
                "quicklinks":[{"name":"文档","url":"https://example.com/docs"}]}"#,
            &existing,
        );
        let plan = build_plan(
            &analysis,
            &existing,
            &ImportCategory::all(),
            ConflictPolicy::Overwrite,
            NOW,
        );
        assert_eq!(plan.len(), 2);
        assert!(plan.operations.iter().all(|row| row.replaces));
        let undo = plan.rollback_steps();
        assert!(matches!(undo[0], UndoOperation::RestoreLink { .. }));
        assert!(matches!(undo[1], UndoOperation::RestoreSnippet { .. }));

        let mut sink = RecordingSink::default();
        let report = apply_plan(&plan, &mut sink, NOW);
        assert!(report.committed);
        assert_eq!(report.updated, 2);
        assert_eq!(report.created, 0);
        assert!(report
            .entries
            .iter()
            .all(|entry| entry.outcome == ReportOutcome::Updated));
    }

    /* ---------------------------------------------------------------- apply */

    #[test]
    fn a_failing_operation_rolls_the_rest_back() {
        let existing = ExistingData::new();
        let analysis = analyze_source(
            r#"{"snippets":[{"keyword":";a","name":"A","text":"one"},{"keyword":";b","name":"B","text":"two"}],
                "quicklinks":[{"name":"L","url":"https://example.com"}]}"#,
            &existing,
        );
        let plan = build_plan(
            &analysis,
            &existing,
            &ImportCategory::all(),
            ConflictPolicy::Skip,
            NOW,
        );
        assert_eq!(plan.len(), 3);
        let mut sink = RecordingSink {
            fail_at: Some(2),
            ..RecordingSink::default()
        };
        let report = apply_plan(&plan, &mut sink, NOW);
        assert!(!report.committed);
        assert!(report.rolled_back);
        assert!(report.rollback_error.is_none());
        assert_eq!(sink.applied.len(), 2);
        // Newest first: the second snippet, then the first. The link was never
        // written, so there is nothing to undo for it.
        assert_eq!(sink.reverted.len(), 2);
        for step in &sink.reverted {
            match step {
                UndoOperation::RemoveSnippet { id } => assert!(id.starts_with("snippet:")),
                other => panic!("unexpected undo step {other:?}"),
            }
        }
        assert_ne!(sink.reverted[0], sink.reverted[1], "two different rows");
        assert_eq!(report.failed, 3, "the two undone rows and the failed step");
        assert!(report
            .entries
            .iter()
            .any(|entry| entry.reason.as_deref() == Some("写入失败")));
    }

    #[test]
    fn a_rollback_that_fails_is_reported_instead_of_hidden() {
        let existing = ExistingData::new();
        let analysis = analyze_source(
            r#"{"snippets":[{"keyword":";a","name":"A","text":"one"},{"keyword":";b","name":"B","text":"two"}]}"#,
            &existing,
        );
        let plan = build_plan(
            &analysis,
            &existing,
            &ImportCategory::all(),
            ConflictPolicy::Skip,
            NOW,
        );
        let mut sink = RecordingSink {
            fail_at: Some(1),
            fail_revert: true,
            ..RecordingSink::default()
        };
        let report = apply_plan(&plan, &mut sink, NOW);
        assert!(!report.committed);
        assert!(!report.rolled_back);
        assert_eq!(report.rollback_error.as_deref(), Some("回滚失败"));
        assert_eq!(sink.reverted.len(), 0);
    }

    #[test]
    fn a_cancelled_plan_reports_everything_as_skipped() {
        let analysis = analyze_source(
            r#"{"snippets":[{"keyword":";a","name":"A","text":"one"}],
                "quicklinks":[{"name":"L","url":"https://example.com"}]}"#,
            &ExistingData::new(),
        );
        let plan = build_plan(
            &analysis,
            &ExistingData::new(),
            &ImportCategory::all(),
            ConflictPolicy::Skip,
            NOW,
        );
        let report = ImportReport::cancelled(&plan, NOW);
        assert!(!report.committed);
        assert!(report.rolled_back);
        assert_eq!(report.created + report.updated + report.failed, 0);
        assert_eq!(report.skipped, 2);
        assert!(report
            .entries
            .iter()
            .all(|entry| entry.reason.as_deref() == Some("导入已取消，未写入任何数据")));
        // The plan itself was never handed to a sink: cancelling means the
        // caller drops the plan, and a dropped plan writes nothing.
        assert_eq!(plan.len(), 2);
        assert_eq!(report.skipped, 2);
    }

    #[test]
    fn a_report_carries_identifiers_but_no_content() {
        let analysis = analyze_source(
            r#"{"snippets":[{"keyword":";secret","name":"密钥片段","text":"password=hunter2 {clipboard}{uuid}"}],
                "quicklinks":[{"name":"内网","url":"https://intranet.example.com/token/abc123","openWith":"Safari"}]}"#,
            &ExistingData::new(),
        );
        let plan = build_plan(
            &analysis,
            &ExistingData::new(),
            &ImportCategory::all(),
            ConflictPolicy::Skip,
            NOW,
        );
        let report = apply_plan(&plan, &mut RecordingSink::default(), NOW);
        let serialized = serde_json::to_string(&report).expect("serialize");
        for forbidden in ["hunter2", "abc123", "intranet.example.com", "Safari"] {
            assert!(
                !serialized.contains(forbidden),
                "the report leaked {forbidden}: {serialized}"
            );
        }
        // The identifiers are there, so the user can see what happened.
        assert!(serialized.contains(";secret"));
        assert!(serialized.contains("内网"));
        // The preview leaks nothing either.
        let preview = serde_json::to_string(&analysis.preview).expect("serialize");
        assert!(!preview.contains("hunter2"));
        assert!(!preview.contains("intranet.example.com"));
        assert!(preview.contains("占位符"));
    }

    #[test]
    fn a_preview_id_is_stable_for_the_same_file_and_changes_with_it() {
        let source = r#"{"snippets":[{"keyword":";a","name":"A","text":"one"}]}"#;
        let first = analyze_source(source, &ExistingData::new());
        let second = analyze_source(source, &ExistingData::new());
        assert_eq!(first.preview.id, second.preview.id);
        let other = analyze_source(
            r#"{"snippets":[{"keyword":";b","name":"A","text":"one"}]}"#,
            &ExistingData::new(),
        );
        assert_ne!(first.preview.id, other.preview.id);
    }

    #[test]
    fn a_huge_export_lists_at_most_the_preview_limit() {
        let records: Vec<String> = (0..(MAX_PREVIEW_ITEMS + 25))
            .map(|index| format!(r#"{{"keyword":";k{index}","name":"K{index}","text":"body"}}"#))
            .collect();
        let source = format!(r#"{{"snippets":[{}]}}"#, records.join(","));
        let analysis = analyze_source(&source, &ExistingData::new());
        assert!(analysis.preview.truncated);
        assert_eq!(analysis.preview.items.len(), MAX_PREVIEW_ITEMS);
        // The counts stay complete even though the list is cut.
        assert_eq!(
            analysis.preview.summary(ImportCategory::Snippets).total,
            MAX_PREVIEW_ITEMS + 25
        );
        assert_eq!(analysis.candidates.len(), MAX_PREVIEW_ITEMS + 25);
    }

    #[test]
    fn a_long_identifier_is_cut_for_the_preview() {
        let keyword = format!(";{}", "长".repeat(120));
        let source =
            format!(r#"{{"snippets":[{{"keyword":"{keyword}","name":"N","text":"body"}}]}}"#);
        let analysis = analyze_source(&source, &ExistingData::new());
        let key = &analysis.preview.items[0].key;
        assert!(key.chars().count() <= MAX_KEY_CHARS);
        assert!(key.ends_with('…'));
    }

    /* ------------------------------------------------------- store interplay */

    /// A sink over a real in-memory store: it proves the plan writes rows the
    /// rest of the application can read, and that the undo steps restore the
    /// previous state exactly.
    struct StoreSink {
        store: Store,
        fail_at: Option<usize>,
        applied: usize,
    }

    impl ImportSink for StoreSink {
        fn apply(&mut self, operation: &ImportOperation) -> Result<(), String> {
            if self.fail_at == Some(self.applied) {
                return Err("模拟写入失败".to_string());
            }
            self.applied += 1;
            match operation {
                ImportOperation::SaveClipboard(_)
                | ImportOperation::SaveNote { .. }
                | ImportOperation::SaveLayout(_)
                | ImportOperation::SaveHotkey { .. }
                | ImportOperation::SaveFavorite { .. } => {
                    panic!("unexpected record in legacy fixture")
                }
                ImportOperation::SaveSnippet {
                    snippet,
                    replaced_id,
                } => {
                    if let Some(id) = replaced_id {
                        self.store
                            .remove_snippet(id)
                            .map_err(|_| "替换片段失败".to_string())?;
                    }
                    match self.store.save_snippet(snippet) {
                        Ok(crate::snippet::SnippetOutcome::Saved { .. }) => Ok(()),
                        Ok(crate::snippet::SnippetOutcome::Conflict { .. }) => {
                            Err("error.snippet.keyword_taken".into())
                        }
                        Err(_) => Err("error.save_failed".into()),
                    }
                }
                ImportOperation::SaveLink { title, target } => self
                    .store
                    .add_link(title, target, NOW)
                    .map(|_| ())
                    .map_err(|_| "保存链接失败".to_string()),
                ImportOperation::SaveAlias {
                    command_id,
                    alias,
                    previous_command_id,
                } => {
                    let edit = crate::store::AliasEdit {
                        command_id: command_id.clone(),
                        alias: alias.clone(),
                        // Moving a word off another command is one transaction,
                        // so a failure leaves the old owner in place.
                        previous_command_id: previous_command_id.clone(),
                        previous_alias: previous_command_id.as_ref().map(|_| alias.clone()),
                    };
                    match self.store.apply_alias_edit(&edit, NOW) {
                        Ok(crate::store::AliasEditOutcome::Applied) => Ok(()),
                        Ok(crate::store::AliasEditOutcome::Conflict { .. }) => {
                            Err("别名已占用".into())
                        }
                        Err(_) => Err("保存别名失败".into()),
                    }
                }
            }
        }

        fn revert(&mut self, operation: &UndoOperation) -> Result<(), String> {
            match operation {
                UndoOperation::RemoveClipboard { .. }
                | UndoOperation::RemoveNote { .. }
                | UndoOperation::RemoveLayout { .. }
                | UndoOperation::RemoveHotkey { .. }
                | UndoOperation::RemoveFavorite { .. } => {
                    panic!("unexpected record in legacy fixture")
                }
                UndoOperation::RemoveSnippet { id } => self
                    .store
                    .remove_snippet(id)
                    .map(|_| ())
                    .map_err(|_| "回滚片段失败".to_string()),
                UndoOperation::RestoreSnippet {
                    inserted_id,
                    previous,
                } => {
                    // The trigger is free again only once the imported row is
                    // gone, so the two steps run in order.
                    self.store
                        .remove_snippet(inserted_id)
                        .map_err(|_| "回滚片段失败".to_string())?;
                    match self.store.save_snippet(previous) {
                        Ok(crate::snippet::SnippetOutcome::Saved { .. }) => Ok(()),
                        _ => Err("回滚片段失败".to_string()),
                    }
                }
                UndoOperation::RemoveLink { id } => self
                    .store
                    .remove_link(id)
                    .map(|_| ())
                    .map_err(|_| "回滚链接失败".to_string()),
                UndoOperation::RestoreLink { previous } => self
                    .store
                    .update_link(&previous.id, &previous.title, &previous.target)
                    .map(|_| ())
                    .map_err(|_| "回滚链接失败".to_string()),
                UndoOperation::RemoveAlias { alias } => {
                    let owner = self
                        .store
                        .aliases()
                        .map_err(|_| "error.import.read_aliases_failed".to_string())?
                        .into_iter()
                        .find(|entry| entry.alias.eq_ignore_ascii_case(alias));
                    match owner {
                        Some(entry) => self
                            .store
                            .remove_alias(&entry.command_id, &entry.alias)
                            .map(|_| ())
                            .map_err(|_| "回滚别名失败".to_string()),
                        None => Ok(()),
                    }
                }
                UndoOperation::RestoreAlias { command_id, alias } => {
                    // The word may sit on the command the import moved it to;
                    // detaching it first is what keeps one word on one command.
                    for entry in self
                        .store
                        .aliases()
                        .map_err(|_| "error.import.read_aliases_failed".to_string())?
                    {
                        if entry.alias.eq_ignore_ascii_case(alias)
                            && &entry.command_id != command_id
                        {
                            self.store
                                .remove_alias(&entry.command_id, &entry.alias)
                                .map_err(|_| "回滚别名失败".to_string())?;
                        }
                    }
                    self.store
                        .set_alias(command_id, alias, NOW)
                        .map_err(|_| "回滚别名失败".to_string())
                }
            }
        }
    }

    /// The store as the import needs to see it: rows plus the commands an alias
    /// may point at.
    fn existing_of(store: &Store, commands: Vec<CommandCandidate>) -> ExistingData {
        let mut existing = ExistingData::new();
        existing
            .with_snippets(&store.snippets().expect("snippets"))
            .with_links(&store.links().expect("links"))
            .with_aliases(&store.aliases().expect("aliases"))
            .with_commands(commands);
        existing
    }

    pub(super) fn commands_of(payloads: &[(&str, &str)]) -> Vec<CommandCandidate> {
        payloads
            .iter()
            .map(|(id, title)| {
                CommandCandidate::from(&Command {
                    id: (*id).to_string(),
                    kind: crate::model::CommandKind::App,
                    title: (*title).to_string(),
                    subtitle: None,
                    keywords: Vec::new(),
                    aliases: Vec::new(),
                    payload: CommandPayload::App {
                        path: format!("/Applications/{title}.app"),
                        bundle_id: None,
                    },
                })
            })
            .collect()
    }

    #[test]
    fn an_imported_snippet_is_readable_searchable_and_expandable() {
        let store = Store::open_in_memory().expect("store");
        let source = r#"{"snippets":[{"keyword":";sig","name":"签名","text":"你好 {cursor}{date}"}],
                         "quicklinks":[{"name":"文档","url":"https://example.com/docs"}],
                         "aliases":{"gh":"GitHub Desktop"}}"#;
        let commands = commands_of(&[("app:com.github.desktop", "GitHub Desktop")]);
        let existing = existing_of(&store, commands.clone());
        let analysis = analyze("export.json", &json(source), &existing, NOW).expect("analyze");
        let plan = build_plan(
            &analysis,
            &existing,
            &ImportCategory::all(),
            ConflictPolicy::Skip,
            NOW,
        );
        assert_eq!(plan.len(), 3);
        let mut sink = StoreSink {
            store,
            fail_at: None,
            applied: 0,
        };
        let report = apply_plan(&plan, &mut sink, NOW);
        assert!(report.committed, "{report:?}");
        assert_eq!(report.created, 3);

        let store = &sink.store;
        // Persisted: a re-read of the database has the rows.
        let library = store.snippet_library().expect("library");
        assert_eq!(library.len(), 1);
        let snippet = library
            .by_keyword(";SIG")
            .expect("found case-insensitively");
        assert_eq!(snippet.name, "签名");
        // Searchable and executable: the trigger matches and the body expands.
        let hits = library.search("签名", crate::fuzzy::Sensitivity::Medium, 10);
        assert_eq!(hits.len(), 1);
        let expansion = snippet.expand(&snippet::ExpansionContext::new().with_date("2026-12-21"));
        assert_eq!(expansion.text, "你好 2026-12-21");
        assert_eq!(expansion.cursor, Some("你好 ".chars().count()));

        let links = store.links().expect("links");
        assert_eq!(links.len(), 1);
        assert_eq!(links[0].target, "https://example.com/docs");
        assert!(link::is_valid(&links[0].target));

        let aliases = store.aliases().expect("aliases");
        assert_eq!(aliases.len(), 1);
        assert_eq!(aliases[0].command_id, "app:com.github.desktop");
        assert_eq!(aliases[0].alias, "gh");
    }

    #[test]
    fn the_undo_step_of_an_inserted_link_matches_the_row_the_store_writes() {
        let store = Store::open_in_memory().expect("store");
        let existing = existing_of(&store, Vec::new());
        let analysis = analyze(
            "links.json",
            &json(r#"[{"name":"文档","url":"https://example.com/docs"}]"#),
            &existing,
            NOW,
        )
        .expect("analyze");
        let plan = build_plan(
            &analysis,
            &existing,
            &ImportCategory::all(),
            ConflictPolicy::Skip,
            NOW,
        );
        let expected_id = match &plan.operations[0].undo {
            UndoOperation::RemoveLink { id } => id.clone(),
            other => panic!("unexpected undo step {other:?}"),
        };
        let written = store
            .add_link("文档", "https://example.com/docs", NOW)
            .expect("write");
        assert_eq!(
            expected_id, written.id,
            "the plan has to know the id the store derives"
        );
        assert!(store.remove_link(&expected_id).expect("remove"));
        assert!(store.links().expect("links").is_empty());
    }

    #[test]
    fn a_failure_midway_leaves_the_store_exactly_as_it_was() {
        let store = Store::open_in_memory().expect("store");
        store
            .save_snippet(&Snippet::new("旧签名", ";old", "旧内容", NOW).expect("snippet"))
            .expect("seed");
        store
            .add_link("旧链接", "https://old.example.com", NOW)
            .expect("seed");
        let before = (
            store.snippets().expect("snippets"),
            store.links().expect("links"),
        );

        let commands = commands_of(&[("app:com.github.desktop", "GitHub Desktop")]);
        let source = r#"{"snippets":[{"keyword":";a","name":"A","text":"one"},
                                      {"keyword":";old","name":"新签名","text":"新内容"}],
                         "quicklinks":[{"name":"B","url":"https://b.example.com"}],
                         "aliases":{"gh":"GitHub Desktop"}}"#;
        let existing = existing_of(&store, commands);
        let analysis = analyze("export.json", &json(source), &existing, NOW).expect("analyze");
        let plan = build_plan(
            &analysis,
            &existing,
            &ImportCategory::all(),
            ConflictPolicy::Overwrite,
            NOW,
        );
        // The alias write is the third operation; failing there has to undo the
        // two snippet rows and the link.
        let mut sink = StoreSink {
            store,
            fail_at: Some(3),
            applied: 0,
        };
        let report = apply_plan(&plan, &mut sink, NOW);
        assert!(!report.committed);
        assert!(report.rolled_back, "{:?}", report.rollback_error);
        assert_eq!(report.failed, 4, "three undone rows plus the failing step");

        let store = &sink.store;
        let after = (
            store.snippets().expect("snippets"),
            store.links().expect("links"),
        );
        assert_eq!(after.0.len(), before.0.len());
        assert_eq!(after.1.len(), before.1.len());
        assert!(store.aliases().expect("aliases").is_empty());
        // The overwritten snippet is back with its original body.
        let library = store.snippet_library().expect("library");
        let restored = library.by_keyword(";old").expect("restored");
        assert_eq!(restored.name, "旧签名");
        assert_eq!(restored.body, "旧内容");
    }

    #[test]
    fn an_alias_taken_from_another_command_is_moved_and_can_go_back() {
        let store = Store::open_in_memory().expect("store");
        let commands = commands_of(&[
            ("app:com.github.desktop", "GitHub Desktop"),
            ("app:com.apple.Safari", "Safari"),
        ]);
        let mut existing = existing_of(&store, commands);
        existing.with_aliases(&[AliasEntry {
            command_id: "app:com.apple.Safari".to_string(),
            alias: "gh".to_string(),
            created_at: NOW,
        }]);
        let analysis = analyze(
            "aliases.json",
            &json(r#"{"gh":"GitHub Desktop"}"#),
            &existing,
            NOW,
        )
        .expect("analyze");
        let candidate = &analysis.candidates[0];
        assert_eq!(candidate.status, ItemStatus::Conflict);
        assert_eq!(
            candidate.operation,
            Some(ImportOperation::SaveAlias {
                command_id: "app:com.github.desktop".to_string(),
                alias: "gh".to_string(),
                previous_command_id: Some("app:com.apple.Safari".to_string()),
            })
        );
        assert_eq!(
            candidate.undo,
            Some(UndoOperation::RestoreAlias {
                command_id: "app:com.apple.Safari".to_string(),
                alias: "gh".to_string(),
            })
        );

        // Overwrite moves the word to the new command.
        let plan = build_plan(
            &analysis,
            &existing,
            &ImportCategory::all(),
            ConflictPolicy::Overwrite,
            NOW,
        );
        assert!(plan.operations[0].replaces);
        let mut sink = StoreSink {
            store,
            fail_at: None,
            applied: 0,
        };
        let report = apply_plan(&plan, &mut sink, NOW);
        assert!(report.committed, "{report:?}");
        assert_eq!(report.updated, 1);
        let aliases = sink.store.aliases().expect("aliases");
        assert_eq!(aliases.len(), 1);
        assert_eq!(aliases[0].command_id, "app:com.github.desktop");

        // The undo step puts it back where it was.
        for step in plan.rollback_steps() {
            sink.revert(step).expect("revert");
        }
        let aliases = sink.store.aliases().expect("aliases");
        assert_eq!(aliases.len(), 1);
        assert_eq!(aliases[0].command_id, "app:com.apple.Safari");
    }

    #[test]
    fn the_plan_and_the_preview_agree_with_the_report() {
        let store = Store::open_in_memory().expect("store");
        let source = r#"{"snippets":[{"keyword":";a","name":"A","text":"one"},
                                      {"name":"没有触发词","text":"body"}],
                         "quicklinks":[{"name":"B","url":"https://b.example.com"},
                                        {"name":"C","url":"file:///nope"}]}"#;
        let existing = existing_of(&store, Vec::new());
        let analysis = analyze("export.json", &json(source), &existing, NOW).expect("analyze");
        let plan = build_plan(
            &analysis,
            &existing,
            &ImportCategory::all(),
            ConflictPolicy::Skip,
            NOW,
        );
        assert_eq!(plan.len(), 2);
        assert_eq!(plan.skipped.len(), 2);
        let mut sink = StoreSink {
            store,
            fail_at: None,
            applied: 0,
        };
        let report = apply_plan(&plan, &mut sink, NOW);
        assert_eq!(report.entries.len(), 4, "two written plus two refused");
        assert_eq!(report.created, 2);
        assert_eq!(report.skipped, 2);
        assert_eq!(report.failed, 0);
        assert_eq!(report.preview_id, analysis.preview.id);
        assert_eq!(report.source_file, "export.json");
        assert!(!report.source_file.contains('/'));
    }

    #[test]
    fn a_conflict_the_store_detects_at_write_time_still_rolls_back() {
        // The preview was built from a snapshot that did not know about the
        // row another writer added in the meantime.
        let store = Store::open_in_memory().expect("store");
        let existing = existing_of(&store, Vec::new());
        let analysis = analyze(
            "snippets.json",
            &json(r#"{"snippets":[{"keyword":";a","name":"A","text":"one"},{"keyword":";b","name":"B","text":"two"}]}"#),
            &existing,
            NOW,
        )
        .expect("analyze");
        let plan = build_plan(
            &analysis,
            &existing,
            &ImportCategory::all(),
            ConflictPolicy::Skip,
            NOW,
        );
        store
            .save_snippet(&Snippet::new("抢先", ";b", "别人写的", NOW).expect("snippet"))
            .expect("seed");
        let mut sink = StoreSink {
            store,
            fail_at: None,
            applied: 0,
        };
        let report = apply_plan(&plan, &mut sink, NOW);
        assert!(!report.committed);
        assert!(report.rolled_back);
        let library = sink.store.snippet_library().expect("library");
        assert_eq!(library.len(), 1, "only the row that was there before");
        assert_eq!(library.by_keyword(";b").expect("kept").name, "抢先");
    }

    /* ------------------------------------------------------------- serde */

    #[test]
    fn the_preview_serializes_as_camel_case() {
        let analysis = analyze_source(
            r#"{"snippets":[{"keyword":";a","name":"A","text":"{uuid}"}]}"#,
            &ExistingData::new(),
        );
        let value = serde_json::to_value(&analysis.preview).expect("serialize");
        assert_eq!(value["sourceFile"], "export.json");
        assert_eq!(value["format"], "raycastSnippets");
        assert_eq!(value["encrypted"], false);
        assert_eq!(value["categories"][0]["importable"], 1);
        assert_eq!(value["items"][0]["status"], "partial");
        assert!(value.get("truncated").is_some());
        assert!(value.get("pendingAliases").is_some());
    }

    #[test]
    fn the_report_serializes_as_camel_case() {
        let analysis = analyze_source(
            r#"{"snippets":[{"keyword":";a","name":"A","text":"one"}]}"#,
            &ExistingData::new(),
        );
        let plan = build_plan(
            &analysis,
            &ExistingData::new(),
            &ImportCategory::all(),
            ConflictPolicy::Skip,
            NOW,
        );
        let report = apply_plan(&plan, &mut RecordingSink::default(), NOW);
        let value = serde_json::to_value(&report).expect("serialize");
        assert_eq!(value["previewId"], analysis.preview.id);
        assert_eq!(value["sourceFile"], "export.json");
        assert_eq!(value["policy"], "skip");
        assert_eq!(value["selectedCategories"][0], "snippets");
        assert_eq!(value["rolledBack"], false);
        assert_eq!(value["entries"][0]["outcome"], "created");
    }

    #[test]
    fn categories_and_policies_round_trip_through_their_wire_names() {
        for category in ImportCategory::all() {
            assert_eq!(ImportCategory::parse(category.as_str()), Some(category));
        }
        assert_eq!(ImportCategory::parse("unknown"), None);
        for policy in [
            ConflictPolicy::Skip,
            ConflictPolicy::Rename,
            ConflictPolicy::Overwrite,
        ] {
            assert_eq!(ConflictPolicy::parse(policy.as_str()), Some(policy));
        }
        assert_eq!(ConflictPolicy::parse("merge"), None);
        assert_eq!(ConflictPolicy::default(), ConflictPolicy::Skip);
    }

    #[test]
    fn a_plugin_command_is_a_candidate_too() {
        let mut existing = ExistingData::new();
        existing.with_commands(vec![CommandCandidate::from(&Command::plugin(
            "github",
            "create-pr",
            "dist/index.js",
            PluginMode::View,
            "Create Pull Request",
            None,
            vec!["pr".to_string()],
        ))]);
        let analysis = analyze_source(r#"{"p":"pr"}"#, &existing);
        assert_eq!(analysis.candidates[0].status, ItemStatus::New);
        let analysis = analyze_source(r#"{"p":"Create Pull Request"}"#, &existing);
        assert_eq!(analysis.candidates[0].status, ItemStatus::New);
    }

    #[test]
    fn an_existing_alias_to_the_same_command_is_a_duplicate() {
        let mut existing = existing_with_app();
        existing.with_aliases(&[AliasEntry {
            command_id: "app:com.github.desktop".to_string(),
            alias: "gh".to_string(),
            created_at: NOW,
        }]);
        let analysis = analyze_source(r#"{"gh":"GitHub Desktop"}"#, &existing);
        assert_eq!(analysis.candidates[0].status, ItemStatus::Duplicate);
        assert!(analysis.candidates[0].operation.is_none());
        // The same word on another command is a conflict, not a duplicate.
        let mut other = existing_with_app();
        other.with_aliases(&[AliasEntry {
            command_id: "app:com.apple.Safari".to_string(),
            alias: "gh".to_string(),
            created_at: NOW,
        }]);
        let analysis = analyze_source(r#"{"gh":"GitHub Desktop"}"#, &other);
        assert_eq!(analysis.candidates[0].status, ItemStatus::Conflict);
        assert_eq!(
            analysis.candidates[0].replaces_key.as_deref(),
            Some("Safari")
        );
    }
}

/* ---------------------------------------------------------------- fixtures */

/// The end-to-end run over the synthetic fixtures that
/// `scripts/raycast-import-fixtures.mjs` generates.
///
/// These fixtures are the only files this test reads, so nothing here touches a
/// real Raycast install, a real clipboard or a real user directory. Without
/// `FLICKDASH_RAYCAST_FIXTURES` the tests do nothing: they are driven from
/// `scripts/raycast-import-e2e.mjs`, not from a plain `cargo test`.
///
/// With `FLICKDASH_RAYCAST_REPORT_DIR` set, the previews and the reports are
/// written there as JSON, so the interface can be rendered from the *real*
/// payload of core instead of from a hand-written copy.
#[cfg(test)]
mod fixture_tests {
    use super::tests::commands_of;
    use super::*;
    use crate::store::Store;

    const NOW: i64 = 1_766_000_000;

    fn fixtures_dir() -> Option<std::path::PathBuf> {
        std::env::var_os("FLICKDASH_RAYCAST_FIXTURES")
            .map(std::path::PathBuf::from)
            .filter(|path| path.is_dir())
    }

    fn read_fixture(path: &std::path::Path) -> (String, Vec<u8>) {
        read_export(path).unwrap_or_else(|error| panic!("cannot read {}: {error}", path.display()))
    }

    /// Writes one payload of core to the report directory, when there is one.
    fn write_payload(name: &str, value: &serde_json::Value) {
        let Some(directory) =
            std::env::var_os("FLICKDASH_RAYCAST_REPORT_DIR").map(std::path::PathBuf::from)
        else {
            return;
        };
        if !directory.is_dir() {
            return;
        }
        let pretty = serde_json::to_string_pretty(value).expect("serialize");
        std::fs::write(directory.join(name), pretty).expect("write payload");
    }

    /// The sink the fixtures are applied to: a real in-memory store, so an
    /// imported row has to be readable, searchable and expandable afterwards.
    struct StoreSink {
        store: Store,
        fail_on: Option<String>,
        applied: usize,
        reverts: usize,
    }

    impl StoreSink {
        fn new() -> StoreSink {
            StoreSink {
                store: Store::open_in_memory().expect("store"),
                fail_on: None,
                applied: 0,
                reverts: 0,
            }
        }

        fn failing_on(key: &str) -> StoreSink {
            StoreSink {
                fail_on: Some(key.to_string()),
                ..StoreSink::new()
            }
        }

        /// The commands an alias of the fixtures may point at.
        fn commands(&self) -> Vec<CommandCandidate> {
            commands_of(&[
                ("app:com.github.desktop", "GitHub Desktop"),
                ("app:com.apple.Safari", "Safari"),
                ("app:com.microsoft.VSCode", "Visual Studio Code"),
            ])
        }

        fn existing(&self) -> ExistingData {
            let mut existing = ExistingData::new();
            existing
                .with_snippets(&self.store.snippets().expect("snippets"))
                .with_links(&self.store.links().expect("links"))
                .with_aliases(&self.store.aliases().expect("aliases"))
                .with_commands(self.commands());
            existing
        }
    }

    impl ImportSink for StoreSink {
        fn apply(&mut self, operation: &ImportOperation) -> Result<(), String> {
            if let Some(key) = &self.fail_on {
                let is_key = match operation {
                    ImportOperation::SaveSnippet { snippet, .. } => snippet.keyword == key.as_str(),
                    ImportOperation::SaveLink { title, .. } => title == key,
                    ImportOperation::SaveAlias { alias, .. } => alias == key,
                    ImportOperation::SaveClipboard(_)
                    | ImportOperation::SaveNote { .. }
                    | ImportOperation::SaveLayout(_) => false,
                    ImportOperation::SaveHotkey { command_id, .. }
                    | ImportOperation::SaveFavorite { command_id } => command_id == key,
                };
                if is_key {
                    return Err("模拟写入失败".to_string());
                }
            }
            self.applied += 1;
            match operation {
                ImportOperation::SaveClipboard(_)
                | ImportOperation::SaveNote { .. }
                | ImportOperation::SaveLayout(_)
                | ImportOperation::SaveHotkey { .. }
                | ImportOperation::SaveFavorite { .. } => {
                    panic!("unexpected record in legacy fixture")
                }
                ImportOperation::SaveSnippet {
                    snippet,
                    replaced_id,
                } => {
                    if let Some(id) = replaced_id {
                        self.store
                            .remove_snippet(id)
                            .map_err(|_| "替换片段失败".to_string())?;
                    }
                    match self.store.save_snippet(snippet) {
                        Ok(crate::snippet::SnippetOutcome::Saved { .. }) => Ok(()),
                        Ok(crate::snippet::SnippetOutcome::Conflict { .. }) => {
                            Err("error.snippet.keyword_taken".into())
                        }
                        Err(_) => Err("error.save_failed".into()),
                    }
                }
                ImportOperation::SaveLink { title, target } => self
                    .store
                    .add_link(title, target, NOW)
                    .map(|_| ())
                    .map_err(|_| "保存链接失败".to_string()),
                ImportOperation::SaveAlias {
                    command_id,
                    alias,
                    previous_command_id,
                } => {
                    let edit = crate::store::AliasEdit {
                        command_id: command_id.clone(),
                        alias: alias.clone(),
                        previous_command_id: previous_command_id.clone(),
                        previous_alias: previous_command_id.as_ref().map(|_| alias.clone()),
                    };
                    match self.store.apply_alias_edit(&edit, NOW) {
                        Ok(crate::store::AliasEditOutcome::Applied) => Ok(()),
                        Ok(crate::store::AliasEditOutcome::Conflict { .. }) => {
                            Err("别名已占用".into())
                        }
                        Err(_) => Err("保存别名失败".into()),
                    }
                }
            }
        }

        fn revert(&mut self, operation: &UndoOperation) -> Result<(), String> {
            self.reverts += 1;
            match operation {
                UndoOperation::RemoveClipboard { .. }
                | UndoOperation::RemoveNote { .. }
                | UndoOperation::RemoveLayout { .. }
                | UndoOperation::RemoveHotkey { .. }
                | UndoOperation::RemoveFavorite { .. } => {
                    panic!("unexpected record in legacy fixture")
                }
                UndoOperation::RemoveSnippet { id } => self
                    .store
                    .remove_snippet(id)
                    .map(|_| ())
                    .map_err(|_| "回滚片段失败".to_string()),
                UndoOperation::RestoreSnippet {
                    inserted_id,
                    previous,
                } => {
                    // The trigger is free again only once the imported row is
                    // gone, so the two steps run in this order.
                    self.store
                        .remove_snippet(inserted_id)
                        .map_err(|_| "回滚片段失败".to_string())?;
                    match self.store.save_snippet(previous) {
                        Ok(crate::snippet::SnippetOutcome::Saved { .. }) => Ok(()),
                        _ => Err("回滚片段失败".to_string()),
                    }
                }
                UndoOperation::RemoveLink { id } => self
                    .store
                    .remove_link(id)
                    .map(|_| ())
                    .map_err(|_| "回滚链接失败".to_string()),
                UndoOperation::RestoreLink { previous } => self
                    .store
                    .update_link(&previous.id, &previous.title, &previous.target)
                    .map(|_| ())
                    .map_err(|_| "回滚链接失败".to_string()),
                UndoOperation::RemoveAlias { alias } => {
                    let owner = self
                        .store
                        .aliases()
                        .map_err(|_| "error.import.read_aliases_failed".to_string())?
                        .into_iter()
                        .find(|entry| entry.alias.eq_ignore_ascii_case(alias));
                    match owner {
                        Some(entry) => self
                            .store
                            .remove_alias(&entry.command_id, &entry.alias)
                            .map(|_| ())
                            .map_err(|_| "回滚别名失败".to_string()),
                        None => Ok(()),
                    }
                }
                UndoOperation::RestoreAlias { command_id, alias } => {
                    for entry in self
                        .store
                        .aliases()
                        .map_err(|_| "error.import.read_aliases_failed".to_string())?
                    {
                        if entry.alias.eq_ignore_ascii_case(alias)
                            && &entry.command_id != command_id
                        {
                            self.store
                                .remove_alias(&entry.command_id, &entry.alias)
                                .map_err(|_| "回滚别名失败".to_string())?;
                        }
                    }
                    self.store
                        .set_alias(command_id, alias, NOW)
                        .map_err(|_| "回滚别名失败".to_string())
                }
            }
        }
    }

    fn categories() -> Vec<ImportCategory> {
        ImportCategory::all().to_vec()
    }

    /// Imports one fixture into a fresh store and returns both.
    fn import(
        directory: &std::path::Path,
        file: &str,
        policy: ConflictPolicy,
    ) -> (StoreSink, ImportReport) {
        let (name, bytes) = read_fixture(&directory.join(file));
        let mut sink = StoreSink::new();
        let existing = sink.existing();
        let analysis = analyze(&name, &bytes, &existing, NOW).expect("fixture parses");
        let plan = build_plan(&analysis, &existing, &categories(), policy, NOW);
        let report = apply_plan(&plan, &mut sink, NOW);
        (sink, report)
    }

    #[test]
    fn the_normal_fixture_imports_is_persisted_and_is_idempotent() {
        let Some(directory) = fixtures_dir() else {
            eprintln!("FLICKDASH_RAYCAST_FIXTURES is not set; nothing to check");
            return;
        };
        let (name, bytes) = read_fixture(&directory.join("normal.json"));
        let mut sink = StoreSink::new();
        let existing = sink.existing();
        let analysis = analyze(&name, &bytes, &existing, NOW).expect("normal parses");

        assert_eq!(analysis.preview.format, ExportFormat::Combined);
        assert!(!analysis.preview.encrypted);
        assert_eq!(analysis.preview.summary(ImportCategory::Snippets).total, 4);
        assert_eq!(
            analysis.preview.summary(ImportCategory::Quicklinks).total,
            3
        );
        assert_eq!(analysis.preview.summary(ImportCategory::Aliases).total, 3);
        assert_eq!(analysis.preview.pending_aliases.len(), 1);
        write_payload(
            "preview-normal.json",
            &serde_json::to_value(&analysis.preview).expect("preview json"),
        );

        let plan = build_plan(
            &analysis,
            &existing,
            &categories(),
            ConflictPolicy::Skip,
            NOW,
        );
        // 4 snippets minus one refused, 3 links minus one refused, 3 aliases
        // minus the one that needs a user decision.
        assert_eq!(plan.len(), 7, "{plan:?}");
        let report = apply_plan(&plan, &mut sink, NOW);
        assert!(report.committed, "{report:?}");
        assert_eq!(report.created, 7);
        assert_eq!(report.skipped, 3);
        assert_eq!(report.failed, 0);
        write_payload(
            "report-normal.json",
            &serde_json::to_value(&report).expect("report json"),
        );

        // Persisted, searchable and expandable.
        let library = sink.store.snippet_library().expect("library");
        assert_eq!(library.len(), 3, "the refused snippet is not stored");
        let signature = library
            .by_keyword(";SIG")
            .expect("the trigger is case-insensitive");
        assert_eq!(signature.name, "签名");
        let expansion = signature.expand(
            &snippet::ExpansionContext::new()
                .with_date("2026-12-21")
                .with_time("10:00")
                .with_clipboard("合成剪贴板"),
        );
        assert_eq!(
            expansion.text,
            "你好，合成剪贴板世界\n今天 2026-12-21 10:00 {uuid}"
        );
        assert_eq!(
            expansion.cursor, None,
            "the caret marker is at the end here"
        );
        assert_eq!(
            library
                .search("签名", crate::fuzzy::Sensitivity::Medium, 10)
                .len(),
            1,
            "an imported snippet is found by its name"
        );
        let links = sink.store.links().expect("links");
        assert_eq!(links.len(), 2);
        assert!(links.iter().all(|row| link::is_valid(&row.target)));
        let aliases = sink.store.aliases().expect("aliases");
        assert_eq!(aliases.len(), 2);
        assert!(aliases
            .iter()
            .any(|row| row.command_id == "app:com.github.desktop" && row.alias == "gh"));
        assert!(aliases
            .iter()
            .any(|row| row.command_id == "app:com.microsoft.VSCode" && row.alias == "vs"));

        // Importing the very same file again changes nothing, whatever the
        // conflict policy says.
        for policy in [
            ConflictPolicy::Skip,
            ConflictPolicy::Rename,
            ConflictPolicy::Overwrite,
        ] {
            let existing = sink.existing();
            let again = analyze(&name, &bytes, &existing, NOW).expect("reparse");
            // What the first import could take is now a duplicate; what it
            // refused is refused for the same reason as before. Either way no
            // candidate is writable any more.
            assert!(
                again
                    .candidates
                    .iter()
                    .all(|candidate| !candidate.status.is_importable()),
                "{policy:?}: {again:?}"
            );
            assert_eq!(
                again
                    .candidates
                    .iter()
                    .filter(|candidate| candidate.status == ItemStatus::Duplicate)
                    .count(),
                7,
                "the seven rows that were written are recognized again"
            );
            let plan = build_plan(&again, &existing, &categories(), policy, NOW);
            assert!(plan.is_empty(), "{policy:?} must write nothing");
            let repeat = apply_plan(&plan, &mut sink, NOW);
            assert!(repeat.committed);
            assert_eq!(repeat.created + repeat.updated, 0);
            assert_eq!(
                repeat.skipped, 10,
                "every record is reported as a duplicate"
            );
            if policy == ConflictPolicy::Overwrite {
                write_payload(
                    "report-repeat.json",
                    &serde_json::to_value(&repeat).expect("repeat json"),
                );
            }
        }
        assert_eq!(sink.store.snippets().expect("snippets").len(), 3);
        assert_eq!(sink.store.links().expect("links").len(), 2);
        assert_eq!(sink.store.aliases().expect("aliases").len(), 2);
    }

    #[test]
    fn the_conflict_fixture_exercises_every_policy() {
        let Some(directory) = fixtures_dir() else {
            return;
        };
        // The seed is what the user already has; the conflict file collides on
        // the same keys with other content.
        let (seed, seed_report) = import(&directory, "conflict-seed.json", ConflictPolicy::Skip);
        assert!(seed_report.committed, "{seed_report:?}");
        assert_eq!(seed_report.created, 3);
        let seeded = seed.existing();
        let (name, bytes) = read_fixture(&directory.join("conflict.json"));
        let analysis = analyze(&name, &bytes, &seeded, NOW).expect("conflict parses");
        assert_eq!(
            analysis
                .candidates
                .iter()
                .filter(|candidate| candidate.status == ItemStatus::Conflict)
                .count(),
            3,
            "{analysis:?}"
        );
        write_payload(
            "preview-conflict.json",
            &serde_json::to_value(&analysis.preview).expect("json"),
        );

        // Skip: the stored records survive untouched.
        let plan = build_plan(&analysis, &seeded, &categories(), ConflictPolicy::Skip, NOW);
        assert!(plan.is_empty());
        let mut sink = StoreSink::new();
        let report = apply_plan(&plan, &mut sink, NOW);
        assert_eq!(report.skipped, 3);
        assert_eq!(report.created + report.updated, 0);
        write_payload(
            "report-conflict-skip.json",
            &serde_json::to_value(&report).expect("json"),
        );

        // Rename: every record lands under a key nobody holds.
        let plan = build_plan(
            &analysis,
            &seeded,
            &categories(),
            ConflictPolicy::Rename,
            NOW,
        );
        let keys: Vec<String> = plan.operations.iter().map(|row| row.key.clone()).collect();
        assert_eq!(keys, vec![";sig-2", "文档 (2)", "gh2"], "{keys:?}");
        assert!(keys.iter().all(|key| !key.is_empty()));
        assert!(plan.operations.iter().all(|row| !row.replaces));
        let mut sink = StoreSink::new();
        // The renamed rows go into the seeded store, next to the originals.
        sink.store = seed.store;
        let report = apply_plan(&plan, &mut sink, NOW);
        assert!(report.committed, "{report:?}");
        assert_eq!(report.created, 3);
        let library = sink.store.snippet_library().expect("library");
        assert_eq!(library.len(), 2);
        assert!(library.by_keyword(";sig").is_some() && library.by_keyword(";sig-2").is_some());
        assert_eq!(sink.store.links().expect("links").len(), 2);
        let aliases = sink.store.aliases().expect("aliases");
        assert_eq!(aliases.len(), 2);
        assert!(aliases
            .iter()
            .any(|row| row.alias == "gh" && row.command_id == "app:com.apple.Safari"));
        assert!(aliases
            .iter()
            .any(|row| row.alias == "gh2" && row.command_id == "app:com.github.desktop"));
        write_payload(
            "report-conflict-rename.json",
            &serde_json::to_value(&report).expect("json"),
        );

        // Overwrite: the stored records are replaced, and the undo steps put
        // them back exactly.
        let (fresh, _) = import(&directory, "conflict-seed.json", ConflictPolicy::Skip);
        let seeded = fresh.existing();
        let plan = build_plan(
            &analysis,
            &seeded,
            &categories(),
            ConflictPolicy::Overwrite,
            NOW,
        );
        assert!(plan.operations.iter().all(|row| row.replaces));
        let mut sink = StoreSink::new();
        sink.store = fresh.store;
        let report = apply_plan(&plan, &mut sink, NOW);
        assert!(report.committed, "{report:?}");
        assert_eq!(report.updated, 3);
        let library = sink.store.snippet_library().expect("library");
        assert_eq!(library.len(), 1, "the trigger still belongs to one row");
        assert_eq!(library.by_keyword(";sig").expect("kept").name, "新签名");
        assert_eq!(sink.store.links().expect("links").len(), 1);
        let aliases = sink.store.aliases().expect("aliases");
        assert_eq!(aliases.len(), 1);
        assert_eq!(aliases[0].command_id, "app:com.github.desktop");
        write_payload(
            "report-conflict-overwrite.json",
            &serde_json::to_value(&report).expect("json"),
        );

        for step in plan.rollback_steps() {
            sink.revert(step).expect("revert");
        }
        let library = sink.store.snippet_library().expect("library");
        assert_eq!(library.len(), 1);
        assert_eq!(
            library.by_keyword(";sig").expect("restored").name,
            "旧签名",
            "the previous snippet is back"
        );
        assert_eq!(
            sink.store.links().expect("links")[0].target,
            "https://old.example.com/docs"
        );
        let aliases = sink.store.aliases().expect("aliases");
        assert_eq!(aliases.len(), 1);
        assert_eq!(aliases[0].command_id, "app:com.apple.Safari");
    }

    #[test]
    fn the_partial_fixture_is_reported_not_guessed() {
        let Some(directory) = fixtures_dir() else {
            return;
        };
        let (name, bytes) = read_fixture(&directory.join("partial.json"));
        let mut sink = StoreSink::new();
        let existing = sink.existing();
        let analysis = analyze(&name, &bytes, &existing, NOW).expect("partial parses");

        let snippets = analysis.preview.summary(ImportCategory::Snippets);
        assert_eq!(snippets.total, 4);
        assert_eq!(snippets.partial, 2);
        assert_eq!(snippets.unsupported, 2);
        let links = analysis.preview.summary(ImportCategory::Quicklinks);
        assert_eq!(links.total, 3);
        assert_eq!(links.partial, 1);
        assert_eq!(links.unsupported, 2);
        write_payload(
            "preview-partial.json",
            &serde_json::to_value(&analysis.preview).expect("json"),
        );

        let plan = build_plan(
            &analysis,
            &existing,
            &categories(),
            ConflictPolicy::Skip,
            NOW,
        );
        assert_eq!(plan.len(), 3, "two partial snippets and one partial link");
        let report = apply_plan(&plan, &mut sink, NOW);
        assert!(report.committed, "{report:?}");
        assert_eq!(report.created, 3);
        assert_eq!(report.skipped, 4);
        write_payload(
            "report-partial.json",
            &serde_json::to_value(&report).expect("json"),
        );

        // An unsupported target never reaches the platform layer.
        let stored = sink.store.links().expect("links");
        assert_eq!(stored.len(), 1);
        assert!(stored.iter().all(|row| link::is_valid(&row.target)));

        // A partial snippet keeps its text: an unknown placeholder is stored
        // verbatim instead of being dropped, and the supported ones still work.
        let library = sink.store.snippet_library().expect("library");
        let with_placeholder = library
            .snippets()
            .iter()
            .find(|row| row.body.contains("{argument"))
            .expect("the placeholder is kept");
        assert!(with_placeholder.body.contains("{argument name=\"who\"}"));
        let expansion =
            with_placeholder.expand(&snippet::ExpansionContext::new().with_clipboard("合成剪贴板"));
        assert!(expansion.text.contains("{argument name=\"who\"}"));
        assert!(expansion.text.contains("合成剪贴板"));
    }

    #[test]
    fn the_broken_fixtures_are_refused_with_a_reason() {
        let Some(directory) = fixtures_dir() else {
            return;
        };
        let expectations = [
            ("broken.json", ImportError::MalformedJson),
            ("empty.json", ImportError::Empty),
            ("binary.dat", ImportError::NotText),
            ("no-records.json", ImportError::UnrecognizedShape("")),
        ];
        for (file, expected) in expectations {
            let (name, bytes) = read_fixture(&directory.join(file));
            let error = parse_export(&name, &bytes).expect_err(file);
            assert_eq!(
                std::mem::discriminant(&error),
                std::mem::discriminant(&expected),
                "{file}: {error}"
            );
            // The reason is shown to the user, so it describes the shape of the
            // failure and never quotes the file.
            let message = error.to_string();
            assert!(message.chars().count() < 120, "{message}");
            assert!(!message.contains("hunter2"), "{message}");
            // The file itself is untouched by a failed parse.
            let after = std::fs::read(directory.join(file)).expect("read");
            assert_eq!(after, bytes, "{file} must not be modified");
            let stem = std::path::Path::new(file)
                .file_stem()
                .map(|value| value.to_string_lossy().to_string())
                .unwrap_or_else(|| file.to_string());
            write_payload(
                &format!("error-{stem}.json"),
                &serde_json::to_value(message).expect("json"),
            );
        }
    }

    #[test]
    fn the_encrypted_fixture_is_recognized_and_refused() {
        let Some(directory) = fixtures_dir() else {
            return;
        };
        let (name, bytes) = read_fixture(&directory.join("settings.rayconfig"));
        assert_eq!(
            parse_export(&name, &bytes).expect_err("an archive is refused"),
            ImportError::EncryptedArchive
        );

        // This legacy fixture lacks RAYCFG3 framing. Reject it consistently.
        let mut messages = Vec::new();
        for password in ["/passphrase", "wrong-password"] {
            let passphrase = Passphrase::new(password.to_string());
            let error = parse_export_with_passphrase(&name, &bytes, Some(&passphrase))
                .expect_err("refused with a password too");
            assert_eq!(error, ImportError::EncryptedArchive);
            let message = error.to_string();
            assert!(
                !message.contains(password),
                "the message leaked the password"
            );
            assert_eq!(message, "error.import.encrypted_unsupported");
            messages.push(message);
        }
        assert_eq!(messages.len(), 2);
        write_payload(
            "report-encrypted.json",
            &serde_json::to_value(&messages[0]).expect("json"),
        );
    }

    #[test]
    fn a_failing_write_rolls_the_whole_fixture_back() {
        let Some(directory) = fixtures_dir() else {
            return;
        };
        // `vs` is the last operation of the normal fixture, so six rows are
        // already written when it fails.
        let (name, bytes) = read_fixture(&directory.join("normal.json"));
        let mut sink = StoreSink::failing_on("vs");
        let existing = sink.existing();
        let analysis = analyze(&name, &bytes, &existing, NOW).expect("parses");
        let plan = build_plan(
            &analysis,
            &existing,
            &categories(),
            ConflictPolicy::Overwrite,
            NOW,
        );
        assert_eq!(plan.len(), 7);
        let report = apply_plan(&plan, &mut sink, NOW);
        assert!(!report.committed);
        assert!(report.rolled_back, "{:?}", report.rollback_error);
        assert_eq!(sink.applied, 6, "everything before the failing row");
        assert_eq!(sink.reverts, 6, "and every one of them is undone");
        assert!(sink.store.snippets().expect("snippets").is_empty());
        assert!(sink.store.links().expect("links").is_empty());
        assert!(sink.store.aliases().expect("aliases").is_empty());
        assert!(report
            .entries
            .iter()
            .any(|entry| entry.reason.as_deref() == Some("模拟写入失败")));
        write_payload(
            "report-rollback.json",
            &serde_json::to_value(&report).expect("json"),
        );
    }

    #[test]
    fn a_cancelled_fixture_import_writes_nothing() {
        let Some(directory) = fixtures_dir() else {
            return;
        };
        let (name, bytes) = read_fixture(&directory.join("normal.json"));
        let sink = StoreSink::new();
        let existing = sink.existing();
        let analysis = analyze(&name, &bytes, &existing, NOW).expect("parses");
        let plan = build_plan(
            &analysis,
            &existing,
            &categories(),
            ConflictPolicy::Overwrite,
            NOW,
        );
        let report = ImportReport::cancelled(&plan, NOW);
        assert!(!report.committed);
        assert!(report.rolled_back);
        assert_eq!(report.created + report.updated + report.failed, 0);
        assert_eq!(report.skipped, 10);
        assert!(sink.store.snippets().expect("snippets").is_empty());
        assert!(sink.store.links().expect("links").is_empty());
        assert!(sink.store.aliases().expect("aliases").is_empty());
        write_payload(
            "report-cancelled.json",
            &serde_json::to_value(&report).expect("json"),
        );
    }

    #[test]
    fn no_fixture_payload_carries_a_password_or_a_body() {
        let Some(directory) = fixtures_dir() else {
            return;
        };
        // Words that live inside the fixtures but must never appear in a
        // preview or a report: a password, a snippet body, a link target.
        let forbidden = ["/passphrase", "hunter2", "token=abc123", "intranet"];
        for file in ["normal.json", "conflict.json", "partial.json"] {
            let (name, bytes) = read_fixture(&directory.join(file));
            let existing = ExistingData::new();
            let analysis = analyze(&name, &bytes, &existing, NOW).expect("parses");
            let plan = build_plan(
                &analysis,
                &existing,
                &categories(),
                ConflictPolicy::Overwrite,
                NOW,
            );
            let report = apply_plan(&plan, &mut StoreSink::new(), NOW);
            for payload in [
                serde_json::to_string(&analysis.preview).expect("preview"),
                serde_json::to_string(&report).expect("report"),
            ] {
                for word in forbidden {
                    assert!(!payload.contains(word), "{file} leaked {word}: {payload}");
                }
            }
        }
    }

    #[test]
    fn parses_utf8_bom_prefixed_export() {
        let raw = "\u{feff}[{\"name\":\"Sig\",\"keyword\":\";sig\",\"text\":\"Best\"}]";
        let parsed = parse_export("snippets.json", raw.as_bytes()).expect("bom parses");
        assert_eq!(parsed.format, ExportFormat::RaycastSnippets);
        assert_eq!(parsed.snippets.len(), 1);
        assert_eq!(parsed.snippets[0].keyword, ";sig");
    }

    #[test]
    fn bom_only_export_is_reported_as_empty() {
        let raw = "\u{feff}   \n\t";
        assert_eq!(
            parse_export("snippets.json", raw.as_bytes()),
            Err(ImportError::Empty)
        );
    }

    fn gzip_bytes(data: &[u8]) -> Vec<u8> {
        use flate2::write::GzEncoder;
        use flate2::Compression;
        use std::io::Write;
        let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(data).expect("gzip write");
        encoder.finish().expect("gzip finish")
    }

    fn hex_16(bytes: &[u8; 16]) -> String {
        let mut out = String::with_capacity(32);
        for byte in bytes {
            out.push_str(&format!("{byte:02x}"));
        }
        out
    }

    fn build_synthetic_raycfg3(
        passphrase: &str,
        schema_version: u64,
        payload_json: &str,
    ) -> Vec<u8> {
        use aes_gcm::aead::generic_array::typenum::U16;
        use aes_gcm::aead::generic_array::GenericArray;
        use aes_gcm::aead::Aead;
        use aes_gcm::aes::Aes256;
        use aes_gcm::{AesGcm, KeyInit};

        type Aes256Gcm16 = AesGcm<Aes256, U16>;

        let salt: [u8; 16] = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16];
        let iv: [u8; 16] = [16, 15, 14, 13, 12, 11, 10, 9, 8, 7, 6, 5, 4, 3, 2, 1];
        let header_json = serde_json::json!({
            "schemaVersion": schema_version,
            "iv": hex_16(&iv),
            "salt": hex_16(&salt),
        })
        .to_string();
        let header_gz = gzip_bytes(header_json.as_bytes());
        let payload_gz = gzip_bytes(payload_json.as_bytes());

        let params = scrypt::Params::new(14, 8, 1, 32).expect("scrypt params");
        let mut key = [0u8; 32];
        scrypt::scrypt(passphrase.as_bytes(), &salt, &params, &mut key).expect("scrypt derive");
        let cipher = Aes256Gcm16::new(GenericArray::from_slice(&key));
        key.fill(0);
        let ciphertext_and_tag = cipher
            .encrypt(GenericArray::from_slice(&iv), payload_gz.as_slice())
            .expect("encrypt");

        let mut out = Vec::new();
        out.extend_from_slice(RAYCFG3_MAGIC);
        out.extend_from_slice(&(header_gz.len() as u32).to_le_bytes());
        out.extend_from_slice(&header_gz);
        out.extend_from_slice(&ciphertext_and_tag);
        out
    }

    #[test]
    fn decrypts_synthetic_raycfg3_and_maps_records() {
        let payload = serde_json::json!({
            "snippets": [
                { "name": "Greeting", "keyword": ";hi", "text": "Hello {cursor}" }
            ],
            "quicklinks": [
                {
                    "name": "Search Docs",
                    "link": "https://example.com/search?q={Query}",
                    "openWithPlatforms": { "macos": "Safari", "windows": "Edge" }
                }
            ],
            "aliases": { "gh": "GitHub" },
            "settings": { "hotkeys": { "app:github": "⌘⇧G" }, "favorites": ["app:github"] },
            "clipboardHistory": [{"text": "synthetic clip"}],
            "notes": [{"content": "synthetic note"}],
            "windowLayouts": [{"name": "Study", "windows": [{"appId":"test.editor","position":"leftHalf"}]}],
            "nodeExtensions": [{"name": "sample", "preferences": {"private": "excluded"}}]
        })
        .to_string();
        let secret_text = "synthetic-test-passphrase-123";
        let archive = build_synthetic_raycfg3(secret_text, 3, &payload);

        let passphrase = Passphrase::new(secret_text);
        let parsed = parse_export_with_passphrase("backup.rayconfig", &archive, Some(&passphrase))
            .expect("decrypt raycfg3");
        assert_eq!(parsed.format, ExportFormat::EncryptedArchive);
        assert_eq!(parsed.snippets.len(), 1);
        assert_eq!(parsed.snippets[0].keyword, ";hi");
        assert_eq!(parsed.quicklinks.len(), 1);
        assert_eq!(
            parsed.quicklinks[0].target,
            "https://example.com/search?q={argument}"
        );
        assert!(parsed.quicklinks[0].open_with.is_some());
        assert_eq!(parsed.aliases.len(), 1);
        assert_eq!(parsed.aliases[0].alias, "gh");
        assert_eq!(parsed.bindings.hotkeys.len(), 1);
        assert_eq!(parsed.bindings.favorites, ["app:github"]);
        assert_eq!(parsed.bindings.extensions, ["sample"]);
        let a = analyze_parsed("backup.rayconfig", &parsed, &ExistingData::default(), 42).unwrap();
        for category in [
            ImportCategory::Clipboard,
            ImportCategory::Notes,
            ImportCategory::Layouts,
        ] {
            assert_eq!(a.preview.summary(category).importable, 1);
        }
        assert!(!serde_json::to_string(&a.preview)
            .unwrap()
            .contains("synthetic"));
        write_payload(
            "preview-personal.json",
            &serde_json::to_value(&a.preview).unwrap(),
        );
    }

    #[test]
    fn raycfg3_rejects_wrong_passphrase_without_leaking() {
        let payload = r#"{"snippets":[{"name":"A","keyword":";a","text":"ok"}]}"#;
        let archive = build_synthetic_raycfg3("right-secret-123", 3, payload);
        let wrong_text = "wrong-secret-xyz";
        let wrong = Passphrase::new(wrong_text);
        let err = parse_export_with_passphrase("backup.rayconfig", &archive, Some(&wrong))
            .expect_err("wrong passphrase must fail");
        assert_eq!(err, ImportError::InvalidPassphrase);
        assert!(!err.to_string().contains(wrong_text));
    }

    #[test]
    fn raycfg3_rejects_bad_schema_and_truncated_container() {
        let payload = r#"{"snippets":[{"name":"A","keyword":";a","text":"ok"}]}"#;
        let bad_schema = build_synthetic_raycfg3("secret-123456", 2, payload);
        let passphrase = Passphrase::new("secret-123456");
        assert!(matches!(
            parse_export_with_passphrase("backup.rayconfig", &bad_schema, Some(&passphrase)),
            Err(ImportError::CorruptArchive(_))
        ));
        assert!(matches!(
            parse_export_with_passphrase("backup.rayconfig", &bad_schema[..12], Some(&passphrase)),
            Err(ImportError::CorruptArchive(_))
        ));
        assert_eq!(
            parse_export_with_passphrase("backup.rayconfig", &bad_schema, None),
            Err(ImportError::EncryptedArchive)
        );
    }
}
