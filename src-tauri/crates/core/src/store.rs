use std::path::Path;

use rusqlite::{params, Connection};

use crate::index::UsageMap;
use crate::model::Command;

const SCHEMA_VERSION: i32 = 1;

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
";

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("database error: {0}")]
    Database(#[from] rusqlite::Error),
    #[error("serialization error: {0}")]
    Serialization(#[from] serde_json::Error),
}

pub struct Store {
    connection: Connection,
}

impl Store {
    pub fn open(path: &Path) -> Result<Self, StoreError> {
        let connection = Connection::open(path)?;
        Self::prepare(connection)
    }

    pub fn open_in_memory() -> Result<Self, StoreError> {
        let connection = Connection::open_in_memory()?;
        Self::prepare(connection)
    }

    fn prepare(connection: Connection) -> Result<Self, StoreError> {
        connection.execute_batch("PRAGMA journal_mode = WAL; PRAGMA foreign_keys = ON;")?;
        let version: i32 = connection.query_row("PRAGMA user_version", [], |row| row.get(0))?;
        if version < SCHEMA_VERSION {
            connection.execute_batch(SCHEMA)?;
            connection.execute_batch(&format!("PRAGMA user_version = {SCHEMA_VERSION};"))?;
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
}
