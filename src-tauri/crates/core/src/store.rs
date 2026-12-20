use std::path::Path;

use rusqlite::ffi::ErrorCode;
use rusqlite::{params, Connection};

use crate::index::UsageMap;
use crate::link;
use crate::model::Command;

const SCHEMA_VERSION: i32 = 2;
/// Search history is a convenience list, not an archive. Old entries are
/// pruned so the database cannot grow without bound.
const HISTORY_LIMIT: usize = 200;

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS settings (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS usage (
    command_id TEXT PRIMARY KEY,
    use_count INTEGER NOT NULL,
    last_used INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS command_cache (
    id TEXT PRIMARY KEY,
    kind TEXT NOT NULL,
    data TEXT NOT NULL,
    updated_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS aliases (
    command_id TEXT NOT NULL,
    alias TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    PRIMARY KEY (command_id, alias)
);
CREATE TABLE IF NOT EXISTS quick_links (
    id TEXT PRIMARY KEY,
    title TEXT NOT NULL,
    target TEXT NOT NULL,
    created_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS search_history (
    query TEXT PRIMARY KEY,
    use_count INTEGER NOT NULL,
    last_used INTEGER NOT NULL
);
";

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("database error: {0}")]
    Database(#[from] rusqlite::Error),
    #[error("serialization error: {0}")]
    Serialization(#[from] serde_json::Error),
    #[error("invalid input: {0}")]
    InvalidInput(String),
    /// The database is locked by another process. The file is intact, so it
    /// must not be moved aside.
    #[error("the database is locked by another process")]
    Locked,
    /// The database file cannot be written. The file is intact, so it must
    /// not be moved aside.
    #[error("the database file cannot be written")]
    PermissionDenied,
    /// The file is confirmed to be unusable. Only this case allows a
    /// recovery: the old files are backed up before a new database is
    /// created.
    #[error("the database file is not a usable database: {0}")]
    Corrupt(String),
    /// The schema could not be upgraded. The file is intact.
    #[error("the database could not be upgraded: {0}")]
    MigrationFailed(String),
    /// The damaged files could not be copied. Nothing is changed in that
    /// case, so the original data stays where it is.
    #[error("the database could not be backed up: {0}")]
    BackupFailed(String),
}

/// Maps a SQLite error onto the cases the application has to tell apart.
///
/// Only a confirmed corruption (`SQLITE_CORRUPT`, `SQLITE_NOTADB`) may lead
/// to a recovery. A locked or read-only database is a temporary condition
/// and must keep the user's data where it is.
fn classify(error: rusqlite::Error) -> StoreError {
    if let rusqlite::Error::SqliteFailure(inner, _) = &error {
        match inner.code {
            ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked => {
                return StoreError::Locked;
            }
            ErrorCode::PermissionDenied | ErrorCode::ReadOnly => {
                return StoreError::PermissionDenied;
            }
            ErrorCode::DatabaseCorrupt | ErrorCode::NotADatabase => {
                return StoreError::Corrupt(error.to_string());
            }
            _ => {}
        }
    }
    StoreError::Database(error)
}

/// What happened when the database was opened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OpenOutcome {
    /// The database was opened as it is.
    Opened,
    /// The file was confirmed to be corrupt. It was copied to `backup` and
    /// moved aside, and a fresh database was created.
    Recovered { backup: std::path::PathBuf },
}

pub struct Store {
    connection: Connection,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AliasEntry {
    pub command_id: String,
    pub alias: String,
    pub created_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuickLink {
    pub id: String,
    pub title: String,
    pub target: String,
    pub created_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryEntry {
    pub query: String,
    pub use_count: u32,
    pub last_used: i64,
}

/// The previous owner of an alias. It is used when an alias is edited: the
/// old row is removed in the same transaction that writes the new one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AliasEdit {
    pub command_id: String,
    pub alias: String,
    pub previous_command_id: Option<String>,
    pub previous_alias: Option<String>,
}

/// The result of an alias edit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AliasEditOutcome {
    /// The alias now points at the requested command.
    Applied,
    /// Another command already uses this alias. Nothing was written.
    Conflict { command_id: String },
}

fn stable_id(prefix: &str, parts: &[&str]) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for part in parts {
        for byte in part.as_bytes() {
            hash ^= u64::from(*byte);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
        hash ^= 0x9e37_79b9_7f4a_7c15;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{prefix}:{hash:016x}")
}

impl Store {
    pub fn open(path: &Path) -> Result<Self, StoreError> {
        let connection = Connection::open(path).map_err(classify)?;
        Self::prepare(connection)
    }

    pub fn open_in_memory() -> Result<Self, StoreError> {
        let connection = Connection::open_in_memory()?;
        Self::prepare(connection)
    }

    fn prepare(connection: Connection) -> Result<Self, StoreError> {
        connection.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA foreign_keys = ON;
             PRAGMA synchronous = NORMAL;
             PRAGMA busy_timeout = 5000;",
        )
        .map_err(classify)?;
        let version: i32 = connection
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .map_err(classify)?;
        if version < SCHEMA_VERSION {
            // A failed migration leaves the file as it was. It is not
            // corruption, so it must never trigger a recovery.
            connection
                .execute_batch(SCHEMA)
                .map_err(|error| StoreError::MigrationFailed(error.to_string()))?;
            connection
                .execute_batch(&format!("PRAGMA user_version = {SCHEMA_VERSION};"))
                .map_err(|error| StoreError::MigrationFailed(error.to_string()))?;
        }
        Ok(Store { connection })
    }

    pub fn get_setting(&self, key: &str) -> Result<Option<String>, StoreError> {
        let mut statement = self
            .connection
            .prepare("SELECT value FROM settings WHERE key = ?1")?;
        let mut rows = statement.query(params![key])?;
        match rows.next()? {
            Some(row) => Ok(Some(row.get(0)?)),
            None => Ok(None),
        }
    }

    pub fn set_setting(&self, key: &str, value: &str) -> Result<(), StoreError> {
        self.connection.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    pub fn record_use(&self, command_id: &str, now: i64) -> Result<(), StoreError> {
        self.connection.execute(
            "INSERT INTO usage (command_id, use_count, last_used) VALUES (?1, 1, ?2)
             ON CONFLICT(command_id) DO UPDATE SET
                use_count = usage.use_count + 1,
                last_used = excluded.last_used",
            params![command_id, now],
        )?;
        Ok(())
    }

    pub fn usage(&self) -> Result<UsageMap, StoreError> {
        let mut statement = self
            .connection
            .prepare("SELECT command_id, use_count, last_used FROM usage")?;
        let rows = statement.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, u32>(1)?,
                row.get::<_, i64>(2)?,
            ))
        })?;
        let mut usage = UsageMap::new();
        for row in rows {
            let (id, count, last_used) = row?;
            usage.insert(id, (count, last_used));
        }
        Ok(usage)
    }

    pub fn replace_command_cache(
        &self,
        kind: &str,
        commands: &[Command],
        now: i64,
    ) -> Result<(), StoreError> {
        let transaction = self.connection.unchecked_transaction()?;
        transaction.execute("DELETE FROM command_cache WHERE kind = ?1", params![kind])?;
        {
            let mut statement = transaction.prepare(
                "INSERT INTO command_cache (id, kind, data, updated_at) VALUES (?1, ?2, ?3, ?4)",
            )?;
            for command in commands {
                let data = serde_json::to_string(command)?;
                statement.execute(params![command.id, kind, data, now])?;
            }
        }
        transaction.commit()?;
        Ok(())
    }

    pub fn load_command_cache(&self, kind: &str) -> Result<Vec<Command>, StoreError> {
        let mut statement = self
            .connection
            .prepare("SELECT data FROM command_cache WHERE kind = ?1 ORDER BY id")?;
        let rows = statement.query_map(params![kind], |row| row.get::<_, String>(0))?;
        let mut commands = Vec::new();
        for row in rows {
            let data = row?;
            match serde_json::from_str::<Command>(&data) {
                Ok(command) => commands.push(command),
                Err(_) => continue,
            }
        }
        Ok(commands)
    }

    pub fn set_alias(
        &self,
        command_id: &str,
        alias: &str,
        now: i64,
    ) -> Result<(), StoreError> {
        let alias = alias.trim();
        if alias.is_empty() {
            return Ok(());
        }
        self.connection.execute(
            "INSERT INTO aliases (command_id, alias, created_at) VALUES (?1, ?2, ?3)
             ON CONFLICT(command_id, alias) DO UPDATE SET created_at = excluded.created_at",
            params![command_id, alias, now],
        )?;
        Ok(())
    }

    /// Applies an alias edit in a single transaction.
    ///
    /// The old row is removed and the new one written together, so a failure
    /// can never leave the user without the alias they had before. When
    /// another command already uses the alias the transaction is rolled back
    /// and the conflict is reported; the caller turns that into a message.
    pub fn apply_alias_edit(
        &self,
        edit: &AliasEdit,
        now: i64,
    ) -> Result<AliasEditOutcome, StoreError> {
        let alias = edit.alias.trim();
        if alias.is_empty() {
            return Err(StoreError::InvalidInput(
                "an alias cannot be empty".to_string(),
            ));
        }
        let transaction = self.connection.unchecked_transaction()?;
        if let (Some(previous_command), Some(previous_alias)) = (
            edit.previous_command_id.as_deref(),
            edit.previous_alias.as_deref(),
        ) {
            transaction.execute(
                "DELETE FROM aliases WHERE command_id = ?1 AND alias = ?2",
                params![previous_command, previous_alias],
            )?;
        }
        // One word points at one command. The comparison ignores ASCII case
        // so "Doc" and "doc" cannot both be used.
        let conflict: Option<String> = transaction
            .query_row(
                "SELECT command_id FROM aliases
                 WHERE alias = ?1 COLLATE NOCASE AND command_id <> ?2
                 LIMIT 1",
                params![alias, edit.command_id],
                |row| row.get(0),
            )
            .ok();
        if let Some(command_id) = conflict {
            // Nothing is committed, so the previous alias survives.
            return Ok(AliasEditOutcome::Conflict { command_id });
        }
        // The same word in another spelling must not stay behind on the same
        // command, otherwise one query would match two rows.
        transaction.execute(
            "DELETE FROM aliases
             WHERE alias = ?1 COLLATE NOCASE AND command_id = ?2 AND alias <> ?1",
            params![alias, edit.command_id],
        )?;
        transaction.execute(
            "INSERT INTO aliases (command_id, alias, created_at) VALUES (?1, ?2, ?3)
             ON CONFLICT(command_id, alias) DO UPDATE SET created_at = excluded.created_at",
            params![edit.command_id, alias, now],
        )?;
        transaction.commit()?;
        Ok(AliasEditOutcome::Applied)
    }

    pub fn remove_alias(&self, command_id: &str, alias: &str) -> Result<bool, StoreError> {
        let removed = self.connection.execute(
            "DELETE FROM aliases WHERE command_id = ?1 AND alias = ?2",
            params![command_id, alias.trim()],
        )?;
        Ok(removed > 0)
    }

    /// Removes every alias that points at a command. Used when the command
    /// itself is deleted (for example a quick link).
    pub fn remove_aliases_for_command(&self, command_id: &str) -> Result<usize, StoreError> {
        let removed = self
            .connection
            .execute("DELETE FROM aliases WHERE command_id = ?1", params![command_id])?;
        Ok(removed)
    }

    pub fn aliases(&self) -> Result<Vec<AliasEntry>, StoreError> {
        let mut statement = self
            .connection
            .prepare("SELECT command_id, alias, created_at FROM aliases ORDER BY command_id, alias")?;
        let rows = statement.query_map([], |row| {
            Ok(AliasEntry {
                command_id: row.get(0)?,
                alias: row.get(1)?,
                created_at: row.get(2)?,
            })
        })?;
        let mut aliases = Vec::new();
        for row in rows {
            aliases.push(row?);
        }
        Ok(aliases)
    }

    pub fn add_link(
        &self,
        title: &str,
        target: &str,
        now: i64,
    ) -> Result<QuickLink, StoreError> {
        let title = title.trim();
        // The same rule is used when the link is written, when it is loaded
        // into the index and when it is opened. A stored target is therefore
        // always a target the system is allowed to open.
        let target = link::validate_target(target).map_err(|error| {
            StoreError::InvalidInput(error.to_string())
        })?;
        if title.is_empty() || target.is_empty() {
            return Err(StoreError::InvalidInput(
                "a link needs a title and a target".to_string(),
            ));
        }
        // A title identifies a shortcut for the user, so re-adding the same
        // title updates the existing shortcut instead of piling up duplicates.
        let id = self
            .link_by_title(title)?
            .map(|link| link.id)
            .unwrap_or_else(|| stable_id("link", &[title, target.as_str()]));
        self.connection.execute(
            "INSERT INTO quick_links (id, title, target, created_at) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(id) DO UPDATE SET title = excluded.title, target = excluded.target",
            params![id, title, target, now],
        )?;
        Ok(QuickLink {
            id,
            title: title.to_string(),
            target: target.to_string(),
            created_at: now,
        })
    }

    /// Finds a stored shortcut by its exact title.
    pub fn link_by_title(&self, title: &str) -> Result<Option<QuickLink>, StoreError> {
        let mut statement = self
            .connection
            .prepare("SELECT id, title, target, created_at FROM quick_links WHERE title = ?1")?;
        let rows = statement.query_map(params![title.trim()], |row| {
            Ok(QuickLink {
                id: row.get(0)?,
                title: row.get(1)?,
                target: row.get(2)?,
                created_at: row.get(3)?,
            })
        })?;
        let mut found = None;
        for row in rows {
            found = Some(row?);
        }
        Ok(found)
    }

    pub fn remove_link(&self, id: &str) -> Result<bool, StoreError> {
        let removed = self.connection.execute("DELETE FROM quick_links WHERE id = ?1", params![id])?;
        Ok(removed > 0)
    }

    /// Updates a stored shortcut in place so its id (and any alias attached to
    /// that id) survives a rename.
    pub fn update_link(
        &self,
        id: &str,
        title: &str,
        target: &str,
    ) -> Result<bool, StoreError> {
        let title = title.trim();
        let target = link::validate_target(target)
            .map_err(|error| StoreError::InvalidInput(error.to_string()))?;
        if title.is_empty() || target.is_empty() {
            return Err(StoreError::InvalidInput(
                "a link needs a title and a target".to_string(),
            ));
        }
        let changed = self.connection.execute(
            "UPDATE quick_links SET title = ?2, target = ?3 WHERE id = ?1",
            params![id, title, target],
        )?;
        Ok(changed > 0)
    }

    pub fn links(&self) -> Result<Vec<QuickLink>, StoreError> {
        let mut statement = self
            .connection
            .prepare("SELECT id, title, target, created_at FROM quick_links ORDER BY title, id")?;
        let rows = statement.query_map([], |row| {
            Ok(QuickLink {
                id: row.get(0)?,
                title: row.get(1)?,
                target: row.get(2)?,
                created_at: row.get(3)?,
            })
        })?;
        let mut links = Vec::new();
        for row in rows {
            links.push(row?);
        }
        Ok(links)
    }

    pub fn record_search(&self, query: &str, now: i64) -> Result<(), StoreError> {
        let query = query.trim();
        if query.is_empty() {
            return Ok(());
        }
        self.connection.execute(
            "INSERT INTO search_history (query, use_count, last_used) VALUES (?1, 1, ?2)
             ON CONFLICT(query) DO UPDATE SET
                use_count = search_history.use_count + 1,
                last_used = excluded.last_used",
            params![query, now],
        )?;
        self.prune_search_history()?;
        Ok(())
    }

    fn prune_search_history(&self) -> Result<(), StoreError> {
        self.connection.execute(
            "DELETE FROM search_history WHERE query NOT IN (
                 SELECT query FROM search_history
                 ORDER BY last_used DESC, use_count DESC LIMIT ?1
             )",
            params![HISTORY_LIMIT as i64],
        )?;
        Ok(())
    }

    /// Deletes a single history entry.
    pub fn remove_search_history(&self, query: &str) -> Result<bool, StoreError> {
        let removed = self
            .connection
            .execute("DELETE FROM search_history WHERE query = ?1", params![query.trim()])?;
        Ok(removed > 0)
    }

    pub fn search_history(&self, limit: usize) -> Result<Vec<HistoryEntry>, StoreError> {
        let mut statement = self.connection.prepare(
            "SELECT query, use_count, last_used FROM search_history
             ORDER BY last_used DESC, use_count DESC LIMIT ?1",
        )?;
        let rows = statement.query_map(params![limit as i64], |row| {
            Ok(HistoryEntry {
                query: row.get(0)?,
                use_count: row.get(1)?,
                last_used: row.get(2)?,
            })
        })?;
        let mut history = Vec::new();
        for row in rows {
            history.push(row?);
        }
        Ok(history)
    }

    pub fn clear_search_history(&self) -> Result<(), StoreError> {
        self.connection.execute("DELETE FROM search_history", [])?;
        Ok(())
    }

    /// Runs a quick integrity check. It returns false when the file is
    /// damaged beyond what SQLite can read.
    pub fn integrity_check(&self) -> Result<bool, StoreError> {
        let result: String = self
            .connection
            .query_row("PRAGMA quick_check(1)", [], |row| row.get(0))
            .map_err(classify)?;
        Ok(result.eq_ignore_ascii_case("ok"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Command;

    #[test]
    fn settings_round_trip() {
        let store = Store::open_in_memory().expect("store");
        assert_eq!(store.get_setting("hotkey").expect("read"), None);
        store.set_setting("hotkey", "Alt+Space").expect("write");
        store.set_setting("hotkey", "Ctrl+Space").expect("write");
        assert_eq!(
            store.get_setting("hotkey").expect("read"),
            Some("Ctrl+Space".into())
        );
    }

    #[test]
    fn usage_accumulates() {
        let store = Store::open_in_memory().expect("store");
        store.record_use("app:one", 100).expect("record");
        store.record_use("app:one", 200).expect("record");
        store.record_use("app:two", 150).expect("record");
        let usage = store.usage().expect("usage");
        assert_eq!(usage.get("app:one"), Some(&(2, 200)));
        assert_eq!(usage.get("app:two"), Some(&(1, 150)));
    }

    #[test]
    fn command_cache_replaces_previous_entries() {
        let store = Store::open_in_memory().expect("store");
        let first = vec![Command::app("/a.app", Some("a".into()), "A")];
        store.replace_command_cache("app", &first, 1).expect("write");
        let second = vec![
            Command::app("/b.app", Some("b".into()), "B"),
            Command::app("/c.app", Some("c".into()), "C"),
        ];
        store.replace_command_cache("app", &second, 2).expect("write");
        let loaded = store.load_command_cache("app").expect("read");
        assert_eq!(loaded.len(), 2);
        assert_eq!(loaded[0].id, "app:b");
        assert_eq!(loaded[1].title, "C");
    }

    #[test]
    fn store_survives_reopen() {
        let directory = tempfile::tempdir().expect("tempdir");
        let path = directory.path().join("flickdash.sqlite3");
        {
            let store = Store::open(&path).expect("open");
            store.set_setting("theme", "dark").expect("write");
            store.record_use("app:one", 10).expect("record");
        }
        let store = Store::open(&path).expect("reopen");
        assert_eq!(store.get_setting("theme").expect("read"), Some("dark".into()));
        assert_eq!(store.usage().expect("usage").get("app:one"), Some(&(1, 10)));
    }

    #[test]
    fn preferences_survive_reopen() {
        let directory = tempfile::tempdir().expect("tempdir");
        let path = directory.path().join("flickdash.sqlite3");
        let link_id = {
            let store = Store::open(&path).expect("open");
            store
                .set_setting("hotkey", "ctrl+alt+space")
                .expect("hotkey");
            store
                .set_setting("search.sensitivity", "high")
                .expect("sensitivity");
            store.set_alias("app:two", "聊天", 10).expect("alias");
            store
                .add_link("Docs", "https://example.com", 11)
                .expect("link");
            store.record_search("doc", 12).expect("history");
            store.add_link("Docs", "https://example.com", 11)
                .expect("link")
                .id
        };

        let store = Store::open(&path).expect("reopen");
        assert_eq!(
            store.get_setting("hotkey").expect("read"),
            Some("ctrl+alt+space".into())
        );
        assert_eq!(
            store.get_setting("search.sensitivity").expect("read"),
            Some("high".into())
        );
        let aliases = store.aliases().expect("aliases");
        assert_eq!(aliases.len(), 1);
        assert_eq!(aliases[0].alias, "聊天");
        let links = store.links().expect("links");
        assert_eq!(links.len(), 1);
        assert_eq!(links[0].id, link_id);
        let history = store.search_history(5).expect("history");
        assert_eq!(history.len(), 1);
        assert_eq!(history[0].query, "doc");
    }

    #[test]
    fn aliases_round_trip() {
        let store = Store::open_in_memory().expect("store");
        store.set_alias("app:one", "微信", 10).expect("write");
        store.set_alias("app:one", "聊天", 11).expect("write");
        store.set_alias("app:two", "微信", 12).expect("write");
        let aliases = store.aliases().expect("read");
        assert_eq!(aliases.len(), 3);
        assert_eq!(aliases[0].command_id, "app:one");
        assert_eq!(aliases[0].alias, "微信");
        assert_eq!(aliases[1].alias, "聊天");
        assert!(store.remove_alias("app:one", "微信").expect("remove"));
        assert!(!store.remove_alias("app:one", "微信").expect("remove"));
        assert_eq!(store.aliases().expect("read").len(), 2);
    }

    #[test]
    fn aliases_ignore_blank_input() {
        let store = Store::open_in_memory().expect("store");
        store.set_alias("app:one", "   ", 10).expect("write");
        assert!(store.aliases().expect("read").is_empty());
    }

    #[test]
    fn links_are_stable_and_removable() {
        let store = Store::open_in_memory().expect("store");
        let first = store.add_link("Docs", "https://example.com", 10).expect("add");
        let again = store.add_link("Docs", "https://example.com", 20).expect("add");
        assert_eq!(first.id, again.id);
        assert_eq!(store.links().expect("read").len(), 1);
        store.add_link("Other", "https://other.example", 21).expect("add");
        assert_eq!(store.links().expect("read").len(), 2);
        assert!(store.remove_link(&first.id).expect("remove"));
        assert_eq!(store.links().expect("read").len(), 1);
    }

    #[test]
    fn links_require_title_and_target() {
        let store = Store::open_in_memory().expect("store");
        assert!(store.add_link("", "https://example.com", 10).is_err());
        assert!(store.add_link("Docs", "  ", 10).is_err());
    }

    #[test]
    fn readding_a_title_updates_the_shortcut() {
        let store = Store::open_in_memory().expect("store");
        let first = store.add_link("Docs", "https://example.com", 10).expect("add");
        let updated = store.add_link("Docs", "https://example.org", 20).expect("add");
        assert_eq!(first.id, updated.id);
        assert_eq!(store.links().expect("read").len(), 1);
        let stored = store.link_by_title("Docs").expect("read").expect("present");
        assert_eq!(stored.target, "https://example.org");
        assert!(store.link_by_title("Missing").expect("read").is_none());
    }

    #[test]
    fn search_history_ranks_by_recency() {
        let store = Store::open_in_memory().expect("store");
        store.record_search("first", 10).expect("record");
        store.record_search("second", 20).expect("record");
        store.record_search("first", 30).expect("record");
        let history = store.search_history(10).expect("read");
        assert_eq!(history[0].query, "first");
        assert_eq!(history[0].use_count, 2);
        assert_eq!(history[1].query, "second");
        assert_eq!(store.search_history(1).expect("read").len(), 1);
        store.clear_search_history().expect("clear");
        assert!(store.search_history(10).expect("read").is_empty());
    }

    #[test]
    fn search_history_skips_blank_queries() {
        let store = Store::open_in_memory().expect("store");
        store.record_search("  ", 10).expect("record");
        assert!(store.search_history(10).expect("read").is_empty());
    }

    #[test]
    fn search_history_is_bounded_and_can_delete_one_entry() {
        let store = Store::open_in_memory().expect("store");
        for index in 0..(HISTORY_LIMIT + 25) {
            store
                .record_search(&format!("query-{index}"), index as i64)
                .expect("record");
        }
        let history = store.search_history(HISTORY_LIMIT + 100).expect("read");
        assert_eq!(history.len(), HISTORY_LIMIT);
        assert_eq!(history[0].query, format!("query-{}", HISTORY_LIMIT + 24));

        assert!(store
            .remove_search_history(&history[0].query)
            .expect("remove"));
        assert!(!store.remove_search_history("missing").expect("remove"));
        assert_eq!(
            store.search_history(HISTORY_LIMIT).expect("read").len(),
            HISTORY_LIMIT - 1
        );
    }

    #[test]
    fn an_alias_edit_moves_the_alias_in_one_step() {
        let store = Store::open_in_memory().expect("store");
        store.set_alias("app:one", "chat", 10).expect("write");
        let outcome = store
            .apply_alias_edit(
                &AliasEdit {
                    command_id: "app:two".to_string(),
                    alias: "chat".to_string(),
                    previous_command_id: Some("app:one".to_string()),
                    previous_alias: Some("chat".to_string()),
                },
                20,
            )
            .expect("edit");
        assert_eq!(outcome, AliasEditOutcome::Applied);
        let aliases = store.aliases().expect("read");
        assert_eq!(aliases.len(), 1);
        assert_eq!(aliases[0].command_id, "app:two");
        assert_eq!(aliases[0].alias, "chat");
    }

    #[test]
    fn a_conflicting_alias_keeps_the_old_entry() {
        let store = Store::open_in_memory().expect("store");
        store.set_alias("app:one", "chat", 10).expect("write");
        store.set_alias("app:two", "mail", 10).expect("write");
        let outcome = store
            .apply_alias_edit(
                &AliasEdit {
                    command_id: "app:three".to_string(),
                    alias: "mail".to_string(),
                    previous_command_id: Some("app:one".to_string()),
                    previous_alias: Some("chat".to_string()),
                },
                20,
            )
            .expect("edit");
        assert_eq!(
            outcome,
            AliasEditOutcome::Conflict {
                command_id: "app:two".to_string()
            }
        );
        let aliases = store.aliases().expect("read");
        assert_eq!(aliases.len(), 2, "nothing may be written on a conflict");
        assert!(aliases
            .iter()
            .any(|entry| entry.command_id == "app:one" && entry.alias == "chat"));
    }

    #[test]
    fn a_new_spelling_replaces_the_old_one_on_the_same_command() {
        let store = Store::open_in_memory().expect("store");
        store.set_alias("app:one", "Chat", 10).expect("write");
        let outcome = store
            .apply_alias_edit(
                &AliasEdit {
                    command_id: "app:one".to_string(),
                    alias: "chat".to_string(),
                    previous_command_id: None,
                    previous_alias: None,
                },
                20,
            )
            .expect("edit");
        assert_eq!(outcome, AliasEditOutcome::Applied);
        let aliases = store.aliases().expect("read");
        assert_eq!(aliases.len(), 1);
        assert_eq!(aliases[0].alias, "chat");
    }

    #[test]
    fn updating_a_link_keeps_its_id_and_aliases() {
        let store = Store::open_in_memory().expect("store");
        let link = store.add_link("Docs", "https://example.com", 10).expect("add");
        store.set_alias(&link.id, "文档", 11).expect("alias");
        assert!(store
            .update_link(&link.id, "Documentation", "https://example.org")
            .expect("update"));
        assert!(!store
            .update_link("missing", "Title", "https://example.com")
            .expect("update"));
        let stored = store.link_by_title("Documentation").expect("read").expect("found");
        assert_eq!(stored.id, link.id);
        assert_eq!(stored.target, "https://example.org");
        assert_eq!(store.aliases().expect("aliases").len(), 1);
        assert_eq!(
            store.remove_aliases_for_command(&link.id).expect("cleanup"),
            1
        );
        assert!(store.aliases().expect("aliases").is_empty());
    }
}
