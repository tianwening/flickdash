use std::borrow::Borrow;
use std::path::{Path, PathBuf};

use rusqlite::ffi::ErrorCode;
use rusqlite::{params, Connection, OptionalExtension};

use crate::clipboard::{
    ClipboardEntry, ClipboardHistory, ClipboardKind, ClipboardLimits, PushOutcome, RejectReason,
    SourceApp,
};
use crate::command_hotkey::CommandHotkey;
use crate::index::UsageMap;
use crate::link;
use crate::model::Command;
use crate::notes::{derive_note_title, Note};
use crate::snippet::{Snippet, SnippetLibrary, SnippetOutcome};

const SCHEMA_VERSION: i32 = 10;
/// Search history is a convenience list, not an archive. Old entries are
/// pruned so the database cannot grow without bound.
const HISTORY_LIMIT: usize = 200;
/// The `LIMIT` value that asks SQLite for every row. A negative limit means
/// "no limit", which is what the clipboard paths want: the bounds that decide
/// what is kept are applied in Rust, not by the read.
const NO_LIMIT: i64 = -1;

/// The statements that bring a database to schema version 2.
///
/// Everything is `CREATE TABLE IF NOT EXISTS`, so the step is idempotent and
/// never touches the rows a version 1 database already holds.
const SCHEMA_V2: &str = "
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

/// The statements that bring a database to schema version 3.
///
/// Like the v2 step this only creates tables, so an upgrade never rewrites or
/// drops a row a version 2 database already holds.
const SCHEMA_V3: &str = "
CREATE TABLE IF NOT EXISTS clipboard_items (
    id TEXT PRIMARY KEY,
    kind TEXT NOT NULL,
    content_hash TEXT NOT NULL,
    text TEXT,
    byte_size INTEGER NOT NULL,
    pinned INTEGER NOT NULL,
    created_at INTEGER NOT NULL,
    last_used INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS clipboard_items_used ON clipboard_items (pinned DESC, last_used DESC);
CREATE UNIQUE INDEX IF NOT EXISTS clipboard_items_content ON clipboard_items (content_hash);
CREATE TABLE IF NOT EXISTS snippets (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    keyword TEXT NOT NULL,
    body TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);
CREATE UNIQUE INDEX IF NOT EXISTS snippets_keyword ON snippets (keyword COLLATE NOCASE);
";

const SCHEMA_V7: &str = "
CREATE TABLE IF NOT EXISTS notes (
    id TEXT PRIMARY KEY,
    title TEXT NOT NULL,
    content TEXT NOT NULL,
    daily_date TEXT,
    pinned INTEGER NOT NULL DEFAULT 0 CHECK(pinned IN (0,1)),
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS notes_updated ON notes (pinned DESC, updated_at DESC);
CREATE UNIQUE INDEX IF NOT EXISTS notes_daily_date ON notes (daily_date) WHERE daily_date IS NOT NULL;
";

const SCHEMA_V8: &str = "
CREATE TABLE IF NOT EXISTS favorites (
    command_id TEXT PRIMARY KEY,
    sort_order INTEGER NOT NULL,
    created_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS favorites_order ON favorites (sort_order ASC, created_at ASC);
";

const SCHEMA_V9: &str = "
CREATE TABLE IF NOT EXISTS plugin_permissions (
    plugin_id TEXT NOT NULL COLLATE NOCASE,
    permission TEXT NOT NULL,
    granted INTEGER NOT NULL DEFAULT 0 CHECK(granted IN (0,1)),
    PRIMARY KEY (plugin_id, permission)
);
";

/// One ordered upgrade step.
///
/// `to` is the `user_version` the database carries once the step has run, and
/// `sql` has to work on every database that is older than `to`. Steps are
/// applied in order, so a version 3 change appends
/// `MigrationStep { to: 3, sql: … }` here and raises `SCHEMA_VERSION`; the
/// loop below needs no other change.
struct MigrationStep {
    to: i32,
    sql: &'static str,
}

/// The upgrade path of the preferences database.
const MIGRATIONS: &[MigrationStep] = &[
    // … → v2: a v1 database keeps its settings, usage counters and command
    // cache; this step adds aliases, quick_links and search_history.
    MigrationStep {
        to: 2,
        sql: SCHEMA_V2,
    },
    // … → v3: a v2 database keeps everything it holds; this step adds the
    // clipboard history and the text snippets.
    MigrationStep {
        to: 3,
        sql: SCHEMA_V3,
    },
    MigrationStep {
        to: 4,
        sql: "CREATE TABLE IF NOT EXISTS plugins (
            id TEXT PRIMARY KEY COLLATE NOCASE,
            version TEXT,
            preferences TEXT NOT NULL DEFAULT '{}',
            enabled INTEGER NOT NULL DEFAULT 0 CHECK(enabled IN (0,1))
        );",
    },
    MigrationStep {
        to: 5,
        sql: "CREATE TABLE IF NOT EXISTS command_hotkeys (
            command_id TEXT PRIMARY KEY,
            shortcut TEXT NOT NULL,
            enabled INTEGER NOT NULL DEFAULT 1 CHECK(enabled IN (0,1)),
            updated_at INTEGER NOT NULL
        );",
    },
    // … → v6: the clipboard history learns which application an entry came
    // from. Both columns stay empty for every row written before this step.
    MigrationStep {
        to: 6,
        sql: "ALTER TABLE clipboard_items ADD COLUMN source_process TEXT;
              ALTER TABLE clipboard_items ADD COLUMN source_bundle TEXT;",
    },
    MigrationStep {
        to: 7,
        sql: SCHEMA_V7,
    },
    MigrationStep {
        to: 8,
        sql: SCHEMA_V8,
    },
    MigrationStep {
        to: 9,
        sql: SCHEMA_V9,
    },
    MigrationStep {
        to: 10,
        sql: "ALTER TABLE clipboard_items ADD COLUMN png BLOB;",
    },
];

/// The columns of a clipboard row, in the order the mapper below reads them.
const CLIPBOARD_COLUMNS: &str =
    "id, kind, content_hash, text, byte_size, pinned, created_at, last_used, source_process, source_bundle";

/// Builds one clipboard entry from a row of [`CLIPBOARD_COLUMNS`].
///
/// Both read paths use this, so a stored row is decoded the same way whether it
/// goes to the panel or to the model that applies the bounds.
fn clipboard_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<ClipboardEntry> {
    let kind: String = row.get(1)?;
    let byte_size: i64 = row.get(4)?;
    let pinned: i64 = row.get(5)?;
    Ok(ClipboardEntry {
        id: row.get(0)?,
        // A kind the version that wrote the row knew but this one does not is
        // still text to show: dropping the entry would lose user content.
        kind: ClipboardKind::parse(&kind).unwrap_or(ClipboardKind::Text),
        content_hash: row.get(2)?,
        text: row.get(3)?,
        byte_size: byte_size.max(0) as usize,
        pinned: pinned != 0,
        created_at: row.get(6)?,
        last_used: row.get(7)?,
        source: source_of(row.get(8)?, row.get(9)?),
    })
}

/// Builds the source application of a stored row.
///
/// A row without a process name has no source: the columns were added after
/// the row was written, so both are empty for every older entry.
fn source_of(process: Option<String>, bundle: Option<String>) -> Option<SourceApp> {
    let process_name = process.filter(|value| !value.trim().is_empty())?;
    let mut source = SourceApp::new(process_name);
    source.bundle_id = bundle.filter(|value| !value.trim().is_empty());
    Some(source)
}

fn note_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Note> {
    let pinned: i64 = row.get(4)?;
    Ok(Note {
        id: row.get(0)?,
        title: row.get(1)?,
        content: row.get(2)?,
        daily_date: row.get(3)?,
        pinned: pinned != 0,
        created_at: row.get(5)?,
        updated_at: row.get(6)?,
    })
}

/// Maps a failure of an upgrade step onto the error the application reports.
///
/// A failed migration is never damage: the file has to stay exactly where it
/// is, so this variant must not be classified as corruption.
fn migration_failed(error: rusqlite::Error) -> StoreError {
    StoreError::MigrationFailed(error.to_string())
}

/// Applies every upgrade step the database still owes, one at a time.
///
/// Each step is followed by its own `user_version`, so an interruption
/// between two steps leaves a database that is consistent at the version it
/// reached and can simply continue on the next open.
fn migrate(connection: &Connection, version: i32) -> Result<(), StoreError> {
    if version >= SCHEMA_VERSION {
        return Ok(());
    }
    for step in MIGRATIONS {
        if step.to <= version {
            continue;
        }
        connection
            .execute_batch(step.sql)
            .map_err(migration_failed)?;
        let target = step.to;
        connection
            .execute_batch(&format!("PRAGMA user_version = {target};"))
            .map_err(migration_failed)?;
    }
    Ok(())
}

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
    path: Option<PathBuf>,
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

/// Builds a stable id from the fields that identify a row for the user. The
/// same inputs always give the same id, so a row keeps its id (and everything
/// attached to it) across a rename of the other fields.
pub(crate) fn stable_id(prefix: &str, parts: &[&str]) -> String {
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

fn bump_file_index_generation(tx: &rusqlite::Transaction<'_>) -> Result<u64, StoreError> {
    let current: Option<String> = tx
        .query_row(
            "SELECT value FROM settings WHERE key = ?1",
            params!["file.index_generation"],
            |row| row.get(0),
        )
        .optional()?;
    let next = current
        .and_then(|value| value.parse::<u64>().ok())
        .unwrap_or(0)
        .checked_add(1)
        .ok_or_else(|| StoreError::InvalidInput("file index generation overflow".into()))?;
    tx.execute(
        "INSERT INTO settings (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params!["file.index_generation", next.to_string()],
    )?;
    Ok(next)
}

impl Store {
    pub fn plugin_preferences(&self, id: &str) -> rusqlite::Result<Option<String>> {
        self.connection
            .query_row(
                "SELECT preferences FROM plugins WHERE id=?1 COLLATE BINARY",
                [id],
                |row| row.get(0),
            )
            .optional()
    }

    pub fn save_plugin_preferences(&self, id: &str, json: &str) -> rusqlite::Result<()> {
        if self.connection.execute(
            "UPDATE plugins SET preferences=?2 WHERE id=?1 COLLATE BINARY",
            params![id, json],
        )? != 1
        {
            return Err(rusqlite::Error::QueryReturnedNoRows);
        }
        Ok(())
    }

    pub fn plugins(&self) -> rusqlite::Result<Vec<crate::registry::Plugin>> {
        let mut statement = self
            .connection
            .prepare("SELECT id, version, enabled FROM plugins ORDER BY id")?;
        let rows = statement.query_map([], |row| {
            Ok(crate::registry::Plugin {
                id: row.get(0)?,
                version: row.get(1)?,
                enabled: row.get(2)?,
            })
        })?;
        rows.collect()
    }

    pub(crate) fn register_plugin(&self, plugin: &crate::registry::Plugin) -> rusqlite::Result<()> {
        self.connection.execute(
            "INSERT INTO plugins(id, version) VALUES (?1, ?2)",
            params![plugin.id, plugin.version],
        )?;
        Ok(())
    }

    pub(crate) fn update_plugin(&self, id: &str, enabled: Option<bool>) -> rusqlite::Result<()> {
        let changed = match enabled {
            Some(value) => self.connection.execute(
                "UPDATE plugins SET enabled=?2 WHERE id=?1 COLLATE BINARY",
                params![id, value],
            )?,
            None => self
                .connection
                .execute("DELETE FROM plugins WHERE id=?1 COLLATE BINARY", [id])?,
        };
        if changed != 1 {
            return Err(rusqlite::Error::QueryReturnedNoRows);
        }
        Ok(())
    }

    pub(crate) fn set_plugin_version(
        &self,
        id: &str,
        version: Option<&str>,
    ) -> rusqlite::Result<()> {
        let changed = self.connection.execute(
            "UPDATE plugins SET version=?2 WHERE id=?1 COLLATE BINARY",
            params![id, version],
        )?;
        if changed != 1 {
            return Err(rusqlite::Error::QueryReturnedNoRows);
        }
        Ok(())
    }

    /// Adds permissions declared by an installed or upgraded extension.
    ///
    /// A fresh install grants what the user just reviewed. An upgrade grants
    /// only permissions that were already present in the previous version;
    /// newly added sensitive capabilities stay denied until confirmed.
    pub fn sync_plugin_permissions(
        &self,
        id: &str,
        declared: &[String],
        fresh_install: bool,
    ) -> Result<(), StoreError> {
        for permission in declared {
            self.connection.execute(
                "INSERT OR IGNORE INTO plugin_permissions(plugin_id, permission, granted)
                 VALUES (?1, ?2, ?3)",
                params![id, permission, fresh_install],
            )?;
        }
        let mut existing = self.connection.prepare(
            "SELECT permission FROM plugin_permissions WHERE plugin_id=?1 COLLATE NOCASE",
        )?;
        let rows = existing.query_map([id], |row| row.get::<_, String>(0))?;
        let mut obsolete = Vec::new();
        for value in rows {
            let value = value?;
            if !declared.iter().any(|item| item == &value) {
                obsolete.push(value);
            }
        }
        drop(existing);
        for permission in obsolete {
            self.connection.execute(
                "DELETE FROM plugin_permissions WHERE plugin_id=?1 COLLATE NOCASE AND permission=?2",
                params![id, permission],
            )?;
        }
        Ok(())
    }

    pub fn plugin_permissions(&self, id: &str) -> Result<Vec<(String, bool)>, StoreError> {
        let mut statement = self.connection.prepare(
            "SELECT permission, granted FROM plugin_permissions
             WHERE plugin_id=?1 COLLATE NOCASE ORDER BY permission",
        )?;
        let rows = statement.query_map([id], |row| Ok((row.get(0)?, row.get(1)?)))?;
        let mut values = Vec::new();
        for row in rows {
            values.push(row?);
        }
        Ok(values)
    }

    pub fn plugin_permission_allowed(
        &self,
        id: &str,
        permission: &str,
    ) -> Result<Option<bool>, StoreError> {
        Ok(self
            .connection
            .query_row(
                "SELECT granted FROM plugin_permissions
                 WHERE plugin_id=?1 COLLATE NOCASE AND permission=?2",
                params![id, permission],
                |row| row.get(0),
            )
            .optional()?)
    }

    pub fn set_plugin_permission(
        &self,
        id: &str,
        permission: &str,
        granted: bool,
    ) -> Result<bool, StoreError> {
        let changed = self.connection.execute(
            "UPDATE plugin_permissions SET granted=?3
             WHERE plugin_id=?1 COLLATE NOCASE AND permission=?2",
            params![id, permission, granted],
        )?;
        Ok(changed > 0)
    }

    pub fn remove_plugin_permissions(&self, id: &str) -> Result<usize, StoreError> {
        Ok(self.connection.execute(
            "DELETE FROM plugin_permissions WHERE plugin_id=?1 COLLATE NOCASE",
            [id],
        )?)
    }

    pub fn open(path: &Path) -> Result<Self, StoreError> {
        let connection = Connection::open(path).map_err(classify)?;
        let mut store = Self::prepare(connection)?;
        store.path = Some(path.to_path_buf());
        Ok(store)
    }

    pub fn open_in_memory() -> Result<Self, StoreError> {
        let connection = Connection::open_in_memory()?;
        Self::prepare(connection)
    }

    fn prepare(connection: Connection) -> Result<Self, StoreError> {
        connection
            .execute_batch(
                "PRAGMA journal_mode = WAL;
             PRAGMA foreign_keys = ON;
             PRAGMA synchronous = NORMAL;
             PRAGMA busy_timeout = 5000;",
            )
            .map_err(classify)?;
        let version: i32 = connection
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .map_err(classify)?;
        // A failed migration leaves the file as it was. It is not
        // corruption, so it must never trigger a recovery.
        migrate(&connection, version)?;
        Ok(Store {
            connection,
            path: None,
        })
    }

    /// The schema version the open database carries.
    pub fn schema_version(&self) -> Result<i32, StoreError> {
        let version: i32 = self
            .connection
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .map_err(classify)?;
        Ok(version)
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

    pub fn file_index_snapshot_path(&self) -> Option<PathBuf> {
        self.path
            .as_ref()
            .map(|path| path.with_file_name("file_index_snapshot.bin"))
    }

    pub fn file_index_generation(&self) -> Result<u64, StoreError> {
        let value: Option<String> = self
            .connection
            .query_row(
                "SELECT value FROM settings WHERE key = ?1",
                params!["file.index_generation"],
                |row| row.get(0),
            )
            .optional()?;
        Ok(value.and_then(|value| value.parse().ok()).unwrap_or(0))
    }

    pub fn save_cached_file_index(&self, generation: u64, index: &crate::files::FileIndex) {
        if let Some(path) = self.file_index_snapshot_path() {
            let _ = crate::files::save_index_snapshot(&path, index, generation);
        }
    }

    pub fn load_cached_file_index(&self) -> Option<crate::files::FileIndex> {
        let generation = self.file_index_generation().ok()?;
        if generation == 0 {
            return None;
        }
        let path = self.file_index_snapshot_path()?;
        crate::files::load_index_snapshot(&path, generation)
    }

    fn ensure_file_index_table(&self) -> Result<(), StoreError> {
        self.connection.execute_batch(
            "CREATE TABLE IF NOT EXISTS file_index (
                path TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                is_dir INTEGER NOT NULL,
                size INTEGER,
                modified INTEGER,
                depth INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS file_dir_ids (
                frn INTEGER PRIMARY KEY,
                path TEXT NOT NULL
            );",
        )?;
        Ok(())
    }

    pub fn save_file_index(&self, entries: &[crate::files::FileEntry]) -> Result<(), StoreError> {
        self.save_file_snapshot(entries, &[])
    }

    pub fn save_file_snapshot(
        &self,
        entries: &[crate::files::FileEntry],
        settings: &[(&str, &str)],
    ) -> Result<(), StoreError> {
        self.save_file_snapshot_with_dir_ids(entries, &std::collections::HashMap::new(), settings)
    }

    pub fn save_file_snapshot_with_dir_ids<I, E>(
        &self,
        entries: I,
        dir_ids: &std::collections::HashMap<u64, std::path::PathBuf>,
        settings: &[(&str, &str)],
    ) -> Result<(), StoreError>
    where
        I: IntoIterator<Item = E>,
        E: Borrow<crate::files::FileEntry>,
    {
        self.save_file_snapshot_with_dir_ids_and_generation(entries, dir_ids, settings)
            .map(|_| ())
    }

    pub fn save_file_snapshot_with_dir_ids_and_generation<I, E>(
        &self,
        entries: I,
        dir_ids: &std::collections::HashMap<u64, std::path::PathBuf>,
        settings: &[(&str, &str)],
    ) -> Result<u64, StoreError>
    where
        I: IntoIterator<Item = E>,
        E: Borrow<crate::files::FileEntry>,
    {
        self.ensure_file_index_table()?;
        let tx = self.connection.unchecked_transaction()?;
        for (key, value) in settings {
            self.set_setting(key, value)?;
        }
        tx.execute("DELETE FROM file_index", [])?;
        tx.execute("DELETE FROM file_dir_ids", [])?;
        {
            let mut stmt = tx.prepare(
                "INSERT OR REPLACE INTO file_index (path, name, is_dir, size, modified, depth)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            )?;
            for entry in entries {
                let entry = entry.borrow();
                stmt.execute(params![
                    entry.path.to_string_lossy().as_ref(),
                    entry.name,
                    i64::from(entry.is_dir),
                    entry.size.map(|v| v as i64),
                    entry.modified,
                    entry.depth as i64,
                ])?;
            }
        }
        if !dir_ids.is_empty() {
            let mut stmt =
                tx.prepare("INSERT OR REPLACE INTO file_dir_ids (frn, path) VALUES (?1, ?2)")?;
            for (&frn, path) in dir_ids {
                stmt.execute(params![frn as i64, path.to_string_lossy().as_ref()])?;
            }
        }
        let generation = bump_file_index_generation(&tx)?;
        tx.commit()?;
        Ok(generation)
    }

    /// Applies a directory-level incremental diff to `file_index`, `file_dir_ids`,
    /// and accompanying settings in a single SQLite transaction.
    pub fn apply_file_index_diff(
        &self,
        removed_paths: &[std::path::PathBuf],
        upserted_entries: &[crate::files::FileEntry],
        removed_dir_frns: &[u64],
        upserted_dir_ids: &[(u64, std::path::PathBuf)],
        settings: &[(&str, &str)],
    ) -> Result<(), StoreError> {
        self.apply_file_index_diff_with_generation(
            removed_paths,
            upserted_entries,
            removed_dir_frns,
            upserted_dir_ids,
            settings,
        )
        .map(|_| ())
    }

    pub fn apply_file_index_diff_with_generation(
        &self,
        removed_paths: &[std::path::PathBuf],
        upserted_entries: &[crate::files::FileEntry],
        removed_dir_frns: &[u64],
        upserted_dir_ids: &[(u64, std::path::PathBuf)],
        settings: &[(&str, &str)],
    ) -> Result<u64, StoreError> {
        self.ensure_file_index_table()?;
        let tx = self.connection.unchecked_transaction()?;
        for (key, value) in settings {
            self.set_setting(key, value)?;
        }
        if !removed_paths.is_empty() {
            let mut stmt = tx.prepare("DELETE FROM file_index WHERE path = ?1")?;
            for path in removed_paths {
                stmt.execute(params![path.to_string_lossy().as_ref()])?;
            }
        }
        if !upserted_entries.is_empty() {
            let mut stmt = tx.prepare(
                "INSERT OR REPLACE INTO file_index (path, name, is_dir, size, modified, depth)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            )?;
            for entry in upserted_entries {
                stmt.execute(params![
                    entry.path.to_string_lossy().as_ref(),
                    entry.name,
                    i64::from(entry.is_dir),
                    entry.size.map(|v| v as i64),
                    entry.modified,
                    entry.depth as i64,
                ])?;
            }
        }
        if !removed_dir_frns.is_empty() {
            let mut stmt = tx.prepare("DELETE FROM file_dir_ids WHERE frn = ?1")?;
            for &frn in removed_dir_frns {
                stmt.execute(params![frn as i64])?;
            }
        }
        if !upserted_dir_ids.is_empty() {
            let mut stmt =
                tx.prepare("INSERT OR REPLACE INTO file_dir_ids (frn, path) VALUES (?1, ?2)")?;
            for (frn, path) in upserted_dir_ids {
                stmt.execute(params![*frn as i64, path.to_string_lossy().as_ref()])?;
            }
        }
        let generation = bump_file_index_generation(&tx)?;
        tx.commit()?;
        Ok(generation)
    }

    pub fn load_file_dir_ids(
        &self,
    ) -> Result<std::collections::HashMap<u64, std::path::PathBuf>, StoreError> {
        self.ensure_file_index_table()?;
        let mut stmt = self
            .connection
            .prepare("SELECT frn, path FROM file_dir_ids")?;
        let rows = stmt.query_map([], |row| {
            let frn: i64 = row.get(0)?;
            let path_str: String = row.get(1)?;
            Ok((frn as u64, std::path::PathBuf::from(path_str)))
        })?;
        let mut dir_ids = std::collections::HashMap::new();
        for row in rows {
            let (frn, path) = row?;
            dir_ids.insert(frn, path);
        }
        Ok(dir_ids)
    }

    pub fn load_file_index(&self) -> Result<Vec<crate::files::FileEntry>, StoreError> {
        self.ensure_file_index_table()?;
        let mut stmt = self.connection.prepare(
            "SELECT path, name, is_dir, size, modified, depth FROM file_index ORDER BY path ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            let path_str: String = row.get(0)?;
            let name: String = row.get(1)?;
            let is_dir: i64 = row.get(2)?;
            let size: Option<i64> = row.get(3)?;
            let modified: Option<i64> = row.get(4)?;
            let depth: i64 = row.get(5)?;
            Ok(crate::files::FileEntry {
                name,
                path: std::path::PathBuf::from(path_str),
                is_dir: is_dir != 0,
                size: size.map(|v| v.max(0) as u64),
                modified,
                depth: depth.max(0) as usize,
            })
        })?;
        let mut entries = Vec::new();
        for row in rows {
            entries.push(row?);
        }
        Ok(entries)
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

    /// Returns favorited command IDs ordered by user-defined sort order.
    pub fn favorites(&self) -> Result<Vec<String>, StoreError> {
        let mut statement = self
            .connection
            .prepare("SELECT command_id FROM favorites ORDER BY sort_order ASC, created_at ASC")?;
        let rows = statement.query_map([], |row| row.get::<_, String>(0))?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    /// Toggles whether `command_id` is favorited. Appends to the end when added
    /// and returns the updated ordered list.
    pub fn favorite_toggle(&self, command_id: &str, now: i64) -> Result<Vec<String>, StoreError> {
        let id = command_id.trim();
        if id.is_empty() {
            return self.favorites();
        }
        let deleted = self
            .connection
            .execute("DELETE FROM favorites WHERE command_id = ?1", [id])?;
        if deleted == 0 {
            let next_order: i64 = self.connection.query_row(
                "SELECT COALESCE(MAX(sort_order), -1) + 1 FROM favorites",
                [],
                |row| row.get(0),
            )?;
            self.connection.execute(
                "INSERT INTO favorites (command_id, sort_order, created_at) VALUES (?1, ?2, ?3)",
                params![id, next_order, now],
            )?;
        }
        self.favorites()
    }

    /// Reorders existing favorites to match `ordered_ids`. Any existing favorites
    /// omitted from `ordered_ids` keep their relative order at the end.
    pub fn favorites_reorder(&self, ordered_ids: &[String]) -> Result<Vec<String>, StoreError> {
        let existing = self.favorites()?;
        let mut final_order = Vec::with_capacity(existing.len());
        for id in ordered_ids {
            if existing.iter().any(|item| item == id) && !final_order.iter().any(|item| item == id)
            {
                final_order.push(id.clone());
            }
        }
        for id in existing {
            if !final_order.iter().any(|item| item == &id) {
                final_order.push(id);
            }
        }
        let tx = self.connection.unchecked_transaction()?;
        {
            let mut stmt =
                tx.prepare("UPDATE favorites SET sort_order = ?1 WHERE command_id = ?2")?;
            for (idx, id) in final_order.iter().enumerate() {
                stmt.execute(params![idx as i64, id])?;
            }
        }
        tx.commit()?;
        Ok(final_order)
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

    pub fn set_alias(&self, command_id: &str, alias: &str, now: i64) -> Result<(), StoreError> {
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
        let removed = self.connection.execute(
            "DELETE FROM aliases WHERE command_id = ?1",
            params![command_id],
        )?;
        Ok(removed)
    }

    pub fn aliases(&self) -> Result<Vec<AliasEntry>, StoreError> {
        let mut statement = self.connection.prepare(
            "SELECT command_id, alias, created_at FROM aliases ORDER BY command_id, alias",
        )?;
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

    pub fn add_link(&self, title: &str, target: &str, now: i64) -> Result<QuickLink, StoreError> {
        let title = title.trim();
        // The same rule is used when the link is written, when it is loaded
        // into the index and when it is opened. A stored target is therefore
        // always a target the system is allowed to open.
        let target = link::validate_target(target)
            .map_err(|error| StoreError::InvalidInput(error.to_string()))?;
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
        let removed = self
            .connection
            .execute("DELETE FROM quick_links WHERE id = ?1", params![id])?;
        Ok(removed > 0)
    }

    /// Updates a stored shortcut in place so its id (and any alias attached to
    /// that id) survives a rename.
    pub fn update_link(&self, id: &str, title: &str, target: &str) -> Result<bool, StoreError> {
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
        let removed = self.connection.execute(
            "DELETE FROM search_history WHERE query = ?1",
            params![query.trim()],
        )?;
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

    /// Every stored snippet, in trigger order.
    pub fn snippets(&self) -> Result<Vec<Snippet>, StoreError> {
        let mut statement = self.connection.prepare(
            "SELECT id, name, keyword, body, created_at, updated_at FROM snippets
             ORDER BY keyword COLLATE NOCASE, id",
        )?;
        let rows = statement.query_map([], |row| {
            Ok(Snippet {
                id: row.get(0)?,
                name: row.get(1)?,
                keyword: row.get(2)?,
                body: row.get(3)?,
                created_at: row.get(4)?,
                updated_at: row.get(5)?,
            })
        })?;
        let mut snippets = Vec::new();
        for row in rows {
            snippets.push(row?);
        }
        Ok(snippets)
    }

    /// The whole library, ready to search.
    pub fn snippet_library(&self) -> Result<SnippetLibrary, StoreError> {
        Ok(SnippetLibrary::new(self.snippets()?))
    }

    /// Writes a snippet.
    ///
    /// A trigger belongs to one snippet, so the conflict is detected before
    /// anything is written and reported back instead of failing on the unique
    /// index. The body is validated here as well: a row that would expand to
    /// nothing useful has no place in the database.
    pub fn save_snippet(&self, snippet: &Snippet) -> Result<SnippetOutcome, StoreError> {
        crate::snippet::validate(&snippet.name, &snippet.keyword, &snippet.body)
            .map_err(|message| StoreError::InvalidInput(message.to_string()))?;
        let transaction = self.connection.unchecked_transaction()?;
        let conflict: Option<String> = transaction
            .query_row(
                "SELECT id FROM snippets WHERE keyword = ?1 COLLATE NOCASE AND id <> ?2 LIMIT 1",
                params![snippet.keyword, snippet.id],
                |row| row.get(0),
            )
            .ok();
        if let Some(existing_id) = conflict {
            return Ok(SnippetOutcome::Conflict { existing_id });
        }
        transaction.execute(
            "INSERT INTO snippets (id, name, keyword, body, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(id) DO UPDATE SET
                name = excluded.name,
                keyword = excluded.keyword,
                body = excluded.body,
                updated_at = excluded.updated_at",
            params![
                snippet.id,
                snippet.name,
                snippet.keyword,
                snippet.body,
                snippet.created_at,
                snippet.updated_at,
            ],
        )?;
        transaction.commit()?;
        Ok(SnippetOutcome::Saved {
            id: snippet.id.clone(),
        })
    }

    pub fn remove_snippet(&self, id: &str) -> Result<bool, StoreError> {
        let removed = self
            .connection
            .execute("DELETE FROM snippets WHERE id = ?1", params![id])?;
        Ok(removed > 0)
    }

    pub fn notes(&self) -> Result<Vec<Note>, StoreError> {
        let mut statement = self.connection.prepare(
            "SELECT id, title, content, daily_date, pinned, created_at, updated_at
             FROM notes
             ORDER BY pinned DESC, updated_at DESC, id ASC",
        )?;
        let rows = statement.query_map([], note_row)?;
        let mut notes = Vec::new();
        for row in rows {
            notes.push(row?);
        }
        Ok(notes)
    }

    pub fn note_get(&self, id: &str) -> Result<Option<Note>, StoreError> {
        let note = self
            .connection
            .query_row(
                "SELECT id, title, content, daily_date, pinned, created_at, updated_at
                 FROM notes
                 WHERE id = ?1",
                params![id],
                note_row,
            )
            .optional()?;
        Ok(note)
    }

    pub fn note_create(
        &self,
        id: &str,
        content: &str,
        daily_date: Option<&str>,
        now: i64,
    ) -> Result<Note, StoreError> {
        self.note_create_with_pin(id, content, daily_date, now, false)
    }

    pub fn note_create_with_pin(
        &self,
        id: &str,
        content: &str,
        daily_date: Option<&str>,
        now: i64,
        pinned: bool,
    ) -> Result<Note, StoreError> {
        let title = derive_note_title(content, daily_date);
        self.connection.execute(
            "INSERT INTO notes (id, title, content, daily_date, pinned, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?6, ?5, ?5)",
            params![id, title, content, daily_date, now, pinned],
        )?;
        Ok(Note {
            id: id.to_string(),
            title,
            content: content.to_string(),
            daily_date: daily_date.map(str::to_string),
            pinned,
            created_at: now,
            updated_at: now,
        })
    }

    pub fn note_get_or_create_daily(
        &self,
        new_id: &str,
        daily_date: &str,
        now: i64,
    ) -> Result<Note, StoreError> {
        let existing = self
            .connection
            .query_row(
                "SELECT id, title, content, daily_date, pinned, created_at, updated_at
                 FROM notes
                 WHERE daily_date = ?1",
                params![daily_date],
                note_row,
            )
            .optional()?;
        if let Some(note) = existing {
            return Ok(note);
        }
        let initial_content = format!("{daily_date}\n");
        self.note_create(new_id, &initial_content, Some(daily_date), now)
    }

    pub fn note_update(
        &self,
        id: &str,
        content: &str,
        now: i64,
    ) -> Result<Option<Note>, StoreError> {
        let Some(existing) = self.note_get(id)? else {
            return Ok(None);
        };
        let title = derive_note_title(content, existing.daily_date.as_deref());
        self.connection.execute(
            "UPDATE notes SET title = ?1, content = ?2, updated_at = ?3 WHERE id = ?4",
            params![title, content, now, id],
        )?;
        Ok(Some(Note {
            title,
            content: content.to_string(),
            updated_at: now,
            ..existing
        }))
    }

    pub fn note_set_pinned(
        &self,
        id: &str,
        pinned: bool,
        now: i64,
    ) -> Result<Option<Note>, StoreError> {
        let changed = self.connection.execute(
            "UPDATE notes SET pinned = ?1, updated_at = ?2 WHERE id = ?3",
            params![if pinned { 1 } else { 0 }, now, id],
        )?;
        if changed == 0 {
            return Ok(None);
        }
        self.note_get(id)
    }

    pub fn note_delete(&self, id: &str) -> Result<bool, StoreError> {
        let removed = self
            .connection
            .execute("DELETE FROM notes WHERE id = ?1", params![id])?;
        Ok(removed > 0)
    }

    pub fn list_command_hotkeys(&self) -> Result<Vec<CommandHotkey>, StoreError> {
        let mut stmt = self.connection.prepare(
            "SELECT command_id, shortcut, enabled, updated_at
             FROM command_hotkeys
             ORDER BY command_id ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            let enabled: i64 = row.get(2)?;
            Ok(CommandHotkey {
                command_id: row.get(0)?,
                shortcut: row.get(1)?,
                enabled: enabled != 0,
                updated_at: row.get(3)?,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn get_command_hotkey(
        &self,
        command_id: &str,
    ) -> Result<Option<CommandHotkey>, StoreError> {
        let mut stmt = self.connection.prepare(
            "SELECT command_id, shortcut, enabled, updated_at
             FROM command_hotkeys
             WHERE command_id = ?1",
        )?;
        let mut rows = stmt.query_map(params![command_id], |row| {
            let enabled: i64 = row.get(2)?;
            Ok(CommandHotkey {
                command_id: row.get(0)?,
                shortcut: row.get(1)?,
                enabled: enabled != 0,
                updated_at: row.get(3)?,
            })
        })?;
        if let Some(row) = rows.next() {
            Ok(Some(row?))
        } else {
            Ok(None)
        }
    }

    pub fn upsert_command_hotkey(&self, binding: &CommandHotkey) -> Result<(), StoreError> {
        let enabled_int: i64 = if binding.enabled { 1 } else { 0 };
        self.connection.execute(
            "INSERT INTO command_hotkeys (command_id, shortcut, enabled, updated_at)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(command_id) DO UPDATE SET
               shortcut = excluded.shortcut,
               enabled = excluded.enabled,
               updated_at = excluded.updated_at",
            params![
                binding.command_id,
                binding.shortcut,
                enabled_int,
                binding.updated_at
            ],
        )?;
        Ok(())
    }

    pub fn delete_command_hotkey(&self, command_id: &str) -> Result<bool, StoreError> {
        let removed = self.connection.execute(
            "DELETE FROM command_hotkeys WHERE command_id = ?1",
            params![command_id],
        )?;
        Ok(removed > 0)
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

    /// Builds a version 1 database file with real rows in every table.
    ///
    /// The connection is written directly, without `Store`, so the fixture is
    /// an old layout and not the result of an upgrade.
    fn write_v1_database(path: &Path, cached: &[Command]) {
        let connection = rusqlite::Connection::open(path).expect("fixture open");
        connection
            .execute_batch(
                "CREATE TABLE settings (
                    key TEXT PRIMARY KEY,
                    value TEXT NOT NULL
                );
                CREATE TABLE usage (
                    command_id TEXT PRIMARY KEY,
                    use_count INTEGER NOT NULL,
                    last_used INTEGER NOT NULL
                );
                CREATE TABLE command_cache (
                    id TEXT PRIMARY KEY,
                    kind TEXT NOT NULL,
                    data TEXT NOT NULL,
                    updated_at INTEGER NOT NULL
                );
                CREATE TABLE aliases (
                    command_id TEXT NOT NULL,
                    alias TEXT NOT NULL,
                    created_at INTEGER NOT NULL,
                    PRIMARY KEY (command_id, alias)
                );
                CREATE TABLE quick_links (
                    id TEXT PRIMARY KEY,
                    title TEXT NOT NULL,
                    target TEXT NOT NULL,
                    created_at INTEGER NOT NULL
                );
                CREATE TABLE search_history (
                    query TEXT PRIMARY KEY,
                    use_count INTEGER NOT NULL,
                    last_used INTEGER NOT NULL
                );
                INSERT INTO settings (key, value) VALUES
                    ('hotkey', 'ctrl+alt+space'),
                    ('search.sensitivity', 'high'),
                    ('appearance.material', 'glass');
                INSERT INTO usage (command_id, use_count, last_used) VALUES
                    ('app:com.apple.Notes', 7, 1_700_000_001),
                    ('app:com.apple.mail', 2, 1_700_000_002);
                INSERT INTO aliases (command_id, alias, created_at) VALUES
                    ('app:com.apple.Notes', '备忘', 11),
                    ('app:com.apple.mail', '邮件', 12);
                INSERT INTO quick_links (id, title, target, created_at) VALUES
                    ('link:0000000000000001', '文档', 'https://example.com/docs', 13);
                INSERT INTO search_history (query, use_count, last_used) VALUES
                    ('备忘', 3, 21),
                    ('docs', 1, 22);
                PRAGMA user_version = 1;",
            )
            .expect("fixture schema");
        let mut statement = connection
            .prepare(
                "INSERT INTO command_cache (id, kind, data, updated_at) VALUES (?1, ?2, ?3, ?4)",
            )
            .expect("prepare");
        for command in cached {
            let data = serde_json::to_string(command).expect("serialize");
            statement
                .execute(params![command.id, "app", data, 1_700_000_003i64])
                .expect("insert");
        }
    }

    #[test]
    fn an_old_database_keeps_every_row_after_the_upgrade() {
        let directory = crate::fixture_dir();
        let path = directory.path().join("flickdash.sqlite3");
        let cached = vec![
            Command::app(
                "/Applications/Notes.app",
                Some("com.apple.Notes".into()),
                "备忘录",
            )
            .with_keywords(vec!["notes".to_string()]),
            Command::app(
                "/Applications/Mail.app",
                Some("com.apple.mail".into()),
                "邮件",
            ),
        ];
        write_v1_database(&path, &cached);

        let store = Store::open(&path).expect("upgrade");
        assert_eq!(store.schema_version().expect("version"), SCHEMA_VERSION);

        assert_eq!(
            store.get_setting("hotkey").expect("read"),
            Some("ctrl+alt+space".to_string())
        );
        assert_eq!(
            store.get_setting("search.sensitivity").expect("read"),
            Some("high".to_string())
        );
        assert_eq!(
            store.get_setting("appearance.material").expect("read"),
            Some("glass".to_string())
        );

        let usage = store.usage().expect("usage");
        assert_eq!(usage.get("app:com.apple.Notes"), Some(&(7, 1_700_000_001)));
        assert_eq!(usage.get("app:com.apple.mail"), Some(&(2, 1_700_000_002)));

        let loaded = store.load_command_cache("app").expect("cache");
        assert_eq!(loaded.len(), 2);
        // `ORDER BY id` puts "app:com.apple.Notes" before "…mail".
        assert_eq!(loaded[0].id, cached[0].id);
        assert_eq!(loaded[0].title, "备忘录");
        assert_eq!(loaded[0].keywords, vec!["notes".to_string()]);
        assert_eq!(loaded[1].id, cached[1].id);
        assert_eq!(loaded[1].title, "邮件");

        let aliases = store.aliases().expect("aliases");
        assert_eq!(aliases.len(), 2);
        assert_eq!(aliases[0].command_id, "app:com.apple.Notes");
        assert_eq!(aliases[0].alias, "备忘");
        assert_eq!(aliases[0].created_at, 11);
        assert_eq!(aliases[1].command_id, "app:com.apple.mail");
        assert_eq!(aliases[1].alias, "邮件");

        let links = store.links().expect("links");
        assert_eq!(links.len(), 1);
        assert_eq!(links[0].id, "link:0000000000000001");
        assert_eq!(links[0].title, "文档");
        assert_eq!(links[0].target, "https://example.com/docs");
        assert_eq!(links[0].created_at, 13);

        let history = store.search_history(10).expect("history");
        assert_eq!(history.len(), 2);
        assert_eq!(history[0].query, "docs");
        assert_eq!(history[0].use_count, 1);
        assert_eq!(history[1].query, "备忘");
        assert_eq!(history[1].use_count, 3);

        // The upgraded database is writable and the integrity is sound.
        store.set_setting("theme", "dark").expect("write");
        store.record_search("邮件", 30).expect("record");
        assert!(store.integrity_check().expect("integrity"));
        drop(store);

        // Opening it again changes nothing.
        let reopened = Store::open(&path).expect("reopen");
        assert_eq!(reopened.schema_version().expect("version"), SCHEMA_VERSION);
        assert_eq!(reopened.usage().expect("usage").len(), 2);
        assert_eq!(reopened.aliases().expect("aliases").len(), 2);
        assert_eq!(reopened.links().expect("links").len(), 1);
        assert_eq!(
            reopened.get_setting("theme").expect("read"),
            Some("dark".to_string())
        );
    }

    #[test]
    fn a_read_only_database_is_not_upgraded_and_not_touched() {
        let directory = crate::fixture_dir();
        let path = directory.path().join("flickdash.sqlite3");
        write_v1_database(&path, &[]);
        let mut permissions = std::fs::metadata(&path).expect("metadata").permissions();
        #[allow(clippy::permissions_set_readonly_false)]
        {
            permissions.set_readonly(true);
        }
        std::fs::set_permissions(&path, permissions).expect("chmod");
        let before = std::fs::read(&path).expect("read");

        let result = Store::open(&path);
        assert!(
            result.is_err(),
            "a database that cannot be written must not open silently"
        );
        let Err(error) = result else {
            panic!("a read-only database must not open");
        };
        assert!(
            !matches!(error, StoreError::Corrupt(_)),
            "a read-only database is not corrupt: {error:?}"
        );
        assert!(path.exists(), "the file has to stay where it is");
        assert_eq!(std::fs::read(&path).expect("read"), before);
        let leftovers: Vec<String> = std::fs::read_dir(directory.path())
            .expect("read dir")
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().to_string())
            .filter(|name| name.contains("backup-") || name.contains("corrupt-"))
            .collect();
        assert!(
            leftovers.is_empty(),
            "a refused upgrade must not create a recovery copy: {leftovers:?}"
        );

        let mut permissions = std::fs::metadata(&path).expect("metadata").permissions();
        #[allow(clippy::permissions_set_readonly_false)]
        {
            permissions.set_readonly(false);
        }
        std::fs::set_permissions(&path, permissions).expect("chmod");
        let store = Store::open(&path).expect("reopen");
        assert_eq!(store.schema_version().expect("version"), SCHEMA_VERSION);
        assert_eq!(
            store.get_setting("hotkey").expect("read"),
            Some("ctrl+alt+space".to_string()),
            "the data has to survive a refused upgrade"
        );
    }

    #[test]
    fn the_migration_table_reaches_the_current_version_in_order() {
        assert!(
            !MIGRATIONS.is_empty(),
            "an upgrade path has to be spelled out"
        );
        let mut previous = 1;
        for step in MIGRATIONS {
            assert!(
                step.to > previous,
                "step {} must come after version {previous}",
                step.to
            );
            assert!(
                !step.sql.trim().is_empty(),
                "step {} has no statements",
                step.to
            );
            previous = step.to;
        }
        assert_eq!(
            MIGRATIONS.last().map(|step| step.to),
            Some(SCHEMA_VERSION),
            "the last step has to land on SCHEMA_VERSION"
        );
    }

    /// Builds a version 2 database file with real rows in every table it has.
    ///
    /// The tables are created from `SCHEMA_V2` and the version is set by hand,
    /// so the fixture is an old layout and not the result of an upgrade.
    fn write_v2_database(path: &Path) {
        let connection = rusqlite::Connection::open(path).expect("fixture open");
        connection.execute_batch(SCHEMA_V2).expect("v2 schema");
        let cached = Command::app(
            "/Applications/Notes.app",
            Some("com.apple.Notes".into()),
            "备忘录",
        );
        let cached_data = serde_json::to_string(&cached).expect("serialize");
        connection
            .execute_batch(
                "INSERT INTO settings (key, value) VALUES
                    ('hotkey', 'ctrl+alt+space'),
                    ('search.sensitivity', 'medium');
                INSERT INTO usage (command_id, use_count, last_used) VALUES
                    ('app:com.apple.Notes', 5, 1_700_000_101);
                INSERT INTO aliases (command_id, alias, created_at) VALUES
                    ('app:com.apple.Notes', '备忘', 11);
                INSERT INTO quick_links (id, title, target, created_at) VALUES
                    ('link:0000000000000002', '状态', 'https://example.com/status', 12);
                INSERT INTO search_history (query, use_count, last_used) VALUES
                    ('备忘', 4, 21);
                PRAGMA user_version = 2;",
            )
            .expect("v2 rows");
        connection
            .execute(
                "INSERT INTO command_cache (id, kind, data, updated_at) VALUES (?1, ?2, ?3, ?4)",
                params![cached.id, "app", cached_data, 1_700_000_102i64],
            )
            .expect("v2 cache row");
    }

    #[test]
    fn a_version_two_database_keeps_every_row_after_the_upgrade() {
        let directory = crate::fixture_dir();
        let path = directory.path().join("flickdash.sqlite3");
        write_v2_database(&path);

        let store = Store::open(&path).expect("upgrade");
        assert_eq!(store.schema_version().expect("version"), SCHEMA_VERSION);

        assert_eq!(
            store.get_setting("hotkey").expect("read"),
            Some("ctrl+alt+space".to_string())
        );
        assert_eq!(
            store.get_setting("search.sensitivity").expect("read"),
            Some("medium".to_string())
        );
        assert_eq!(
            store.usage().expect("usage").get("app:com.apple.Notes"),
            Some(&(5, 1_700_000_101))
        );
        let aliases = store.aliases().expect("aliases");
        assert_eq!(aliases.len(), 1);
        assert_eq!(aliases[0].alias, "备忘");
        let links = store.links().expect("links");
        assert_eq!(links.len(), 1);
        assert_eq!(links[0].title, "状态");
        assert_eq!(links[0].target, "https://example.com/status");
        let history = store.search_history(10).expect("history");
        assert_eq!(history.len(), 1);
        assert_eq!(history[0].query, "备忘");
        assert_eq!(history[0].use_count, 4);
        let cached = store.load_command_cache("app").expect("cache");
        assert_eq!(cached.len(), 1);
        assert_eq!(cached[0].title, "备忘录");

        // The new tables exist, are empty, and can be written.
        assert!(store.clipboard_history(10).expect("clipboard").is_empty());
        assert!(store.snippets().expect("snippets").is_empty());
        store
            .push_clipboard(
                ClipboardEntry::text("升级后写入", 1_700_000_200),
                &ClipboardLimits::default(),
                1_700_000_200,
            )
            .expect("push");
        let snippet = Snippet::new("签名", ";sig", "Best,", 1_700_000_201).expect("snippet");
        assert!(matches!(
            store.save_snippet(&snippet).expect("save"),
            SnippetOutcome::Saved { .. }
        ));
        store
            .record_search("升级后搜索", 1_700_000_202)
            .expect("record");
        assert!(store.integrity_check().expect("integrity"));
        assert_eq!(store.clipboard_history(10).expect("clipboard").len(), 1);
        drop(store);

        let reopened = Store::open(&path).expect("reopen");
        assert_eq!(reopened.schema_version().expect("version"), SCHEMA_VERSION);
        assert_eq!(reopened.aliases().expect("aliases").len(), 1);
        assert_eq!(reopened.links().expect("links").len(), 1);
        assert_eq!(reopened.search_history(10).expect("history").len(), 2);
        assert_eq!(reopened.clipboard_history(10).expect("clipboard").len(), 1);
        assert_eq!(reopened.snippets().expect("snippets").len(), 1);
    }

    #[test]
    fn version_three_keeps_settings_and_gains_an_empty_registry() {
        let connection = Connection::open_in_memory().unwrap();
        connection.execute_batch(SCHEMA_V2).unwrap();
        connection.execute_batch(SCHEMA_V3).unwrap();
        connection
            .execute_batch("INSERT INTO settings VALUES ('fixture','kept'); PRAGMA user_version=3;")
            .unwrap();
        let store = Store::prepare(connection).unwrap();
        assert_eq!(store.schema_version().unwrap(), SCHEMA_VERSION);
        assert_eq!(
            store.get_setting("fixture").unwrap().as_deref(),
            Some("kept")
        );
        assert!(store.plugins().unwrap().is_empty());
    }

    #[test]
    fn a_version_one_database_reaches_current_schema_in_one_open() {
        let directory = crate::fixture_dir();
        let path = directory.path().join("flickdash.sqlite3");
        write_v1_database(&path, &[]);
        let store = Store::open(&path).expect("upgrade");
        assert_eq!(store.schema_version().expect("version"), SCHEMA_VERSION);
        // Both intermediate steps ran, so the v2 and the v3 tables are there.
        assert_eq!(store.aliases().expect("aliases").len(), 2);
        assert_eq!(store.links().expect("links").len(), 1);
        assert!(store.clipboard_history(5).expect("clipboard").is_empty());
        assert!(store.snippets().expect("snippets").is_empty());
    }

    #[test]
    fn clipboard_entries_round_trip_through_the_store() {
        let store = Store::open_in_memory().expect("store");
        let limits = ClipboardLimits::new(10, 1 << 20);
        for (text, now) in [("first", 10), ("second", 20), ("第三条", 30)] {
            let outcome = store
                .push_clipboard(ClipboardEntry::text(text, now), &limits, now)
                .expect("push");
            assert!(outcome.is_stored(), "{text} should be stored");
        }
        store
            .push_clipboard(ClipboardEntry::image(4096, b"png", 40), &limits, 40)
            .expect("push");

        let entries = store.clipboard_history(10).expect("read");
        assert_eq!(entries.len(), 4);
        // Display order: most recently used first.
        assert_eq!(entries[0].kind, ClipboardKind::Image);
        assert_eq!(entries[0].byte_size, 4096);
        assert_eq!(entries[0].text, None);
        assert_eq!(entries[1].text.as_deref(), Some("第三条"));
        assert_eq!(entries[3].text.as_deref(), Some("first"));

        // The stored rows rebuild into the same model.
        let history = ClipboardHistory::from_entries(limits, entries);
        assert_eq!(history.entries().len(), 4);
        store
            .replace_clipboard_history(history.entries())
            .expect("write");
        assert_eq!(store.clipboard_history(10).expect("read").len(), 4);
    }

    #[test]
    fn clipboard_entries_keep_their_source_application() {
        let store = Store::open_in_memory().expect("store");
        let limits = ClipboardLimits::new(10, 1 << 20);
        let source = SourceApp::new("Safari").with_bundle_id("com.apple.Safari");
        store
            .push_clipboard(
                ClipboardEntry::text("first", 10).with_source(Some(source.clone())),
                &limits,
                10,
            )
            .expect("push");
        store
            .push_clipboard(ClipboardEntry::text("second", 20), &limits, 20)
            .expect("push");

        let entries = store.clipboard_history(10).expect("read");
        let sourced = entries
            .iter()
            .find(|entry| entry.text.as_deref() == Some("first"))
            .expect("entry");
        assert_eq!(sourced.source.as_ref(), Some(&source));
        // An entry without a source keeps an empty one, so the panel can tell
        // "unknown" from "recorded".
        let unsourced = entries
            .iter()
            .find(|entry| entry.text.as_deref() == Some("second"))
            .expect("entry");
        assert_eq!(unsourced.source, None);
    }

    #[test]
    fn the_store_deduplicates_and_evicts_like_the_model() {
        let store = Store::open_in_memory().expect("store");
        let limits = ClipboardLimits::new(2, 1 << 20);
        store
            .push_clipboard(ClipboardEntry::text("one", 1), &limits, 1)
            .expect("push");
        store
            .push_clipboard(ClipboardEntry::text("two", 2), &limits, 2)
            .expect("push");

        // The same content again moves to the top instead of being stored
        // twice, and keeps its original creation time.
        let id = ClipboardEntry::text("one", 1).id;
        assert_eq!(
            store
                .push_clipboard(ClipboardEntry::text("one", 99), &limits, 30)
                .expect("push"),
            PushOutcome::MovedToTop { id: id.clone() }
        );
        assert_eq!(store.clipboard_history(10).expect("read").len(), 2);
        let top = store.clipboard_history(1).expect("read").remove(0);
        assert_eq!(top.id, id);
        assert_eq!(top.created_at, 1);
        assert_eq!(top.last_used, 30);

        // A third distinct entry evicts the least recently used one.
        store
            .push_clipboard(ClipboardEntry::text("three", 3), &limits, 40)
            .expect("push");
        let entries = store.clipboard_history(10).expect("read");
        assert_eq!(entries.len(), 2);
        assert!(entries
            .iter()
            .all(|entry| entry.id != ClipboardEntry::text("two", 2).id));
    }

    #[test]
    fn the_store_never_writes_a_rejected_entry() {
        let store = Store::open_in_memory().expect("store");
        let limits = ClipboardLimits::new(10, 16);
        assert_eq!(
            store
                .push_clipboard(ClipboardEntry::text("   ", 1), &limits, 1)
                .expect("push"),
            PushOutcome::Rejected {
                reason: RejectReason::Empty
            }
        );
        assert_eq!(
            store
                .push_clipboard(ClipboardEntry::text("0123456789abcdef!", 1), &limits, 1)
                .expect("push"),
            PushOutcome::Rejected {
                reason: RejectReason::TooLarge {
                    byte_size: 17,
                    max_bytes: 16
                }
            }
        );
        assert_eq!(
            store
                .push_clipboard(
                    ClipboardEntry::text("one", 1),
                    &ClipboardLimits::new(0, 1024),
                    1
                )
                .expect("push"),
            PushOutcome::Rejected {
                reason: RejectReason::Disabled
            }
        );
        assert!(store.clipboard_history(10).expect("read").is_empty());
    }

    #[test]
    fn pinned_clipboard_entries_survive_eviction_in_the_store() {
        let store = Store::open_in_memory().expect("store");
        let limits = ClipboardLimits::new(2, 1 << 20);
        store
            .push_clipboard(ClipboardEntry::text("pinned", 1), &limits, 1)
            .expect("push");
        let pinned = ClipboardEntry::text("pinned", 1).id;
        assert!(store
            .set_clipboard_pinned(&pinned, true, &limits)
            .expect("pin")
            .is_empty());
        assert!(store
            .push_clipboard(ClipboardEntry::text("two", 2), &limits, 2)
            .expect("push")
            .is_stored());
        assert!(store
            .push_clipboard(ClipboardEntry::text("three", 3), &limits, 3)
            .expect("push")
            .is_stored());
        let entries = store.clipboard_history(10).expect("read");
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].id, pinned);
        assert!(entries[0].pinned);

        // Unpinning alone still fits: the bounds keep two entries either way.
        assert!(store
            .set_clipboard_pinned(&pinned, false, &limits)
            .expect("unpin")
            .is_empty());
        store
            .push_clipboard(ClipboardEntry::text("four", 4), &limits, 4)
            .expect("push");
        // Now the unpinned entry is the oldest one, so the next push drops it.
        assert!(store
            .clipboard_history(10)
            .expect("read")
            .iter()
            .all(|entry| entry.id != pinned));
        assert_eq!(store.clipboard_history(10).expect("read").len(), 2);
    }

    #[test]
    fn clipboard_touch_remove_and_clear_work_on_the_store() {
        let store = Store::open_in_memory().expect("store");
        let limits = ClipboardLimits::default();
        for (text, now) in [("one", 1), ("two", 2), ("pinned", 3)] {
            store
                .push_clipboard(ClipboardEntry::text(text, now), &limits, now)
                .expect("push");
        }
        let one = ClipboardEntry::text("one", 1).id;
        let pinned = ClipboardEntry::text("pinned", 3).id;

        assert!(store.touch_clipboard(&one, 50).expect("touch"));
        assert!(!store.touch_clipboard("missing", 51).expect("touch"));
        assert_eq!(store.clipboard_history(1).expect("read")[0].id, one);

        store
            .set_clipboard_pinned(&pinned, true, &limits)
            .expect("pin");
        assert_eq!(store.clear_clipboard(true).expect("clear"), 2);
        let entries = store.clipboard_history(10).expect("read");
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].id, pinned);

        assert!(store.remove_clipboard(&pinned).expect("remove"));
        assert!(!store.remove_clipboard(&pinned).expect("remove"));
        assert!(store.clipboard_history(10).expect("read").is_empty());
        assert_eq!(store.clear_clipboard(false).expect("clear"), 0);
    }

    #[test]
    fn pinning_something_that_is_not_stored_writes_nothing() {
        let directory = crate::fixture_dir();
        let path = directory.path().join("flickdash.sqlite3");
        let limits = ClipboardLimits::new(5, 1 << 20);
        let store = Store::open(&path).expect("open");
        let stored = store
            .push_clipboard(ClipboardEntry::text("one", 1), &limits, 1)
            .expect("push");
        let id = stored.entry_id().expect("id").to_string();

        // A missing id and an id that already carries the requested flag are
        // both no-ops: the entry is unchanged either way.
        assert!(store
            .set_clipboard_pinned("missing", true, &limits)
            .expect("pin")
            .is_empty());
        store.set_clipboard_pinned(&id, true, &limits).expect("pin");
        let pinned = || {
            store
                .clipboard_history(5)
                .expect("read")
                .into_iter()
                .find(|entry| entry.id == id)
                .expect("stored")
        };
        assert!(pinned().pinned);
        assert_eq!(pinned().created_at, 1, "a no-op pin does not rewrite");
        assert!(store
            .set_clipboard_pinned(&id, true, &limits)
            .expect("pin again")
            .is_empty());
        assert!(pinned().pinned);
        assert!(store
            .set_clipboard_pinned(&id, false, &limits)
            .expect("unpin")
            .is_empty());
        assert!(!pinned().pinned);
    }

    /// The bounds are applied to everything that is stored, not to the first
    /// page of it. Reading only a few rows would let a history grow past its
    /// bound after enough pushes.
    #[test]
    fn the_bounds_apply_to_the_whole_stored_history() {
        let store = Store::open_in_memory().expect("store");
        let limits = ClipboardLimits::new(4, 1 << 20);
        for now in 1..=30 {
            store
                .push_clipboard(
                    ClipboardEntry::text(format!("entry-{now}"), now),
                    &limits,
                    now,
                )
                .expect("push");
        }
        let entries = store.clipboard_history(100).expect("read");
        assert_eq!(entries.len(), 4, "the stored list respects the bound");
        assert_eq!(entries[0].text.as_deref(), Some("entry-30"));
        assert_eq!(entries[3].text.as_deref(), Some("entry-27"));

        // A pinned entry is protected no matter how far back it sits.
        let oldest = entries[3].id.clone();
        store
            .set_clipboard_pinned(&oldest, true, &limits)
            .expect("pin");
        for now in 31..=40 {
            store
                .push_clipboard(
                    ClipboardEntry::text(format!("entry-{now}"), now),
                    &limits,
                    now,
                )
                .expect("push");
        }
        let entries = store.clipboard_history(100).expect("read");
        assert_eq!(entries.len(), 4);
        assert!(entries.iter().any(|entry| entry.id == oldest));
    }

    #[test]
    fn clipboard_history_survives_reopen() {
        let directory = crate::fixture_dir();
        let path = directory.path().join("flickdash.sqlite3");
        let limits = ClipboardLimits::new(5, 1 << 20);
        {
            let store = Store::open(&path).expect("open");
            store
                .push_clipboard(ClipboardEntry::text("keep me", 10), &limits, 10)
                .expect("push");
            store
                .push_clipboard(ClipboardEntry::image(1024, b"png", 11), &limits, 11)
                .expect("push");
            let image = store.clipboard_history(1).expect("read").remove(0);
            store
                .set_clipboard_pinned(&image.id, true, &limits)
                .expect("pin");
        }
        let store = Store::open(&path).expect("reopen");
        let entries = store.clipboard_history(10).expect("read");
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].kind, ClipboardKind::Image);
        assert!(entries[0].pinned);
        assert_eq!(entries[1].text.as_deref(), Some("keep me"));
    }

    #[test]
    fn snippets_round_trip_through_the_store() {
        let store = Store::open_in_memory().expect("store");
        let signature =
            Snippet::new("邮件签名", ";sig", "Best,\n{user}{cursor}", 10).expect("snippet");
        let address = Snippet::new("地址", ";addr", " somewhere", 11).expect("snippet");
        assert!(matches!(
            store.save_snippet(&signature).expect("save"),
            SnippetOutcome::Saved { .. }
        ));
        assert!(matches!(
            store.save_snippet(&address).expect("save"),
            SnippetOutcome::Saved { .. }
        ));

        let stored = store.snippets().expect("read");
        assert_eq!(stored.len(), 2);
        assert_eq!(stored[0], address, "ordered by trigger");
        assert_eq!(stored[1], signature);

        let library = store.snippet_library().expect("library");
        assert_eq!(library.len(), 2);
        assert_eq!(
            library.by_keyword(";SIG").map(|item| item.name.as_str()),
            Some("邮件签名")
        );
        let expansion = library
            .by_keyword(";sig")
            .expect("found")
            .expand(&crate::snippet::ExpansionContext::new().with_value("user", "jerry"));
        assert_eq!(expansion.text, "Best,\njerry");
        assert_eq!(expansion.cursor, Some(expansion.text.chars().count()));
    }

    #[test]
    fn editing_a_snippet_keeps_its_id_and_creation_time() {
        let store = Store::open_in_memory().expect("store");
        let original = Snippet::new("签名", ";sig", "old", 10).expect("snippet");
        store.save_snippet(&original).expect("save");
        let edited = Snippet {
            name: "签名（更新）".to_string(),
            body: "new {date}".to_string(),
            updated_at: 30,
            ..original.clone()
        };
        assert!(matches!(
            store.save_snippet(&edited).expect("save"),
            SnippetOutcome::Saved { .. }
        ));
        let stored = store.snippets().expect("read");
        assert_eq!(stored.len(), 1, "an edit replaces the row");
        assert_eq!(stored[0].id, original.id);
        assert_eq!(stored[0].name, "签名（更新）");
        assert_eq!(stored[0].body, "new {date}");
        assert_eq!(stored[0].updated_at, 30);
    }

    #[test]
    fn a_conflicting_snippet_keyword_keeps_the_existing_row() {
        let store = Store::open_in_memory().expect("store");
        let owner = Snippet::new("签名", ";sig", "mine", 10).expect("snippet");
        store.save_snippet(&owner).expect("save");
        let rival = Snippet::new("别的签名", ";SIG", "theirs", 11).expect("snippet");
        assert_eq!(
            store.save_snippet(&rival).expect("save"),
            SnippetOutcome::Conflict {
                existing_id: owner.id.clone()
            }
        );
        let stored = store.snippets().expect("read");
        assert_eq!(stored.len(), 1, "nothing is written on a conflict");
        assert_eq!(stored[0].id, owner.id);
        assert_eq!(stored[0].body, "mine");
    }

    #[test]
    fn an_invalid_snippet_is_refused_before_it_is_written() {
        let store = Store::open_in_memory().expect("store");
        let invalid = Snippet {
            id: "snippet:manual".to_string(),
            name: "无正文".to_string(),
            keyword: ";empty".to_string(),
            body: String::new(),
            created_at: 1,
            updated_at: 1,
        };
        let error = store.save_snippet(&invalid).expect_err("refused");
        assert!(
            matches!(error, StoreError::InvalidInput(_)),
            "an invalid snippet is bad input, not damage: {error:?}"
        );
        assert!(store.snippets().expect("read").is_empty());
    }

    #[test]
    fn snippets_can_be_removed_and_survive_reopen() {
        let directory = crate::fixture_dir();
        let path = directory.path().join("flickdash.sqlite3");
        let signature = Snippet::new("签名", ";sig", "Best,", 10).expect("snippet");
        let other = Snippet::new("地址", ";addr", " somewhere", 11).expect("snippet");
        {
            let store = Store::open(&path).expect("open");
            store.save_snippet(&signature).expect("save");
            store.save_snippet(&other).expect("save");
        }
        let store = Store::open(&path).expect("reopen");
        assert_eq!(store.snippets().expect("read").len(), 2);
        assert!(store.remove_snippet(&other.id).expect("remove"));
        assert!(!store.remove_snippet(&other.id).expect("remove"));
        assert!(!store.remove_snippet("missing").expect("remove"));
        let stored = store.snippets().expect("read");
        assert_eq!(stored.len(), 1);
        assert_eq!(stored[0].id, signature.id);
    }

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
        store
            .replace_command_cache("app", &first, 1)
            .expect("write");
        let second = vec![
            Command::app("/b.app", Some("b".into()), "B"),
            Command::app("/c.app", Some("c".into()), "C"),
        ];
        store
            .replace_command_cache("app", &second, 2)
            .expect("write");
        let loaded = store.load_command_cache("app").expect("read");
        assert_eq!(loaded.len(), 2);
        assert_eq!(loaded[0].id, "app:b");
        assert_eq!(loaded[1].title, "C");
    }

    #[test]
    fn store_survives_reopen() {
        let directory = crate::fixture_dir();
        let path = directory.path().join("flickdash.sqlite3");
        {
            let store = Store::open(&path).expect("open");
            store.set_setting("theme", "dark").expect("write");
            store.record_use("app:one", 10).expect("record");
        }
        let store = Store::open(&path).expect("reopen");
        assert_eq!(
            store.get_setting("theme").expect("read"),
            Some("dark".into())
        );
        assert_eq!(store.usage().expect("usage").get("app:one"), Some(&(1, 10)));
    }

    #[test]
    fn preferences_survive_reopen() {
        let directory = crate::fixture_dir();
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
            store
                .add_link("Docs", "https://example.com", 11)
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
        let first = store
            .add_link("Docs", "https://example.com", 10)
            .expect("add");
        let again = store
            .add_link("Docs", "https://example.com", 20)
            .expect("add");
        assert_eq!(first.id, again.id);
        assert_eq!(store.links().expect("read").len(), 1);
        store
            .add_link("Other", "https://other.example", 21)
            .expect("add");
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
        let first = store
            .add_link("Docs", "https://example.com", 10)
            .expect("add");
        let updated = store
            .add_link("Docs", "https://example.org", 20)
            .expect("add");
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
        let link = store
            .add_link("Docs", "https://example.com", 10)
            .expect("add");
        store.set_alias(&link.id, "文档", 11).expect("alias");
        assert!(store
            .update_link(&link.id, "Documentation", "https://example.org")
            .expect("update"));
        assert!(!store
            .update_link("missing", "Title", "https://example.com")
            .expect("update"));
        let stored = store
            .link_by_title("Documentation")
            .expect("read")
            .expect("found");
        assert_eq!(stored.id, link.id);
        assert_eq!(stored.target, "https://example.org");
        assert_eq!(store.aliases().expect("aliases").len(), 1);
        assert_eq!(
            store.remove_aliases_for_command(&link.id).expect("cleanup"),
            1
        );
        assert!(store.aliases().expect("aliases").is_empty());
    }

    #[test]
    fn migrates_v4_database_to_v5_and_manages_command_hotkeys() {
        let dir = crate::fixture_dir();
        let path = dir.path().join("v4.sqlite");
        {
            let conn = rusqlite::Connection::open(&path).expect("open");
            conn.execute_batch(SCHEMA_V2).expect("v2");
            conn.execute_batch(SCHEMA_V3).expect("v3");
            conn.execute_batch(
                "CREATE TABLE IF NOT EXISTS plugins (
                    id TEXT PRIMARY KEY COLLATE NOCASE,
                    version TEXT,
                    preferences TEXT NOT NULL DEFAULT '{}',
                    enabled INTEGER NOT NULL DEFAULT 0 CHECK(enabled IN (0,1))
                );
                PRAGMA user_version = 4;
                INSERT INTO settings (key, value) VALUES ('theme', 'dark');",
            )
            .expect("v4");
        }
        let store = Store::open(&path).expect("migrate");
        assert_eq!(
            store.get_setting("theme").expect("read").as_deref(),
            Some("dark")
        );
        let binding = CommandHotkey {
            command_id: "app:notes".into(),
            shortcut: "cmd+shift+n".into(),
            enabled: true,
            updated_at: 100,
        };
        store.upsert_command_hotkey(&binding).expect("upsert");
        let all = store.list_command_hotkeys().expect("list");
        assert_eq!(all, vec![binding]);
        assert!(store.delete_command_hotkey("app:notes").expect("delete"));
        assert!(store.list_command_hotkeys().expect("empty").is_empty());
    }

    #[test]
    fn favorites_toggle_reorder_and_persist() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("favorites.sqlite");
        {
            let store = Store::open(&path).expect("open");
            assert!(store.favorites().expect("empty").is_empty());
            let list = store.favorite_toggle("app:a", 10).expect("add a");
            assert_eq!(list, vec!["app:a"]);
            let list = store.favorite_toggle("app:b", 20).expect("add b");
            assert_eq!(list, vec!["app:a", "app:b"]);
            let list = store.favorite_toggle("app:c", 30).expect("add c");
            assert_eq!(list, vec!["app:a", "app:b", "app:c"]);

            let reordered = store
                .favorites_reorder(&["app:c".into(), "unknown".into(), "app:a".into()])
                .expect("reorder");
            assert_eq!(reordered, vec!["app:c", "app:a", "app:b"]);

            let removed = store.favorite_toggle("app:a", 40).expect("remove a");
            assert_eq!(removed, vec!["app:c", "app:b"]);
        }
        let reopened = Store::open(&path).expect("reopen");
        assert_eq!(reopened.schema_version().expect("version"), SCHEMA_VERSION);
        assert_eq!(
            reopened.favorites().expect("persisted"),
            vec!["app:c", "app:b"]
        );
    }

    #[test]
    fn file_index_round_trips_through_sqlite() {
        let store = Store::open_in_memory().expect("store");
        assert!(store.load_file_index().expect("empty").is_empty());
        let entries = vec![
            crate::files::FileEntry {
                name: "report.pdf".into(),
                path: std::path::PathBuf::from("/demo/docs/report.pdf"),
                is_dir: false,
                size: Some(2048),
                modified: Some(1_700_000_000),
                depth: 2,
            },
            crate::files::FileEntry {
                name: "docs".into(),
                path: std::path::PathBuf::from("/demo/docs"),
                is_dir: true,
                size: None,
                modified: Some(1_700_000_010),
                depth: 1,
            },
        ];
        store.save_file_index(&entries).expect("save");
        let loaded = store.load_file_index().expect("load");
        assert_eq!(loaded.len(), 2);
        assert_eq!(loaded[0].name, "docs");
        assert!(loaded[0].is_dir);
        assert_eq!(loaded[1].name, "report.pdf");
        assert_eq!(loaded[1].size, Some(2048));
    }

    #[test]
    fn file_index_snapshot_cache_is_generation_checked() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("flickdash.sqlite3");
        let store = Store::open(&path).unwrap();
        assert_eq!(store.file_index_generation().unwrap(), 0);
        assert!(store.load_cached_file_index().is_none());

        let entries = vec![crate::files::FileEntry {
            name: "report.md".into(),
            path: std::path::PathBuf::from("/demo/report.md"),
            is_dir: false,
            size: Some(12),
            modified: Some(1_700_000_000),
            depth: 1,
        }];
        let generation = store
            .save_file_snapshot_with_dir_ids_and_generation(
                entries.iter(),
                &std::collections::HashMap::new(),
                &[],
            )
            .unwrap();
        assert_eq!(generation, 1);
        assert_eq!(store.file_index_generation().unwrap(), 1);

        let index = crate::files::FileIndex::new(entries.clone());
        store.save_cached_file_index(generation, &index);
        assert_eq!(store.load_cached_file_index().unwrap(), index);

        let next_generation = store
            .apply_file_index_diff_with_generation(
                &[],
                &[crate::files::FileEntry {
                    name: "notes.md".into(),
                    path: std::path::PathBuf::from("/demo/notes.md"),
                    is_dir: false,
                    size: Some(3),
                    modified: Some(1_700_000_001),
                    depth: 1,
                }],
                &[],
                &[],
                &[],
            )
            .unwrap();
        assert_eq!(next_generation, 2);
        assert!(
            store.load_cached_file_index().is_none(),
            "a stale generation must fall back to SQLite"
        );
    }

    #[test]
    fn plugin_permission_grants_are_preserved_and_new_ones_require_confirmation() {
        let store = Store::open_in_memory().expect("store");
        store
            .register_plugin(&crate::registry::Plugin {
                id: "native-fixture".into(),
                version: Some("1.0.0".into()),
                enabled: false,
            })
            .expect("register");
        store
            .sync_plugin_permissions(
                "native-fixture",
                &["storage".into(), "clipboard.write".into()],
                true,
            )
            .expect("fresh grants");
        assert_eq!(
            store
                .plugin_permission_allowed("native-fixture", "storage")
                .unwrap(),
            Some(true)
        );
        assert!(store
            .set_plugin_permission("native-fixture", "clipboard.write", false)
            .unwrap());

        store
            .sync_plugin_permissions(
                "native-fixture",
                &[
                    "clipboard.write".into(),
                    "storage".into(),
                    "selection.read".into(),
                ],
                false,
            )
            .expect("upgrade grants");
        assert_eq!(
            store
                .plugin_permission_allowed("native-fixture", "storage")
                .unwrap(),
            Some(true)
        );
        assert_eq!(
            store
                .plugin_permission_allowed("native-fixture", "clipboard.write")
                .unwrap(),
            Some(false),
            "a revoked permission stays revoked across an upgrade"
        );
        assert_eq!(
            store
                .plugin_permission_allowed("native-fixture", "selection.read")
                .unwrap(),
            Some(false),
            "a newly introduced permission is not granted automatically"
        );

        store
            .sync_plugin_permissions("native-fixture", &["storage".into()], false)
            .expect("removed permissions");
        assert_eq!(
            store
                .plugin_permission_allowed("native-fixture", "selection.read")
                .unwrap(),
            None
        );
        assert_eq!(
            store.remove_plugin_permissions("native-fixture").unwrap(),
            1
        );
    }

    #[test]
    fn file_index_incremental_diff_and_dir_ids_round_trip() {
        let store = Store::open_in_memory().expect("open");
        let keep = crate::files::FileEntry {
            name: "keep.txt".into(),
            path: std::path::PathBuf::from("/root/keep.txt"),
            is_dir: false,
            size: Some(12),
            modified: Some(100),
            depth: 1,
        };
        let old = crate::files::FileEntry {
            name: "old.txt".into(),
            path: std::path::PathBuf::from("/root/old/old.txt"),
            is_dir: false,
            size: Some(5),
            modified: Some(90),
            depth: 2,
        };
        let mut dir_ids = std::collections::HashMap::new();
        dir_ids.insert(10u64, std::path::PathBuf::from("/root"));
        dir_ids.insert(11u64, std::path::PathBuf::from("/root/old"));
        store
            .save_file_snapshot_with_dir_ids(
                &[keep.clone(), old.clone()],
                &dir_ids,
                &[("file.usn_cursors.v1", "{\"a\":1}")],
            )
            .expect("save snapshot");
        assert_eq!(store.load_file_dir_ids().unwrap().len(), 2);

        let added = crate::files::FileEntry {
            name: "new.md".into(),
            path: std::path::PathBuf::from("/root/new/new.md"),
            is_dir: false,
            size: Some(42),
            modified: Some(200),
            depth: 2,
        };
        store
            .apply_file_index_diff(
                std::slice::from_ref(&old.path),
                std::slice::from_ref(&added),
                &[11u64],
                &[(12u64, std::path::PathBuf::from("/root/new"))],
                &[("file.usn_cursors.v1", "{\"a\":2}")],
            )
            .expect("apply diff");

        let loaded_entries = store.load_file_index().unwrap();
        assert_eq!(loaded_entries, vec![keep, added]);
        let loaded_dirs = store.load_file_dir_ids().unwrap();
        assert_eq!(
            loaded_dirs.get(&10),
            Some(&std::path::PathBuf::from("/root"))
        );
        assert_eq!(loaded_dirs.get(&11), None);
        assert_eq!(
            loaded_dirs.get(&12),
            Some(&std::path::PathBuf::from("/root/new"))
        );
        assert_eq!(
            store.get_setting("file.usn_cursors.v1").unwrap().as_deref(),
            Some("{\"a\":2}")
        );
    }
}

mod clipboard_items;
