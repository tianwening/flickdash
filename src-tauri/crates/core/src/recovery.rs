//! Recovery of a damaged preferences database.
//!
//! The launcher keeps its preferences, the usage counters and the search
//! history in one SQLite file. Losing that file means losing the user's
//! settings, so a failure to open it has to be handled carefully:
//!
//! * A locked or read-only database is a temporary condition. The file stays
//!   where it is and the error is reported.
//! * A failed migration is not damage either. The file stays where it is.
//! * Only a file that is confirmed to be corrupt is recovered. The damaged
//!   files are copied to a backup first, so the data can still be inspected,
//!   and only then are they moved aside and a fresh database is created.

use std::path::{Path, PathBuf};

use crate::store::{OpenOutcome, Store, StoreError};

/// The sidecar files that belong to a database. They have to be moved and
/// backed up together with the main file, otherwise the write-ahead log
/// would end up next to a different database.
const SIDECARS: [&str; 2] = ["-wal", "-shm"];

/// Opens the database at `path` and only recovers it when the file is
/// confirmed to be corrupt.
pub fn open_recovering(path: &Path) -> Result<(Store, OpenOutcome), StoreError> {
    match Store::open(path) {
        Ok(store) => match store.integrity_check() {
            Ok(true) => Ok((store, OpenOutcome::Opened)),
            Ok(false) => {
                drop(store);
                recover(path)
            }
            Err(error) => Err(error),
        },
        Err(StoreError::Corrupt(_)) => recover(path),
        Err(error) => Err(error),
    }
}

/// Backs up the damaged files, moves them aside and creates a new database.
fn recover(path: &Path) -> Result<(Store, OpenOutcome), StoreError> {
    let stamp = timestamp();
    let backup = backup_files(path, stamp)?;
    move_aside(path, stamp)?;
    let store = Store::open(path).map_err(|error| {
        StoreError::BackupFailed(format!(
            "the damaged database was moved aside but a new one could not be created: {error}"
        ))
    })?;
    Ok((store, OpenOutcome::Recovered { backup }))
}

/// The file name of the database with an extra suffix, for example
/// `flickdash.sqlite3-wal`.
fn sidecar(path: &Path, suffix: &str) -> PathBuf {
    let name = path
        .file_name()
        .map(|value| value.to_string_lossy().to_string())
        .unwrap_or_else(|| "flickdash.sqlite3".to_string());
    path.with_file_name(format!("{name}{suffix}"))
}

/// Copies the database and its sidecars next to the original. The copy is
/// verified before the original is touched.
fn backup_files(path: &Path, stamp: u64) -> Result<PathBuf, StoreError> {
    let backup = path.with_extension(format!("backup-{stamp}"));
    let mut copied = false;
    for suffix in std::iter::once(String::new()).chain(
        SIDECARS
            .iter()
            .map(|value| value.to_string()),
    ) {
        let source = if suffix.is_empty() {
            path.to_path_buf()
        } else {
            sidecar(path, &suffix)
        };
        if !source.exists() {
            continue;
        }
        let target = if suffix.is_empty() {
            backup.clone()
        } else {
            sidecar(&backup, &suffix)
        };
        std::fs::copy(&source, &target)
            .map_err(|error| StoreError::BackupFailed(format!("{}: {error}", target.display())))?;
        let source_size = std::fs::metadata(&source).map(|meta| meta.len()).unwrap_or(0);
        let target_size = std::fs::metadata(&target).map(|meta| meta.len()).unwrap_or(0);
        if source_size != target_size {
            return Err(StoreError::BackupFailed(format!(
                "{}: the copy is incomplete",
                target.display()
            )));
        }
        copied = true;
    }
    if !copied {
        return Err(StoreError::BackupFailed(format!(
            "{}: there is nothing to back up",
            path.display()
        )));
    }
    Ok(backup)
}

/// Moves the damaged files aside. When a rename fails the files that were
/// already moved are put back, so the data never ends up split across two
/// places.
fn move_aside(path: &Path, stamp: u64) -> Result<(), StoreError> {
    let mut moved: Vec<(PathBuf, PathBuf)> = Vec::new();
    for suffix in std::iter::once(String::new()).chain(
        SIDECARS
            .iter()
            .map(|value| value.to_string()),
    ) {
        let source = if suffix.is_empty() {
            path.to_path_buf()
        } else {
            sidecar(path, &suffix)
        };
        if !source.exists() {
            continue;
        }
        let target = source.with_extension(format!("corrupt-{stamp}"));
        if let Err(error) = std::fs::rename(&source, &target) {
            for (moved_source, moved_target) in moved.iter().rev() {
                let _ = std::fs::rename(moved_target, moved_source);
            }
            return Err(StoreError::BackupFailed(format!(
                "{}: {error}",
                source.display()
            )));
        }
        moved.push((source, target));
    }
    Ok(())
}

/// A timestamp for the backup names. It only has to be unique per second.
fn timestamp() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|value| value.as_secs())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::StoreError;

    #[test]
    fn a_healthy_database_is_opened_as_it_is() {
        let directory = tempfile::tempdir().expect("tempdir");
        let path = directory.path().join("flickdash.sqlite3");
        let (store, outcome) = open_recovering(&path).expect("open");
        assert_eq!(outcome, OpenOutcome::Opened);
        store.set_setting("hotkey", "ctrl+alt+space").expect("write");
    }

    #[test]
    fn a_corrupt_database_is_backed_up_and_replaced() {
        let directory = tempfile::tempdir().expect("tempdir");
        let path = directory.path().join("flickdash.sqlite3");
        let original = b"this is not a sqlite database at all";
        std::fs::write(&path, original).expect("write");

        let (store, outcome) = open_recovering(&path).expect("recovered");
        let OpenOutcome::Recovered { backup } = outcome else {
            panic!("the corrupt file should have been recovered");
        };
        assert!(backup.exists(), "the backup has to exist");
        assert_eq!(
            std::fs::read(&backup).expect("read backup"),
            original.to_vec(),
            "the backup has to hold the original bytes"
        );
        assert!(!path
            .to_string_lossy()
            .contains("corrupt-"));
        // The new database works.
        store.set_setting("hotkey", "ctrl+alt+space").expect("write");
        assert_eq!(
            store.get_setting("hotkey").expect("read"),
            Some("ctrl+alt+space".to_string())
        );
    }

    #[test]
    fn a_read_only_database_is_left_alone() {
        let directory = tempfile::tempdir().expect("tempdir");
        let path = directory.path().join("flickdash.sqlite3");
        {
            let store = Store::open(&path).expect("open");
            store.set_setting("hotkey", "ctrl+alt+space").expect("write");
        }
        let mut permissions = std::fs::metadata(&path).expect("metadata").permissions();
        #[allow(clippy::permissions_set_readonly_false)]
        {
            permissions.set_readonly(true);
        }
        std::fs::set_permissions(&path, permissions).expect("chmod");
        let before = std::fs::read(&path).expect("read");

        // A read-only file is not damage. Whatever the open returns, the
        // database must not be moved aside and the data must survive.
        let outcome = open_recovering(&path);
        if let Err(error) = &outcome {
            assert!(
                !matches!(error, StoreError::Corrupt(_)),
                "a read-only database is not corrupt: {error}"
            );
        }
        assert!(path.exists(), "the database has to stay where it is");
        assert_eq!(std::fs::read(&path).expect("read"), before);
        let mut permissions = std::fs::metadata(&path).expect("metadata").permissions();
        #[allow(clippy::permissions_set_readonly_false)]
        {
            permissions.set_readonly(false);
        }
        std::fs::set_permissions(&path, permissions).expect("chmod");
        let store = Store::open(&path).expect("reopen");
        assert_eq!(
            store.get_setting("hotkey").expect("read"),
            Some("ctrl+alt+space".to_string()),
            "the data has to survive a failed open"
        );
    }

    #[test]
    fn a_failed_migration_is_left_alone() {
        let directory = tempfile::tempdir().expect("tempdir");
        let path = directory.path().join("flickdash.sqlite3");
        {
            // An index with the same name as one of the tables makes the
            // migration fail.
            let connection = rusqlite::Connection::open(&path).expect("open");
            connection
                .execute_batch(
                    "CREATE TABLE other (a TEXT);
                     CREATE INDEX usage ON other(a);
                     PRAGMA user_version = 1;",
                )
                .expect("prepare");
        }

        let result = open_recovering(&path);
        match result {
            Err(StoreError::MigrationFailed(_)) => {}
            Err(other) => panic!("unexpected error: {other:?}"),
            Ok(_) => panic!("a failed migration must not be recovered"),
        }
        assert!(path.exists(), "the database has to stay where it is");
        let leftovers: Vec<String> = std::fs::read_dir(directory.path())
            .expect("read dir")
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().to_string())
            .filter(|name| name.contains("backup-") || name.contains("corrupt-"))
            .collect();
        assert!(
            leftovers.is_empty(),
            "a failed migration must not create a recovery copy: {leftovers:?}"
        );
    }
}
