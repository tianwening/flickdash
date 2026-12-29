//! Clipboard history model (M2 preparation).
//!
//! Nothing in this module touches the system clipboard: entries are *injected*
//! by the caller (the application layer, or a test) and the model only decides
//! identity, ordering and eviction. Images are stored as placeholders — a size
//! and a fingerprint — because the launcher must not keep image bytes in the
//! preferences database.

use serde::{Deserialize, Serialize};

/// How many entries the history keeps by default. The list is a working set,
/// not an archive, so it stays small enough to render in one panel.
pub const DEFAULT_MAX_ITEMS: usize = 200;
/// How many bytes of text the history keeps by default. The bound protects the
/// database from one huge paste.
pub const DEFAULT_MAX_BYTES: usize = 2 * 1024 * 1024;

/// What kind of content an entry stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ClipboardKind {
    Text,
    /// An image that was on the clipboard. Only its size and fingerprint are
    /// remembered; the pixels stay out of the database.
    Image,
}

impl ClipboardKind {
    pub fn as_str(self) -> &'static str {
        match self {
            ClipboardKind::Text => "text",
            ClipboardKind::Image => "image",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "text" => Some(ClipboardKind::Text),
            "image" => Some(ClipboardKind::Image),
            _ => None,
        }
    }
}

/// Logical content category derived from an entry for filtering and display.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ClipboardContentType {
    Text,
    Link,
    Code,
    Color,
    Image,
}

impl ClipboardContentType {
    pub fn as_str(self) -> &'static str {
        match self {
            ClipboardContentType::Text => "text",
            ClipboardContentType::Link => "link",
            ClipboardContentType::Code => "code",
            ClipboardContentType::Color => "color",
            ClipboardContentType::Image => "image",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "text" => Some(ClipboardContentType::Text),
            "link" => Some(ClipboardContentType::Link),
            "code" => Some(ClipboardContentType::Code),
            "color" => Some(ClipboardContentType::Color),
            "image" => Some(ClipboardContentType::Image),
            _ => None,
        }
    }
}

fn is_hex_color(value: &str) -> bool {
    let Some(hex) = value.strip_prefix('#') else {
        return false;
    };
    matches!(hex.len(), 3 | 4 | 6 | 8) && hex.chars().all(|ch| ch.is_ascii_hexdigit())
}

fn is_functional_color(value: &str) -> bool {
    let lower = value.to_ascii_lowercase();
    for prefix in ["rgb(", "rgba(", "hsl(", "hsla("] {
        if let Some(rest) = lower.strip_prefix(prefix) {
            if rest.ends_with(')') && rest.len() > 1 {
                return true;
            }
        }
    }
    false
}

fn is_link(value: &str) -> bool {
    if value.chars().any(char::is_whitespace) {
        return false;
    }
    let lower = value.to_ascii_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://")
}

fn looks_like_code(value: &str) -> bool {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return false;
    }
    let has_multiline = trimmed.contains('\n');
    let code_markers = [
        "fn ",
        "pub fn ",
        "let ",
        "const ",
        "function ",
        "class ",
        "import ",
        "export ",
        "def ",
        "return ",
        "SELECT ",
        "FROM ",
        "=>",
        "::",
        "->",
    ];
    let has_marker = code_markers.iter().any(|marker| trimmed.contains(marker));
    let has_braces = trimmed.contains('{') && trimmed.contains('}');
    let has_semicolon_end =
        has_multiline && trimmed.lines().any(|line| line.trim_end().ends_with(';'));
    has_marker || (has_multiline && has_braces) || has_semicolon_end
}

/// Classifies clipboard text into link, color, code, or plain text.
pub fn classify_text(text: &str) -> ClipboardContentType {
    let trimmed = text.trim();
    if is_link(trimmed) {
        return ClipboardContentType::Link;
    }
    if is_hex_color(trimmed) || is_functional_color(trimmed) {
        return ClipboardContentType::Color;
    }
    if looks_like_code(trimmed) {
        return ClipboardContentType::Code;
    }
    ClipboardContentType::Text
}

/// The size and identity bounds a history has to respect.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClipboardLimits {
    pub max_items: usize,
    pub max_bytes: usize,
}

impl Default for ClipboardLimits {
    fn default() -> Self {
        ClipboardLimits {
            max_items: DEFAULT_MAX_ITEMS,
            max_bytes: DEFAULT_MAX_BYTES,
        }
    }
}

impl ClipboardLimits {
    pub fn new(max_items: usize, max_bytes: usize) -> Self {
        ClipboardLimits {
            max_items,
            max_bytes,
        }
    }

    /// A limit of zero means "keep nothing". The model still has to work in
    /// that case instead of dividing by zero or looping.
    pub fn is_disabled(&self) -> bool {
        self.max_items == 0 || self.max_bytes == 0
    }
}

/// One remembered clipboard entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClipboardEntry {
    /// Stable id derived from the content hash, so the same content can never
    /// produce two different ids.
    pub id: String,
    pub kind: ClipboardKind,
    /// Fingerprint of the content. Equal fingerprints mean equal content for
    /// the purpose of de-duplication.
    pub content_hash: String,
    /// The text itself. `None` for image placeholders.
    pub text: Option<String>,
    /// Bytes this entry costs: the UTF-8 length for text, the declared size of
    /// the image for a placeholder.
    pub byte_size: usize,
    /// A pinned entry is never evicted by the size bounds.
    pub pinned: bool,
    pub created_at: i64,
    pub last_used: i64,
    /// The application the entry was copied from.
    ///
    /// `None` when the platform could not report it, and for entries that
    /// were restored or imported without a source.
    #[serde(default)]
    pub source: Option<SourceApp>,
}

/// FNV-1a over the kind and the payload. The database has no hashing helper
/// that is stable across platforms, so the model owns it.
fn fingerprint(kind: ClipboardKind, payload: &[u8]) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in kind.as_str().as_bytes().iter().chain(payload.iter()) {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{hash:016x}")
}

impl ClipboardEntry {
    /// Builds a text entry. Blank content is rejected by the caller through
    /// [`ClipboardEntry::is_storable`].
    pub fn text(content: impl Into<String>, now: i64) -> Self {
        let content = content.into();
        let hash = fingerprint(ClipboardKind::Text, content.as_bytes());
        ClipboardEntry {
            id: format!("clip:{hash}"),
            kind: ClipboardKind::Text,
            content_hash: hash,
            byte_size: content.len(),
            text: Some(content),
            pinned: false,
            created_at: now,
            last_used: now,
            source: None,
        }
    }

    /// Builds an image placeholder. `fingerprint_bytes` is whatever the
    /// platform layer can cheaply derive from the image (a hash of the pixels,
    /// or the file name of a temporary capture); the image data is never kept.
    pub fn image(byte_size: usize, fingerprint_bytes: &[u8], now: i64) -> Self {
        let hash = fingerprint(ClipboardKind::Image, fingerprint_bytes);
        ClipboardEntry {
            id: format!("clip:{hash}"),
            kind: ClipboardKind::Image,
            content_hash: hash,
            byte_size,
            text: None,
            pinned: false,
            created_at: now,
            last_used: now,
            source: None,
        }
    }

    pub fn with_pinned(mut self, pinned: bool) -> Self {
        self.pinned = pinned;
        self
    }

    /// Records the application the entry came from.
    pub fn with_source(mut self, source: Option<SourceApp>) -> Self {
        self.source = source;
        self
    }

    /// Whether this entry is worth remembering at all. Empty text and empty
    /// image placeholders only add noise to the panel.
    pub fn is_storable(&self) -> bool {
        match self.kind {
            ClipboardKind::Text => self
                .text
                .as_deref()
                .is_some_and(|value| !value.trim().is_empty()),
            ClipboardKind::Image => self.byte_size > 0,
        }
    }

    /// Classifies this entry for type filtering in the panel.
    pub fn content_type(&self) -> ClipboardContentType {
        match self.kind {
            ClipboardKind::Image => ClipboardContentType::Image,
            ClipboardKind::Text => classify_text(self.text.as_deref().unwrap_or_default()),
        }
    }

    /// A short single-line preview for the list. Newlines would break the row
    /// height, so they become spaces and the text is clipped.
    pub fn preview(&self, max_chars: usize) -> String {
        let text = match self.kind {
            ClipboardKind::Text => self.text.clone().unwrap_or_default(),
            // An image has no text, so the row carries a stable key and the
            // front end renders the localized placeholder with the size.
            ClipboardKind::Image => "clipboard.imageSize".to_string(),
        };
        let flattened: String = text
            .chars()
            .map(|value| if value.is_control() { ' ' } else { value })
            .collect();
        let flattened = flattened.trim();
        if flattened.chars().count() <= max_chars || max_chars == 0 {
            return flattened.to_string();
        }
        let head: String = flattened
            .chars()
            .take(max_chars.saturating_sub(1))
            .collect();
        format!("{head}…")
    }
}

/// Why an entry was not added.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RejectReason {
    /// The content is empty or whitespace only.
    Empty,
    /// One single entry is larger than the whole budget.
    TooLarge { byte_size: usize, max_bytes: usize },
    /// The history is switched off.
    Disabled,
}

/// What a push did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum PushOutcome {
    /// A new entry was stored.
    Added { id: String },
    /// The same content was already known. It moved to the top instead of
    /// being stored twice.
    MovedToTop { id: String },
    /// Nothing was stored.
    Rejected { reason: RejectReason },
    /// The entry was stored and then dropped again by the bounds, so the
    /// history did not grow.
    Evicted { id: String },
}

impl PushOutcome {
    pub fn entry_id(&self) -> Option<&str> {
        match self {
            PushOutcome::Added { id }
            | PushOutcome::MovedToTop { id }
            | PushOutcome::Evicted { id } => Some(id),
            PushOutcome::Rejected { .. } => None,
        }
    }

    pub fn is_stored(&self) -> bool {
        matches!(
            self,
            PushOutcome::Added { .. } | PushOutcome::MovedToTop { .. }
        )
    }
}

/// The display order of the history: pinned entries first, then the most
/// recently used one. The id breaks ties so the order never depends on the
/// order rows came out of the database.
fn sort_entries(entries: &mut [ClipboardEntry]) {
    entries.sort_by(|left, right| {
        (right.pinned, right.last_used, &right.id).cmp(&(left.pinned, left.last_used, &left.id))
    });
}

/// Decides which entries have to go, given the bounds.
///
/// The input order does not matter: entries are brought into keep-priority
/// order first. Pinned entries are never returned as evictions, but their
/// bytes do count towards the budget, so a pinned entry can push out the
/// least recent unpinned one.
pub fn evictions(entries: &[ClipboardEntry], limits: &ClipboardLimits) -> Vec<ClipboardEntry> {
    let mut order: Vec<&ClipboardEntry> = entries.iter().collect();
    order.sort_by(|left, right| {
        (right.pinned, right.last_used, &right.id).cmp(&(left.pinned, left.last_used, &left.id))
    });

    let mut dropped = Vec::new();
    let mut kept = 0usize;
    let mut bytes = 0usize;
    for entry in order {
        if entry.pinned {
            kept += 1;
            bytes = bytes.saturating_add(entry.byte_size);
            continue;
        }
        let over_count = kept >= limits.max_items;
        let over_bytes = bytes.saturating_add(entry.byte_size) > limits.max_bytes;
        if over_count || over_bytes {
            dropped.push(entry.clone());
            continue;
        }
        kept += 1;
        bytes = bytes.saturating_add(entry.byte_size);
    }
    dropped
}

/// The clipboard history as an in-memory model.
///
/// The application layer keeps one of these next to the database: it answers
/// the panel immediately, and the same rules are applied by
/// [`crate::store::Store`] so both stay consistent after a restart.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClipboardHistory {
    limits: ClipboardLimits,
    entries: Vec<ClipboardEntry>,
}

impl Default for ClipboardHistory {
    fn default() -> Self {
        ClipboardHistory::new(ClipboardLimits::default())
    }
}

impl ClipboardHistory {
    pub fn new(limits: ClipboardLimits) -> Self {
        ClipboardHistory {
            limits,
            entries: Vec::new(),
        }
    }

    /// Rebuilds a history from stored rows, for example right after the
    /// database was opened. The rows only have to be complete; their order is
    /// re-derived here.
    pub fn from_entries(limits: ClipboardLimits, entries: Vec<ClipboardEntry>) -> Self {
        let mut history = ClipboardHistory { limits, entries };
        history.entries.retain(|entry| entry.is_storable());
        sort_entries(&mut history.entries);
        history
    }

    pub fn limits(&self) -> ClipboardLimits {
        self.limits
    }

    /// Changing the bounds evicts whatever no longer fits, so the caller can
    /// mirror the same deletions in the database.
    pub fn set_limits(&mut self, limits: ClipboardLimits) -> Vec<ClipboardEntry> {
        self.limits = limits;
        self.enforce_limits()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Entries in display order.
    pub fn entries(&self) -> &[ClipboardEntry] {
        &self.entries
    }

    /// Total size of everything that is kept.
    pub fn byte_size(&self) -> usize {
        self.entries.iter().map(|entry| entry.byte_size).sum()
    }

    pub fn find(&self, id: &str) -> Option<&ClipboardEntry> {
        self.entries.iter().find(|entry| entry.id == id)
    }

    /// Adds one entry.
    ///
    /// Identical content moves the existing entry to the top instead of being
    /// stored twice: the user sees "the thing I just copied" first, and the
    /// history does not fill up with the same paragraph.
    pub fn push(&mut self, entry: ClipboardEntry, now: i64) -> PushOutcome {
        if self.limits.is_disabled() {
            return PushOutcome::Rejected {
                reason: RejectReason::Disabled,
            };
        }
        if !entry.is_storable() {
            return PushOutcome::Rejected {
                reason: RejectReason::Empty,
            };
        }
        if entry.byte_size > self.limits.max_bytes {
            return PushOutcome::Rejected {
                reason: RejectReason::TooLarge {
                    byte_size: entry.byte_size,
                    max_bytes: self.limits.max_bytes,
                },
            };
        }

        if let Some(position) = self
            .entries
            .iter()
            .position(|existing| existing.content_hash == entry.content_hash)
        {
            let existing = &mut self.entries[position];
            existing.last_used = now.max(existing.last_used);
            // The stored size wins: a repeated copy must not silently change
            // what an image placeholder stands for.
            existing.byte_size = entry.byte_size.max(existing.byte_size);
            let id = existing.id.clone();
            sort_entries(&mut self.entries);
            self.enforce_limits();
            return PushOutcome::MovedToTop { id };
        }

        let mut entry = entry;
        entry.last_used = now.max(entry.last_used);
        let id = entry.id.clone();
        self.entries.push(entry);
        sort_entries(&mut self.entries);
        let dropped = self.enforce_limits();
        if dropped.iter().any(|item| item.id == id) {
            return PushOutcome::Evicted { id };
        }
        PushOutcome::Added { id }
    }

    /// Records a paste of an existing entry without changing its content.
    pub fn touch(&mut self, id: &str, now: i64) -> bool {
        let Some(entry) = self.entries.iter_mut().find(|entry| entry.id == id) else {
            return false;
        };
        entry.last_used = now.max(entry.last_used);
        sort_entries(&mut self.entries);
        true
    }

    /// Pins or unpins an entry. Unpinning can make the entry the oldest one,
    /// so the bounds are applied again and the evictions are returned.
    pub fn set_pinned(&mut self, id: &str, pinned: bool) -> Vec<ClipboardEntry> {
        let Some(entry) = self.entries.iter_mut().find(|entry| entry.id == id) else {
            return Vec::new();
        };
        if entry.pinned == pinned {
            return Vec::new();
        }
        entry.pinned = pinned;
        sort_entries(&mut self.entries);
        self.enforce_limits()
    }

    /// Toggles the pinned state of an entry. Returns the new pinned state
    /// (false if missing) and any entries evicted by enforcing limits.
    pub fn toggle_pinned(&mut self, id: &str) -> (bool, Vec<ClipboardEntry>) {
        let Some(current) = self
            .entries
            .iter()
            .find(|entry| entry.id == id)
            .map(|entry| entry.pinned)
        else {
            return (false, Vec::new());
        };
        let next = !current;
        let evicted = self.set_pinned(id, next);
        (next, evicted)
    }

    /// Number of pinned entries currently kept.
    pub fn pinned_count(&self) -> usize {
        self.entries.iter().filter(|entry| entry.pinned).count()
    }

    /// Number of unpinned entries currently kept.
    pub fn unpinned_count(&self) -> usize {
        self.entries.iter().filter(|entry| !entry.pinned).count()
    }

    /// Returns entries matching optional text query, content type, and pinned filter.
    pub fn filter(
        &self,
        query: &str,
        content_type: Option<ClipboardContentType>,
        pinned_only: bool,
    ) -> Vec<&ClipboardEntry> {
        let needle = query.to_lowercase();
        self.entries
            .iter()
            .filter(|entry| {
                if pinned_only && !entry.pinned {
                    return false;
                }
                if let Some(expected) = content_type {
                    if entry.content_type() != expected {
                        return false;
                    }
                }
                if needle.is_empty() {
                    return true;
                }
                entry
                    .text
                    .as_deref()
                    .is_some_and(|text| text.to_lowercase().contains(&needle))
            })
            .collect()
    }

    pub fn remove(&mut self, id: &str) -> bool {
        let before = self.entries.len();
        self.entries.retain(|entry| entry.id != id);
        before != self.entries.len()
    }

    /// Empties the history. Pinned entries survive unless the caller asks for
    /// a full clear, because pinning is the user's explicit "keep this".
    pub fn clear(&mut self, keep_pinned: bool) -> Vec<ClipboardEntry> {
        let mut removed = Vec::new();
        self.entries.retain(|entry| {
            let keep = keep_pinned && entry.pinned;
            if !keep {
                removed.push(entry.clone());
            }
            keep
        });
        removed
    }

    /// Removes only unpinned entries, keeping pinned entries intact.
    pub fn clear_unpinned(&mut self) -> Vec<ClipboardEntry> {
        self.clear(true)
    }

    /// Removes every entry, including pinned ones.
    pub fn clear_all(&mut self) -> Vec<ClipboardEntry> {
        self.clear(false)
    }

    /// Drops whatever the bounds no longer cover and returns it.
    pub fn enforce_limits(&mut self) -> Vec<ClipboardEntry> {
        let dropped = evictions(&self.entries, &self.limits);
        if dropped.is_empty() {
            return dropped;
        }
        let ids: Vec<&str> = dropped.iter().map(|entry| entry.id.as_str()).collect();
        self.entries
            .retain(|entry| !ids.contains(&entry.id.as_str()));
        dropped
    }

    /// Drops the entries that got older than `max_age_seconds` and returns
    /// them.
    ///
    /// A pinned entry survives: pinning is the user's explicit "keep this",
    /// so it outranks the age bound the same way it outranks the size bound.
    /// A `max_age_seconds` of zero or less means nothing expires by age.
    pub fn evict_expired(&mut self, now: i64, max_age_seconds: i64) -> Vec<ClipboardEntry> {
        if max_age_seconds <= 0 {
            return Vec::new();
        }
        let mut dropped = Vec::new();
        self.entries.retain(|entry| {
            let expired = now.saturating_sub(entry.created_at) > max_age_seconds;
            if expired && !entry.pinned {
                dropped.push(entry.clone());
                false
            } else {
                true
            }
        });
        dropped
    }
}

// ---------------------------------------------------------------------------
// Privacy policy (M2 security precondition)
// ---------------------------------------------------------------------------

/// Which application a captured entry came from.
///
/// The platform layer fills this in from the foreground application at the
/// moment the clipboard was read. Both fields are optional in practice: a
/// platform that cannot report a bundle id leaves it `None`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceApp {
    /// The process name, for example `Safari` or `1Password`.
    pub process_name: String,
    /// The bundle identifier, for example `com.apple.Safari`.
    pub bundle_id: Option<String>,
}

impl SourceApp {
    pub fn new(process_name: impl Into<String>) -> Self {
        SourceApp {
            process_name: process_name.into(),
            bundle_id: None,
        }
    }

    pub fn with_bundle_id(mut self, bundle_id: impl Into<String>) -> Self {
        self.bundle_id = Some(bundle_id.into());
        self
    }

    /// The values a rule is matched against. The bundle id is only added when
    /// there is one, so an empty bundle id can never match an empty pattern.
    fn candidates(&self) -> impl Iterator<Item = &str> {
        std::iter::once(self.process_name.as_str())
            .chain(self.bundle_id.as_deref())
            .filter(|value| !value.is_empty())
    }
}

/// How a rule compares an application name.
///
/// All patterns are matched case-insensitively: application names are not
/// reported in a stable case across platforms.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum AppPattern {
    /// The whole value has to be equal.
    Exact(String),
    /// The value has to contain the pattern.
    Contains(String),
    /// The pattern may use `*` (any run of characters) and `?` (one
    /// character).
    Glob(String),
}

impl AppPattern {
    pub fn matches(&self, value: &str) -> bool {
        if value.is_empty() {
            return false;
        }
        match self {
            AppPattern::Exact(expected) => expected.eq_ignore_ascii_case(value),
            AppPattern::Contains(needle) => value.to_lowercase().contains(&needle.to_lowercase()),
            AppPattern::Glob(pattern) => glob_matches(pattern, value),
        }
    }
}

/// What a matching rule does to a capture.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RuleAction {
    /// The capture is dropped.
    Exclude,
    /// The capture is allowed. As soon as a policy contains one allow rule,
    /// the policy turns into an allow list: everything that does not match is
    /// dropped as well.
    AllowOnly,
}

/// One rule about which applications may be captured.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SensitiveAppRule {
    /// A stable id, used to report *why* a capture was dropped.
    pub id: String,
    pub action: RuleAction,
    /// Higher priority rules are reported first. The order between two rules
    /// of the same priority is the rule id, so the result never depends on
    /// the order the rules were added in.
    pub priority: i32,
    pub patterns: Vec<AppPattern>,
}

impl SensitiveAppRule {
    pub fn new(
        id: impl Into<String>,
        action: RuleAction,
        priority: i32,
        patterns: Vec<AppPattern>,
    ) -> Self {
        SensitiveAppRule {
            id: id.into(),
            action,
            priority,
            patterns,
        }
    }

    /// Whether the rule matches the given application.
    pub fn matches(&self, source: &SourceApp) -> bool {
        self.patterns
            .iter()
            .any(|pattern| source.candidates().any(|value| pattern.matches(value)))
    }
}

/// How long captured entries are kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RetentionPolicy {
    /// How many entries are kept. Zero keeps nothing.
    pub max_items: usize,
    /// How long an entry is kept, in seconds. Zero or less means the entries
    /// do not expire by age.
    pub max_age_seconds: i64,
}

impl Default for RetentionPolicy {
    fn default() -> Self {
        RetentionPolicy {
            max_items: DEFAULT_MAX_ITEMS,
            max_age_seconds: 0,
        }
    }
}

impl RetentionPolicy {
    pub fn new(max_items: usize, max_age_seconds: i64) -> Self {
        RetentionPolicy {
            max_items,
            max_age_seconds,
        }
    }

    /// Whether entries expire because they got too old.
    pub fn expires_by_age(&self) -> bool {
        self.max_age_seconds > 0
    }

    /// Validates that the retention settings are non-negative.
    pub fn is_valid(&self) -> bool {
        self.max_age_seconds >= 0
    }
}

/// The whole clipboard privacy configuration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClipboardPolicy {
    /// The master switch. Capturing is **off** unless the user turns it on.
    pub enabled: bool,
    pub rules: Vec<SensitiveAppRule>,
    pub retention: RetentionPolicy,
}

impl Default for ClipboardPolicy {
    fn default() -> Self {
        ClipboardPolicy {
            enabled: false,
            rules: default_sensitive_rules(),
            retention: RetentionPolicy::default(),
        }
    }
}

impl ClipboardPolicy {
    /// A policy that captures nothing and keeps no rule.
    pub fn disabled() -> Self {
        ClipboardPolicy {
            enabled: false,
            rules: Vec::new(),
            retention: RetentionPolicy::default(),
        }
    }
}

/// The rules that ship with the application: the well known password
/// managers and secret stores whose clipboard contents must never be
/// captured.
pub fn default_sensitive_rules() -> Vec<SensitiveAppRule> {
    vec![
        SensitiveAppRule::new(
            "default-password-managers",
            RuleAction::Exclude,
            100,
            vec![
                AppPattern::Contains(String::from("1password")),
                AppPattern::Contains(String::from("bitwarden")),
                AppPattern::Contains(String::from("lastpass")),
                AppPattern::Contains(String::from("keepass")),
                AppPattern::Contains(String::from("dashlane")),
                AppPattern::Contains(String::from("keeper")),
            ],
        ),
        SensitiveAppRule::new(
            "default-secret-stores",
            RuleAction::Exclude,
            90,
            vec![
                AppPattern::Contains(String::from("keychain")),
                AppPattern::Glob(String::from("*password*")),
                AppPattern::Glob(String::from("*secret*")),
            ],
        ),
    ]
}

/// What the policy decided about one capture.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum CaptureDecision {
    /// The content may be captured.
    Capture,
    /// The capture was dropped by a rule.
    Excluded { rule_id: String },
    /// Capturing is switched off entirely.
    Disabled,
    /// Capturing is paused for now.
    Paused,
}

impl CaptureDecision {
    pub fn is_capture(&self) -> bool {
        matches!(self, CaptureDecision::Capture)
    }
}

/// The rule id used when a policy works as an allow list and the application
/// matched none of the allow rules.
pub const DEFAULT_DENY_RULE_ID: &str = "default-deny";

/// The clipboard privacy state: the policy plus the pause switch.
///
/// The state is deliberately separate from the history: the policy decides
/// *whether* something may be captured, the history decides what to keep.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClipboardPrivacy {
    policy: ClipboardPolicy,
    paused: bool,
}

impl ClipboardPrivacy {
    pub fn new(policy: ClipboardPolicy) -> Self {
        ClipboardPrivacy {
            policy,
            paused: false,
        }
    }

    pub fn policy(&self) -> &ClipboardPolicy {
        &self.policy
    }

    /// Replaces the policy. The rules are sorted by priority so the decision
    /// does not depend on the order the rules were added in.
    pub fn set_policy(&mut self, policy: ClipboardPolicy) {
        self.policy = policy;
        self.policy.rules.sort_by(|left, right| {
            right
                .priority
                .cmp(&left.priority)
                .then_with(|| left.id.cmp(&right.id))
        });
    }

    pub fn is_enabled(&self) -> bool {
        self.policy.enabled
    }

    pub fn is_paused(&self) -> bool {
        self.paused
    }

    /// Stops capturing without forgetting what was captured before.
    pub fn pause(&mut self) {
        self.paused = true;
    }

    /// Capturing continues again.
    pub fn resume(&mut self) {
        self.paused = false;
    }

    /// The rules that match the given application, highest priority first.
    pub fn matching_rules(&self, source: &SourceApp) -> Vec<&SensitiveAppRule> {
        let mut matches: Vec<&SensitiveAppRule> = self
            .policy
            .rules
            .iter()
            .filter(|rule| rule.matches(source))
            .collect();
        matches.sort_by(|left, right| {
            right
                .priority
                .cmp(&left.priority)
                .then_with(|| left.id.cmp(&right.id))
        });
        matches
    }

    /// Decides whether one capture may be stored.
    ///
    /// The order of the checks is fixed: the master switch first, then the
    /// pause, then the rules. A rule that excludes wins over a rule that
    /// allows. When the policy holds at least one allow rule it works as an
    /// allow list and everything that does not match is dropped.
    pub fn decide(&self, source: &SourceApp) -> CaptureDecision {
        if !self.policy.enabled {
            return CaptureDecision::Disabled;
        }
        if self.paused {
            return CaptureDecision::Paused;
        }
        let matching = self.matching_rules(source);
        if let Some(rule) = matching
            .iter()
            .find(|rule| rule.action == RuleAction::Exclude)
        {
            return CaptureDecision::Excluded {
                rule_id: rule.id.clone(),
            };
        }
        let is_allow_list = self
            .policy
            .rules
            .iter()
            .any(|rule| rule.action == RuleAction::AllowOnly);
        if is_allow_list {
            return match matching
                .iter()
                .find(|rule| rule.action == RuleAction::AllowOnly)
            {
                Some(_) => CaptureDecision::Capture,
                None => CaptureDecision::Excluded {
                    rule_id: DEFAULT_DENY_RULE_ID.to_string(),
                },
            };
        }
        CaptureDecision::Capture
    }

    /// Decides and stores in one step.
    pub fn admit(
        &self,
        history: &mut ClipboardHistory,
        entry: ClipboardEntry,
        now: i64,
        source: &SourceApp,
    ) -> AdmitOutcome {
        match self.decide(source) {
            CaptureDecision::Capture => {
                AdmitOutcome::Stored(history.push(entry.with_source(Some(source.clone())), now))
            }
            decision => AdmitOutcome::Skipped(decision),
        }
    }

    /// Applies the retention policy to a history and returns what was
    /// dropped, so the caller can mirror the deletions in the database.
    pub fn apply_retention(&self, history: &mut ClipboardHistory, now: i64) -> Vec<ClipboardEntry> {
        let mut dropped = Vec::new();
        if self.policy.retention.expires_by_age() {
            dropped.extend(history.evict_expired(now, self.policy.retention.max_age_seconds));
        }
        let mut limits = history.limits();
        limits.max_items = limits.max_items.min(self.policy.retention.max_items);
        dropped.extend(history.set_limits(limits));
        dropped
    }
}

/// The result of [`ClipboardPrivacy::admit`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AdmitOutcome {
    /// The content was handed to the history.
    Stored(PushOutcome),
    /// The content was dropped before it reached the history.
    Skipped(CaptureDecision),
}

impl AdmitOutcome {
    pub fn is_stored(&self) -> bool {
        matches!(self, AdmitOutcome::Stored(outcome) if outcome.is_stored())
    }
}

/// Matches a glob pattern against a value, ignoring case.
///
/// `*` stands for any run of characters, `?` for exactly one. The matcher is
/// linear: it never backtracks more than one position per character.
fn glob_matches(pattern: &str, text: &str) -> bool {
    let pattern: Vec<char> = pattern.to_lowercase().chars().collect();
    let text: Vec<char> = text.to_lowercase().chars().collect();
    let (mut pattern_index, mut text_index) = (0usize, 0usize);
    let mut star: Option<usize> = None;
    let mut star_text = 0usize;
    while text_index < text.len() {
        let matched = match pattern.get(pattern_index) {
            Some('*') => false,
            Some('?') => true,
            Some(expected) => *expected == text[text_index],
            None => false,
        };
        if matched {
            pattern_index += 1;
            text_index += 1;
        } else if pattern.get(pattern_index) == Some(&'*') {
            star = Some(pattern_index);
            star_text = text_index;
            pattern_index += 1;
        } else if let Some(star_index) = star {
            pattern_index = star_index + 1;
            star_text += 1;
            text_index = star_text;
        } else {
            return false;
        }
    }
    while pattern.get(pattern_index) == Some(&'*') {
        pattern_index += 1;
    }
    pattern_index == pattern.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(text: &str, now: i64) -> ClipboardEntry {
        ClipboardEntry::text(text, now)
    }

    #[test]
    fn the_fingerprint_is_stable_and_separates_content() {
        let first = ClipboardEntry::text("hello", 1);
        let again = ClipboardEntry::text("hello", 99);
        assert_eq!(first.content_hash, again.content_hash);
        assert_eq!(first.id, again.id);
        assert_ne!(
            first.content_hash,
            ClipboardEntry::text("Hello", 1).content_hash
        );
        assert_ne!(
            first.content_hash,
            ClipboardEntry::image(5, b"hello", 1).content_hash,
            "the same bytes in another kind are not the same entry"
        );
        assert_eq!(first.content_hash.len(), 16);
        assert!(first
            .content_hash
            .chars()
            .all(|value| value.is_ascii_hexdigit()));
    }

    #[test]
    fn repeated_content_moves_to_the_top_instead_of_duplicating() {
        let mut history = ClipboardHistory::default();
        history.push(entry("one", 10), 10);
        history.push(entry("two", 20), 20);
        let outcome = history.push(entry("one", 0), 30);
        assert_eq!(
            outcome,
            PushOutcome::MovedToTop {
                id: ClipboardEntry::text("one", 0).id
            }
        );
        assert_eq!(history.len(), 2);
        let texts: Vec<&str> = history
            .entries()
            .iter()
            .filter_map(|item| item.text.as_deref())
            .collect();
        assert_eq!(texts, vec!["one", "two"]);
        assert_eq!(history.entries()[0].created_at, 10, "the original stays");
        assert_eq!(history.entries()[0].last_used, 30);
    }

    #[test]
    fn blank_and_oversized_entries_are_rejected() {
        let mut history = ClipboardHistory::new(ClipboardLimits::new(10, 16));
        assert_eq!(
            history.push(entry("   ", 1), 1),
            PushOutcome::Rejected {
                reason: RejectReason::Empty
            }
        );
        assert_eq!(
            history.push(entry("0123456789abcdef!", 1), 1),
            PushOutcome::Rejected {
                reason: RejectReason::TooLarge {
                    byte_size: 17,
                    max_bytes: 16
                }
            }
        );
        assert_eq!(
            history.push(ClipboardEntry::image(0, b"x", 1), 1),
            PushOutcome::Rejected {
                reason: RejectReason::Empty
            }
        );
        assert!(history.is_empty());

        let mut disabled = ClipboardHistory::new(ClipboardLimits::new(0, 1024));
        assert_eq!(
            disabled.push(entry("one", 1), 1),
            PushOutcome::Rejected {
                reason: RejectReason::Disabled
            }
        );
    }

    #[test]
    fn the_item_bound_drops_the_least_recent_entry() {
        let mut history = ClipboardHistory::new(ClipboardLimits::new(3, 1 << 20));
        for now in 1..=5 {
            history.push(entry(&format!("entry-{now}"), now * 10), now * 10);
        }
        assert_eq!(history.len(), 3);
        let texts: Vec<&str> = history
            .entries()
            .iter()
            .filter_map(|item| item.text.as_deref())
            .collect();
        assert_eq!(texts, vec!["entry-5", "entry-4", "entry-3"]);
    }

    #[test]
    fn the_byte_bound_drops_until_the_budget_is_met() {
        // Four entries of 10 bytes each, budget 25 bytes: the two oldest go.
        let mut history = ClipboardHistory::new(ClipboardLimits::new(50, 25));
        for now in 1..=4 {
            history.push(entry(&format!("01234567{now}8"), now), now);
            assert_eq!(history.byte_size() % 10, 0);
        }
        assert_eq!(history.len(), 2);
        assert_eq!(history.byte_size(), 20);
        assert_eq!(
            history.entries()[0].text.as_deref(),
            Some("0123456748"),
            "the newest entries are the ones that stay"
        );
    }

    #[test]
    fn a_pinned_entry_survives_eviction() {
        let mut history = ClipboardHistory::new(ClipboardLimits::new(2, 1 << 20));
        history.push(entry("pinned", 1), 1);
        let pinned_id = ClipboardEntry::text("pinned", 1).id;
        assert!(history.set_pinned(&pinned_id, true).is_empty());
        history.push(entry("second", 2), 2);
        history.push(entry("third", 3), 3);
        assert_eq!(history.len(), 2);
        assert!(history.find(&pinned_id).is_some(), "pinned entries stay");
        assert!(history
            .find(&ClipboardEntry::text("second", 2).id)
            .is_none());
        assert!(history.find(&ClipboardEntry::text("third", 3).id).is_some());
    }

    #[test]
    fn unpinning_puts_an_entry_back_into_the_normal_order() {
        let mut history = ClipboardHistory::new(ClipboardLimits::new(2, 1 << 20));
        history.push(entry("pinned", 1), 1);
        let pinned_id = ClipboardEntry::text("pinned", 1).id;
        history.set_pinned(&pinned_id, true);
        history.push(entry("second", 2), 2);
        history.push(entry("third", 3), 3);
        // There is room for two entries either way, so unpinning alone drops
        // nothing.
        assert!(history.set_pinned(&pinned_id, false).is_empty());
        history.push(entry("fourth", 4), 4);
        assert!(
            history.find(&pinned_id).is_none(),
            "an unpinned entry is now the oldest one and goes first"
        );
        assert_eq!(history.len(), 2);
    }

    #[test]
    fn pinned_entries_count_towards_the_byte_budget() {
        let mut history = ClipboardHistory::new(ClipboardLimits::new(10, 30));
        let pinned_text = "p".repeat(25);
        history.push(entry(&pinned_text, 1), 1);
        history.set_pinned(&ClipboardEntry::text(pinned_text, 1).id, true);
        history.push(entry(&"q".repeat(10), 2), 2);
        assert_eq!(history.len(), 1, "the unpinned entry does not fit");
        assert!(history.entries()[0].pinned);
    }

    #[test]
    fn shrinking_the_limits_evicts_immediately() {
        let mut history = ClipboardHistory::new(ClipboardLimits::new(10, 1 << 20));
        for now in 1..=6 {
            history.push(entry(&format!("entry-{now}"), now), now);
        }
        let dropped = history.set_limits(ClipboardLimits::new(2, 1 << 20));
        assert_eq!(dropped.len(), 4);
        assert_eq!(history.len(), 2);
        assert_eq!(history.entries()[0].text.as_deref(), Some("entry-6"));
    }

    #[test]
    fn touch_pin_remove_and_clear_behave_as_documented() {
        let mut history = ClipboardHistory::new(ClipboardLimits::new(5, 1 << 20));
        history.push(entry("one", 1), 1);
        history.push(entry("two", 2), 2);
        let one = ClipboardEntry::text("one", 1).id;
        assert!(history.touch(&one, 30));
        assert!(!history.touch("missing", 31));
        assert_eq!(history.entries()[0].id, one);
        assert!(history.remove(&one));
        assert!(!history.remove(&one));
        assert_eq!(history.len(), 1);

        history.push(entry("kept", 40), 40);
        let kept = ClipboardEntry::text("kept", 40).id;
        history.set_pinned(&kept, true);
        history.push(entry("other", 41), 41);
        // "two" (never removed) and "other" go, the pinned entry stays.
        assert_eq!(history.clear(true).len(), 2);
        assert_eq!(history.len(), 1);
        assert_eq!(history.entries()[0].id, kept);
        assert_eq!(history.clear(false).len(), 1);
        assert!(history.is_empty());
    }

    #[test]
    fn an_entry_that_does_not_fit_is_reported_as_evicted() {
        let mut history = ClipboardHistory::new(ClipboardLimits::new(1, 1 << 20));
        history.push(entry("first", 1), 1);
        history.set_pinned(&ClipboardEntry::text("first", 1).id, true);
        let second = entry("second", 2);
        let id = second.id.clone();
        // The bounds keep one entry and it is pinned, so the new one cannot
        // stay. Reporting this keeps the database and the model in step.
        assert_eq!(history.push(second, 2), PushOutcome::Evicted { id });
        assert_eq!(history.len(), 1);
    }

    #[test]
    fn rebuild_from_rows_restores_the_display_order() {
        let rows = vec![
            entry("old", 1),
            entry("pinned", 2).with_pinned(true),
            entry("new", 3),
            ClipboardEntry::text("   ", 4),
        ];
        let history = ClipboardHistory::from_entries(ClipboardLimits::default(), rows);
        let texts: Vec<&str> = history
            .entries()
            .iter()
            .filter_map(|item| item.text.as_deref())
            .collect();
        assert_eq!(texts, vec!["pinned", "new", "old"]);
    }

    #[test]
    fn image_placeholders_keep_their_size_out_of_the_text_field() {
        let image = ClipboardEntry::image(2048, b"png-bytes", 5);
        assert_eq!(image.kind, ClipboardKind::Image);
        assert_eq!(image.text, None);
        assert_eq!(image.byte_size, 2048);
        // The preview carries a stable key, not a sentence: the front end
        // renders the localized placeholder with the size it already has.
        assert_eq!(image.preview(40), "clipboard.imageSize");
        // The fingerprint, not the reported size, decides identity: the same
        // image copied twice is one entry, a different image is another.
        assert_ne!(
            image.content_hash,
            ClipboardEntry::image(2048, b"other-bytes", 5).content_hash,
            "a different fingerprint is a different image"
        );
        assert_eq!(
            image.content_hash,
            ClipboardEntry::image(9999, b"png-bytes", 6).content_hash
        );
    }

    #[test]
    fn previews_flatten_control_characters_and_respect_the_width() {
        let multiline = ClipboardEntry::text("first\nsecond\tline", 1);
        assert_eq!(multiline.preview(80), "first second line");
        assert_eq!(multiline.preview(6), "first…");
        assert_eq!(multiline.preview(0), "first second line");
        let chinese = ClipboardEntry::text("备忘录内容测试", 1);
        assert_eq!(chinese.preview(4), "备忘录…");
        assert_eq!(chinese.preview(7), "备忘录内容测试");
    }

    #[test]
    fn serialization_round_trips() {
        let original = ClipboardEntry::text("往返测试", 12).with_pinned(true);
        let json = serde_json::to_string(&original).expect("serialize");
        let restored: ClipboardEntry = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(restored, original);
        assert!(json.contains("\"text\""), "the kind is spelled out: {json}");

        let image = ClipboardEntry::image(16, b"abc", 13);
        let json = serde_json::to_string(&image).expect("serialize");
        let restored: ClipboardEntry = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(restored, image);

        let outcome = PushOutcome::MovedToTop {
            id: "clip:1".to_string(),
        };
        let json = serde_json::to_string(&outcome).expect("serialize");
        assert_eq!(
            serde_json::from_str::<PushOutcome>(&json).expect("deserialize"),
            outcome
        );
        assert_eq!(outcome.entry_id(), Some("clip:1"));
        assert!(outcome.is_stored());
        assert_eq!(
            PushOutcome::Rejected {
                reason: RejectReason::Disabled
            }
            .entry_id(),
            None
        );
    }

    #[test]
    fn kind_names_round_trip() {
        for kind in [ClipboardKind::Text, ClipboardKind::Image] {
            assert_eq!(ClipboardKind::parse(kind.as_str()), Some(kind));
        }
        assert_eq!(ClipboardKind::parse("Text"), None);
        assert_eq!(ClipboardKind::parse(""), None);
    }

    #[test]
    fn the_eviction_helper_is_order_independent() {
        let limits = ClipboardLimits::new(2, 1 << 20);
        let a = entry("a", 1);
        let b = entry("b", 2);
        let c = entry("c", 3);
        let forward = evictions(&[a.clone(), b.clone(), c.clone()], &limits);
        let backward = evictions(&[c.clone(), b.clone(), a.clone()], &limits);
        assert_eq!(forward.len(), 1);
        assert_eq!(forward, backward);
        assert_eq!(forward[0].id, a.id);
        assert!(evictions(&[b, c], &limits).is_empty());
    }

    #[test]
    fn classify_text_distinguishes_links_colors_code_and_plain_text() {
        assert_eq!(
            classify_text("https://example.com/docs"),
            ClipboardContentType::Link
        );
        assert_eq!(
            classify_text("http://localhost:8080"),
            ClipboardContentType::Link
        );
        assert_eq!(
            classify_text("not a link https://example.com"),
            ClipboardContentType::Text
        );
        assert_eq!(classify_text("#ff00aa"), ClipboardContentType::Color);
        assert_eq!(classify_text("#abc"), ClipboardContentType::Color);
        assert_eq!(
            classify_text("rgb(12, 34, 56)"),
            ClipboardContentType::Color
        );
        assert_eq!(
            classify_text("hsl(120, 100%, 50%)"),
            ClipboardContentType::Color
        );
        assert_eq!(
            classify_text("fn main() {\n    let x = 1;\n}"),
            ClipboardContentType::Code
        );
        assert_eq!(
            classify_text("const foo = () => bar;"),
            ClipboardContentType::Code
        );
        assert_eq!(classify_text("普通备忘录文本"), ClipboardContentType::Text);
        assert_eq!(
            ClipboardEntry::image(64, b"img", 1).content_type(),
            ClipboardContentType::Image
        );
    }

    #[test]
    fn content_type_names_round_trip() {
        for kind in [
            ClipboardContentType::Text,
            ClipboardContentType::Link,
            ClipboardContentType::Code,
            ClipboardContentType::Color,
            ClipboardContentType::Image,
        ] {
            assert_eq!(ClipboardContentType::parse(kind.as_str()), Some(kind));
        }
        assert_eq!(ClipboardContentType::parse("unknown"), None);
    }

    #[test]
    fn filter_toggle_pin_and_clear_helpers_work_together() {
        let mut history = ClipboardHistory::new(ClipboardLimits::new(20, 1 << 20));
        let link = entry("https://example.com", 1);
        let link_id = link.id.clone();
        let color = entry("#336699", 2);
        let code = entry("export const answer = 42;", 3);
        let note = entry("购物清单", 4);
        history.push(link, 1);
        history.push(color, 2);
        history.push(code, 3);
        history.push(note, 4);
        history.push(ClipboardEntry::image(128, b"pic", 5), 5);

        assert_eq!(
            history
                .filter("", Some(ClipboardContentType::Link), false)
                .len(),
            1
        );
        assert_eq!(
            history
                .filter("", Some(ClipboardContentType::Color), false)
                .len(),
            1
        );
        assert_eq!(
            history
                .filter("", Some(ClipboardContentType::Code), false)
                .len(),
            1
        );
        assert_eq!(
            history
                .filter("", Some(ClipboardContentType::Text), false)
                .len(),
            1
        );
        assert_eq!(
            history
                .filter("", Some(ClipboardContentType::Image), false)
                .len(),
            1
        );
        assert_eq!(
            history
                .filter("EXAMPLE", Some(ClipboardContentType::Link), false)
                .len(),
            1
        );

        let (pinned, evicted) = history.toggle_pinned(&link_id);
        assert!(pinned);
        assert!(evicted.is_empty());
        assert_eq!(history.pinned_count(), 1);
        assert_eq!(history.unpinned_count(), 4);
        assert_eq!(history.filter("", None, true).len(), 1);

        let removed_unpinned = history.clear_unpinned();
        assert_eq!(removed_unpinned.len(), 4);
        assert_eq!(history.len(), 1);
        assert_eq!(history.clear_all().len(), 1);
        assert!(history.is_empty());
    }
}

#[cfg(test)]
mod privacy_tests {
    use super::*;

    fn enabled_policy() -> ClipboardPolicy {
        ClipboardPolicy {
            enabled: true,
            rules: Vec::new(),
            retention: RetentionPolicy::default(),
        }
    }

    #[test]
    fn capturing_is_off_until_the_user_turns_it_on() {
        let privacy = ClipboardPrivacy::default();
        assert!(!privacy.is_enabled());
        assert_eq!(
            privacy.decide(&SourceApp::new("Safari")),
            CaptureDecision::Disabled
        );

        let privacy = ClipboardPrivacy::new(enabled_policy());
        assert!(privacy.is_enabled());
        assert_eq!(
            privacy.decide(&SourceApp::new("Safari")),
            CaptureDecision::Capture
        );
    }

    #[test]
    fn pausing_stops_capturing_and_resuming_continues() {
        let mut privacy = ClipboardPrivacy::new(enabled_policy());
        privacy.pause();
        assert!(privacy.is_paused());
        assert_eq!(
            privacy.decide(&SourceApp::new("Safari")),
            CaptureDecision::Paused
        );
        privacy.resume();
        assert!(!privacy.is_paused());
        assert!(privacy.decide(&SourceApp::new("Safari")).is_capture());
    }

    #[test]
    fn a_paused_policy_stays_paused_even_when_capturing_is_off() {
        let mut privacy = ClipboardPrivacy::default();
        privacy.pause();
        assert_eq!(
            privacy.decide(&SourceApp::new("Safari")),
            CaptureDecision::Disabled,
            "the master switch is checked before the pause"
        );
    }

    #[test]
    fn the_default_rules_exclude_the_well_known_secret_keepers() {
        let privacy = ClipboardPrivacy::new(ClipboardPolicy {
            enabled: true,
            rules: default_sensitive_rules(),
            retention: RetentionPolicy::default(),
        });
        for name in ["1Password", "Bitwarden", "LastPass", "KeePassXC"] {
            let decision = privacy.decide(&SourceApp::new(name));
            assert!(
                matches!(decision, CaptureDecision::Excluded { .. }),
                "{name} must not be captured, got {decision:?}"
            );
        }
        assert!(
            privacy.decide(&SourceApp::new("Safari")).is_capture(),
            "an ordinary application is still captured"
        );
    }

    #[test]
    fn rules_match_the_process_name_and_the_bundle_id() {
        let rule = SensitiveAppRule::new(
            "by-bundle",
            RuleAction::Exclude,
            10,
            vec![AppPattern::Exact(String::from("com.example.secret"))],
        );
        assert!(rule.matches(&SourceApp::new("Anything").with_bundle_id("com.example.secret")));
        assert!(rule.matches(&SourceApp::new("com.example.secret")));
        assert!(!rule.matches(&SourceApp::new("Other")));
    }

    #[test]
    fn rule_matching_ignores_case() {
        let rule = SensitiveAppRule::new(
            "case",
            RuleAction::Exclude,
            10,
            vec![AppPattern::Exact(String::from("1password"))],
        );
        assert!(rule.matches(&SourceApp::new("1PassWord")));
        assert!(rule.matches(&SourceApp::new("1PASSWORD")));
    }

    #[test]
    fn glob_patterns_match_any_run_of_characters() {
        let pattern = AppPattern::Glob(String::from("*secret*"));
        assert!(pattern.matches("my-secret-store"));
        assert!(pattern.matches("secret"));
        assert!(pattern.matches("SECRET-THING"));
        assert!(!pattern.matches("public-notes"));

        let single = AppPattern::Glob(String::from("app?v?.app"));
        assert!(single.matches("app1v2.app"));
        assert!(!single.matches("app12v3.app"));
        assert!(!single.matches("apxv1.app"));
    }

    #[test]
    fn an_exclude_rule_wins_over_an_allow_rule() {
        let mut privacy = ClipboardPrivacy::new(enabled_policy());
        privacy.set_policy(ClipboardPolicy {
            enabled: true,
            rules: vec![
                SensitiveAppRule::new(
                    "allow",
                    RuleAction::AllowOnly,
                    100,
                    vec![AppPattern::Contains(String::from("safe"))],
                ),
                SensitiveAppRule::new(
                    "exclude",
                    RuleAction::Exclude,
                    10,
                    vec![AppPattern::Contains(String::from("secret"))],
                ),
            ],
            retention: RetentionPolicy::default(),
        });
        let decision = privacy.decide(&SourceApp::new("safe-secret"));
        assert_eq!(
            decision,
            CaptureDecision::Excluded {
                rule_id: "exclude".to_string()
            }
        );
    }

    #[test]
    fn an_allow_rule_turns_the_policy_into_an_allow_list() {
        let mut privacy = ClipboardPrivacy::new(enabled_policy());
        privacy.set_policy(ClipboardPolicy {
            enabled: true,
            rules: vec![SensitiveAppRule::new(
                "allow-only",
                RuleAction::AllowOnly,
                100,
                vec![AppPattern::Exact(String::from("Terminal"))],
            )],
            retention: RetentionPolicy::default(),
        });
        assert!(privacy.decide(&SourceApp::new("Terminal")).is_capture());
        assert_eq!(
            privacy.decide(&SourceApp::new("Safari")),
            CaptureDecision::Excluded {
                rule_id: DEFAULT_DENY_RULE_ID.to_string()
            },
            "everything else is dropped once an allow rule exists"
        );
    }

    #[test]
    fn the_highest_priority_matching_rule_is_reported() {
        let mut privacy = ClipboardPrivacy::new(enabled_policy());
        privacy.set_policy(ClipboardPolicy {
            enabled: true,
            rules: vec![
                SensitiveAppRule::new(
                    "low",
                    RuleAction::Exclude,
                    1,
                    vec![AppPattern::Contains(String::from("bank"))],
                ),
                SensitiveAppRule::new(
                    "high",
                    RuleAction::Exclude,
                    50,
                    vec![AppPattern::Contains(String::from("bank"))],
                ),
            ],
            retention: RetentionPolicy::default(),
        });
        assert_eq!(
            privacy.decide(&SourceApp::new("MyBank")),
            CaptureDecision::Excluded {
                rule_id: "high".to_string()
            }
        );
    }

    #[test]
    fn the_rule_order_does_not_change_the_decision() {
        let rules = vec![
            SensitiveAppRule::new(
                "a",
                RuleAction::Exclude,
                10,
                vec![AppPattern::Contains(String::from("key"))],
            ),
            SensitiveAppRule::new(
                "b",
                RuleAction::Exclude,
                10,
                vec![AppPattern::Contains(String::from("key"))],
            ),
        ];
        let mut forward = ClipboardPrivacy::new(enabled_policy());
        forward.set_policy(ClipboardPolicy {
            enabled: true,
            rules: rules.clone(),
            retention: RetentionPolicy::default(),
        });
        let mut backward = ClipboardPrivacy::new(enabled_policy());
        let mut reversed = rules;
        reversed.reverse();
        backward.set_policy(ClipboardPolicy {
            enabled: true,
            rules: reversed,
            retention: RetentionPolicy::default(),
        });
        assert_eq!(
            forward.decide(&SourceApp::new("keychain")),
            backward.decide(&SourceApp::new("keychain"))
        );
    }

    #[test]
    fn a_blocked_capture_never_reaches_the_history() {
        let mut privacy = ClipboardPrivacy::new(enabled_policy());
        privacy.set_policy(ClipboardPolicy {
            enabled: true,
            rules: vec![SensitiveAppRule::new(
                "exclude",
                RuleAction::Exclude,
                10,
                vec![AppPattern::Contains(String::from("secret"))],
            )],
            retention: RetentionPolicy::default(),
        });
        let mut history = ClipboardHistory::default();
        let outcome = privacy.admit(
            &mut history,
            ClipboardEntry::text("a secret", 1),
            1,
            &SourceApp::new("SecretApp"),
        );
        assert_eq!(
            outcome,
            AdmitOutcome::Skipped(CaptureDecision::Excluded {
                rule_id: "exclude".to_string()
            })
        );
        assert!(history.is_empty());
        assert!(!outcome.is_stored());
    }

    #[test]
    fn an_allowed_capture_is_stored() {
        let privacy = ClipboardPrivacy::new(enabled_policy());
        let mut history = ClipboardHistory::default();
        let outcome = privacy.admit(
            &mut history,
            ClipboardEntry::text("hello", 1),
            1,
            &SourceApp::new("Notes"),
        );
        assert!(outcome.is_stored());
        assert_eq!(history.len(), 1);
    }

    #[test]
    fn a_paused_policy_drops_the_capture() {
        let mut privacy = ClipboardPrivacy::new(enabled_policy());
        privacy.pause();
        let mut history = ClipboardHistory::default();
        let outcome = privacy.admit(
            &mut history,
            ClipboardEntry::text("hello", 1),
            1,
            &SourceApp::new("Notes"),
        );
        assert_eq!(outcome, AdmitOutcome::Skipped(CaptureDecision::Paused));
        assert!(history.is_empty());
    }

    #[test]
    fn old_entries_are_evicted_by_the_retention_policy() {
        let mut history = ClipboardHistory::new(ClipboardLimits::new(50, 1 << 20));
        history.push(ClipboardEntry::text("old", 100), 100);
        history.push(ClipboardEntry::text("new", 500), 500);

        let privacy = ClipboardPrivacy::new(ClipboardPolicy {
            enabled: true,
            rules: Vec::new(),
            retention: RetentionPolicy::new(50, 300),
        });
        let dropped = privacy.apply_retention(&mut history, 600);
        assert_eq!(dropped.len(), 1);
        assert_eq!(dropped[0].text.as_deref(), Some("old"));
        assert_eq!(history.len(), 1);
        assert_eq!(history.entries()[0].text.as_deref(), Some("new"));
    }

    #[test]
    fn a_pinned_entry_survives_the_age_bound() {
        let mut history = ClipboardHistory::new(ClipboardLimits::new(50, 1 << 20));
        let pinned = ClipboardEntry::text("keep", 100);
        let pinned_id = pinned.id.clone();
        history.push(pinned, 100);
        history.set_pinned(&pinned_id, true);
        history.push(ClipboardEntry::text("drop", 100), 100);

        let dropped = history.evict_expired(10_000, 60);
        assert_eq!(dropped.len(), 1);
        assert_eq!(dropped[0].text.as_deref(), Some("drop"));
        assert!(history.find(&pinned_id).is_some());
    }

    #[test]
    fn the_retention_policy_also_bounds_the_item_count() {
        let mut history = ClipboardHistory::new(ClipboardLimits::new(50, 1 << 20));
        for now in 1..=5 {
            history.push(ClipboardEntry::text(format!("entry-{now}"), now), now);
        }
        let privacy = ClipboardPrivacy::new(ClipboardPolicy {
            enabled: true,
            rules: Vec::new(),
            retention: RetentionPolicy::new(2, 0),
        });
        let dropped = privacy.apply_retention(&mut history, 10);
        assert_eq!(dropped.len(), 3);
        assert_eq!(history.len(), 2);
    }

    #[test]
    fn an_age_bound_of_zero_never_expires_anything() {
        let mut history = ClipboardHistory::default();
        history.push(ClipboardEntry::text("old", 1), 1);
        assert!(history.evict_expired(1_000_000, 0).is_empty());
        assert_eq!(history.len(), 1);
    }

    #[test]
    fn the_policy_round_trips_through_serialization() {
        let privacy = ClipboardPrivacy::new(ClipboardPolicy {
            enabled: true,
            rules: default_sensitive_rules(),
            retention: RetentionPolicy::new(10, 60),
        });
        let json = serde_json::to_string(&privacy).expect("serialize");
        let restored: ClipboardPrivacy = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(restored, privacy);
    }

    #[test]
    fn retention_policy_validation_rejects_negative_age() {
        assert!(RetentionPolicy::new(10, 0).is_valid());
        assert!(RetentionPolicy::new(10, 3600).is_valid());
        assert!(!RetentionPolicy::new(10, -1).is_valid());
        assert!(!RetentionPolicy::new(10, -1).expires_by_age());
    }
}
