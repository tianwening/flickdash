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
        }
    }

    pub fn with_pinned(mut self, pinned: bool) -> Self {
        self.pinned = pinned;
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

    /// A short single-line preview for the list. Newlines would break the row
    /// height, so they become spaces and the text is clipped.
    pub fn preview(&self, max_chars: usize) -> String {
        let text = match self.kind {
            ClipboardKind::Text => self.text.clone().unwrap_or_default(),
            ClipboardKind::Image => format!("图片 · {} B", self.byte_size),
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
        assert_eq!(image.preview(40), "图片 · 2048 B");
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
}
