use super::*;

impl Store {
    /// Every stored clipboard entry, in display order.
    ///
    /// `limit` only bounds how much is read: the bounds that decide what is
    /// *kept* live in [`ClipboardLimits`] and are applied by the write path.
    pub fn clipboard_history(&self, limit: usize) -> Result<Vec<ClipboardEntry>, StoreError> {
        let sql = format!(
            "SELECT {CLIPBOARD_COLUMNS} FROM clipboard_items
             ORDER BY pinned DESC, last_used DESC, id LIMIT ?1"
        );
        let mut statement = self.connection.prepare(&sql)?;
        let rows = statement.query_map(
            params![i64::try_from(limit).unwrap_or(i64::MAX)],
            clipboard_row,
        )?;
        let mut entries = Vec::new();
        for row in rows {
            entries.push(row?);
        }
        Ok(entries)
    }

    /// Import previews need only identity and space usage, never stored text.
    pub fn clipboard_inventory(&self) -> Result<Vec<(String, usize)>, StoreError> {
        let mut query = self
            .connection
            .prepare("SELECT content_hash, byte_size FROM clipboard_items")?;
        let rows = query.query_map([], |row| Ok((row.get(0)?, row.get::<_, i64>(1)? as usize)))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Insert only if there is still room. Never use normal capture's eviction
    /// or duplicate promotion during a migration.
    pub fn import_clipboard_text(&self, entry: &ClipboardEntry) -> Result<bool, StoreError> {
        let limits = ClipboardLimits::default();
        if entry.kind != ClipboardKind::Text || !entry.is_storable() {
            return Ok(false);
        }
        let count = self.connection.execute(
            "INSERT INTO clipboard_items
             (id, kind, content_hash, text, byte_size, pinned, created_at, last_used)
             SELECT ?1, 'text', ?2, ?3, ?4, ?5, ?6, ?7
             WHERE (SELECT count(*) FROM clipboard_items) < ?8
               AND (SELECT coalesce(sum(byte_size), 0) FROM clipboard_items) + ?4 <= ?9",
            params![
                entry.id,
                entry.content_hash,
                entry.text,
                entry.byte_size as i64,
                entry.pinned,
                entry.created_at,
                entry.last_used,
                limits.max_items as i64,
                limits.max_bytes as i64
            ],
        )?;
        Ok(count == 1)
    }

    /// Writes the clipboard history back, so the stored rows and the in-memory
    /// model cannot drift apart.
    ///
    /// The whole list is replaced in one transaction: an entry the model
    /// evicted has to disappear from the database in the same step, and a
    /// failure leaves the previous history intact.
    pub fn replace_clipboard_history(&self, entries: &[ClipboardEntry]) -> Result<(), StoreError> {
        self.save_clipboard_snapshot(entries, None)
    }

    pub fn clipboard_png(&self, id: &str) -> Result<Option<Vec<u8>>, StoreError> {
        Ok(self
            .connection
            .query_row(
                "SELECT png FROM clipboard_items WHERE id=?1 AND kind='image' AND png IS NOT NULL",
                [id],
                |row| row.get(0),
            )
            .optional()?)
    }

    /// Image bytes share the lifetime and transaction of the history row.
    pub fn save_clipboard_snapshot(
        &self,
        entries: &[ClipboardEntry],
        image: Option<(&str, &[u8])>,
    ) -> Result<(), StoreError> {
        let transaction = self.connection.unchecked_transaction()?;
        let retained = entries
            .iter()
            .filter(|e| e.kind == ClipboardKind::Image)
            .map(|e| self.clipboard_png(&e.id).map(|png| (e.id.as_str(), png)))
            .collect::<Result<std::collections::HashMap<_, _>, _>>()?;
        transaction.execute("DELETE FROM clipboard_items", [])?;
        {
            let mut statement = transaction.prepare(
                "INSERT INTO clipboard_items
                    (id, kind, content_hash, text, byte_size, pinned, created_at, last_used,
                     source_process, source_bundle, png)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            )?;
            for entry in entries {
                let (source_process, source_bundle) = match &entry.source {
                    Some(source) => (Some(source.process_name.clone()), source.bundle_id.clone()),
                    None => (None, None),
                };
                statement.execute(params![
                    entry.id,
                    entry.kind.as_str(),
                    entry.content_hash,
                    entry.text,
                    entry.byte_size as i64,
                    i64::from(entry.pinned),
                    entry.created_at,
                    entry.last_used,
                    source_process,
                    source_bundle,
                    image
                        .filter(|(id, bytes)| *id == entry.id
                            && entry.kind == ClipboardKind::Image
                            && bytes.len() == entry.byte_size
                            && bytes.len() <= ClipboardLimits::default().max_bytes)
                        .map(|(_, bytes)| bytes)
                        .or_else(|| retained
                            .get(entry.id.as_str())
                            .and_then(|png| png.as_deref())),
                ])?;
            }
        }
        transaction.commit()?;
        Ok(())
    }

    /// Adds one entry and applies the bounds in the same transaction.
    ///
    /// The rules are the ones [`crate::clipboard`] spells out, applied to what
    /// is actually stored: identical content moves to the top instead of being
    /// written twice, and pinned entries are never evicted.
    pub fn push_clipboard(
        &self,
        entry: ClipboardEntry,
        limits: &ClipboardLimits,
        now: i64,
    ) -> Result<PushOutcome, StoreError> {
        if limits.is_disabled() {
            return Ok(PushOutcome::Rejected {
                reason: RejectReason::Disabled,
            });
        }
        if !entry.is_storable() {
            return Ok(PushOutcome::Rejected {
                reason: RejectReason::Empty,
            });
        }
        if entry.byte_size > limits.max_bytes {
            return Ok(PushOutcome::Rejected {
                reason: RejectReason::TooLarge {
                    byte_size: entry.byte_size,
                    max_bytes: limits.max_bytes,
                },
            });
        }
        let mut history = self.clipboard_model(limits)?;
        let outcome = history.push(entry, now);
        if outcome.is_stored() {
            self.replace_clipboard_history(history.entries())?;
        }
        Ok(outcome)
    }

    /// Records a paste of a stored entry.
    pub fn touch_clipboard(&self, id: &str, now: i64) -> Result<bool, StoreError> {
        let changed = self.connection.execute(
            "UPDATE clipboard_items SET last_used = MAX(last_used, ?2) WHERE id = ?1",
            params![id, now],
        )?;
        Ok(changed > 0)
    }

    /// Pins or unpins an entry and returns the entries the bounds then dropped.
    pub fn set_clipboard_pinned(
        &self,
        id: &str,
        pinned: bool,
        limits: &ClipboardLimits,
    ) -> Result<Vec<ClipboardEntry>, StoreError> {
        let mut history = self.clipboard_model(limits)?;
        // Nothing to do when the entry is not there or already carries the
        // requested flag: the history is not rewritten for no reason.
        let unchanged = history.find(id).is_none_or(|entry| entry.pinned == pinned);
        if unchanged {
            return Ok(Vec::new());
        }
        let dropped = history.set_pinned(id, pinned);
        self.replace_clipboard_history(history.entries())?;
        Ok(dropped)
    }

    /// The stored history as the model, so the bounds are applied to what is
    /// really in the database rather than to a partial read.
    pub fn clipboard_model(
        &self,
        limits: &ClipboardLimits,
    ) -> Result<ClipboardHistory, StoreError> {
        let sql = format!(
            "SELECT {CLIPBOARD_COLUMNS} FROM clipboard_items
             ORDER BY pinned DESC, last_used DESC, id LIMIT ?1"
        );
        let mut statement = self.connection.prepare(&sql)?;
        let rows = statement.query_map(params![NO_LIMIT], clipboard_row)?;
        let mut entries = Vec::new();
        for row in rows {
            entries.push(row?);
        }
        Ok(ClipboardHistory::from_entries(*limits, entries))
    }

    pub fn remove_clipboard(&self, id: &str) -> Result<bool, StoreError> {
        let removed = self
            .connection
            .execute("DELETE FROM clipboard_items WHERE id = ?1", params![id])?;
        Ok(removed > 0)
    }

    /// Empties the history. Pinned entries survive unless the caller asks for a
    /// full clear. Returns how many rows were dropped.
    pub fn clear_clipboard(&self, keep_pinned: bool) -> Result<usize, StoreError> {
        let removed = if keep_pinned {
            self.connection
                .execute("DELETE FROM clipboard_items WHERE pinned = 0", [])?
        } else {
            self.connection.execute("DELETE FROM clipboard_items", [])?
        };
        Ok(removed)
    }
}
