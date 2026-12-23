//! Thin cross-platform clipboard read/write and change-detection adapter.
//!
//! Tests and unattended runs use [`MemoryClipboardBackend`] so real user
//! clipboard contents are never read or modified.

use std::sync::{Arc, Mutex};
use thiserror::Error;

/// Maximum text size accepted by the clipboard adapter (4 MiB).
pub const MAX_CLIPBOARD_TEXT_BYTES: usize = 4 * 1024 * 1024;

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum ClipboardError {
    #[error("clipboard access is disabled")]
    Disabled,
    #[error("clipboard backend is unsupported on this platform")]
    Unsupported,
    #[error("clipboard text exceeds {limit} bytes (got {size})")]
    TooLarge { size: usize, limit: usize },
    #[error("clipboard backend error")]
    Backend,
}

/// Platform-agnostic clipboard read/write and change-count interface.
pub trait ClipboardBackend: Send + Sync {
    /// Monotonic counter incremented when clipboard contents change.
    fn change_count(&self) -> Result<u64, ClipboardError>;
    /// Reads the current plain-text representation, if any.
    fn read_text(&self) -> Result<Option<String>, ClipboardError>;
    /// Replaces the clipboard plain-text content.
    fn write_text(&self, text: &str) -> Result<(), ClipboardError>;
}

#[derive(Debug, Default)]
struct MemoryState {
    change_count: u64,
    text: Option<String>,
}

/// In-memory clipboard backend for tests and `FLICKDASH_CLIPBOARD=memory`.
#[derive(Debug, Clone, Default)]
pub struct MemoryClipboardBackend {
    state: Arc<Mutex<MemoryState>>,
}

impl MemoryClipboardBackend {
    pub fn new() -> Self {
        Self::default()
    }

    /// Simulates an external copy event in tests.
    pub fn simulate_copy(&self, text: impl Into<String>) -> Result<u64, ClipboardError> {
        let text = text.into();
        if text.len() > MAX_CLIPBOARD_TEXT_BYTES {
            return Err(ClipboardError::TooLarge {
                size: text.len(),
                limit: MAX_CLIPBOARD_TEXT_BYTES,
            });
        }
        let mut state = self.state.lock().map_err(|_| ClipboardError::Backend)?;
        state.change_count = state.change_count.saturating_add(1);
        state.text = Some(text);
        Ok(state.change_count)
    }
}

impl ClipboardBackend for MemoryClipboardBackend {
    fn change_count(&self) -> Result<u64, ClipboardError> {
        let state = self.state.lock().map_err(|_| ClipboardError::Backend)?;
        Ok(state.change_count)
    }

    fn read_text(&self) -> Result<Option<String>, ClipboardError> {
        let state = self.state.lock().map_err(|_| ClipboardError::Backend)?;
        Ok(state.text.clone())
    }

    fn write_text(&self, text: &str) -> Result<(), ClipboardError> {
        if text.len() > MAX_CLIPBOARD_TEXT_BYTES {
            return Err(ClipboardError::TooLarge {
                size: text.len(),
                limit: MAX_CLIPBOARD_TEXT_BYTES,
            });
        }
        let mut state = self.state.lock().map_err(|_| ClipboardError::Backend)?;
        state.change_count = state.change_count.saturating_add(1);
        state.text = Some(text.to_owned());
        Ok(())
    }
}

/// Gated system clipboard backend stub that refuses access when disabled.
#[derive(Debug, Clone, Copy)]
pub struct SystemClipboardBackend {
    enabled: bool,
}

impl SystemClipboardBackend {
    pub const fn new(enabled: bool) -> Self {
        Self { enabled }
    }

    pub const fn is_enabled(&self) -> bool {
        self.enabled
    }
}

impl Default for SystemClipboardBackend {
    fn default() -> Self {
        Self::new(false)
    }
}

impl ClipboardBackend for SystemClipboardBackend {
    fn change_count(&self) -> Result<u64, ClipboardError> {
        if !self.enabled {
            return Err(ClipboardError::Disabled);
        }
        Err(ClipboardError::Unsupported)
    }

    fn read_text(&self) -> Result<Option<String>, ClipboardError> {
        if !self.enabled {
            return Err(ClipboardError::Disabled);
        }
        Err(ClipboardError::Unsupported)
    }

    fn write_text(&self, text: &str) -> Result<(), ClipboardError> {
        if !self.enabled {
            return Err(ClipboardError::Disabled);
        }
        if text.len() > MAX_CLIPBOARD_TEXT_BYTES {
            return Err(ClipboardError::TooLarge {
                size: text.len(),
                limit: MAX_CLIPBOARD_TEXT_BYTES,
            });
        }
        Err(ClipboardError::Unsupported)
    }
}

/// Change-detection wrapper around any [`ClipboardBackend`].
///
/// Reads clipboard text only when `change_count` advances past the last seen
/// value, preventing redundant reads and accidental loops.
#[derive(Debug)]
pub struct ClipboardMonitor<B> {
    backend: B,
    last_change_count: Option<u64>,
}

impl<B: ClipboardBackend> ClipboardMonitor<B> {
    pub fn new(backend: B) -> Self {
        Self {
            backend,
            last_change_count: None,
        }
    }

    /// Initializes the baseline change count without reading current text.
    pub fn sync_baseline(&mut self) -> Result<u64, ClipboardError> {
        let count = self.backend.change_count()?;
        self.last_change_count = Some(count);
        Ok(count)
    }

    /// Checks whether the clipboard changed since the last poll and returns
    /// the new text when available.
    pub fn poll_change(&mut self) -> Result<Option<String>, ClipboardError> {
        let current = self.backend.change_count()?;
        if self.last_change_count == Some(current) {
            return Ok(None);
        }
        self.last_change_count = Some(current);
        let text = self.backend.read_text()?;
        if let Some(ref value) = text {
            if value.len() > MAX_CLIPBOARD_TEXT_BYTES {
                return Err(ClipboardError::TooLarge {
                    size: value.len(),
                    limit: MAX_CLIPBOARD_TEXT_BYTES,
                });
            }
        }
        Ok(text)
    }

    /// Writes text and advances the baseline so the monitor does not re-record
    /// its own write as an external copy.
    pub fn write_and_sync(&mut self, text: &str) -> Result<(), ClipboardError> {
        self.backend.write_text(text)?;
        let count = self.backend.change_count()?;
        self.last_change_count = Some(count);
        Ok(())
    }

    pub fn backend(&self) -> &B {
        &self.backend
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn monitor_detects_changes_and_skips_duplicates() {
        let backend = MemoryClipboardBackend::new();
        let mut monitor = ClipboardMonitor::new(backend.clone());
        assert_eq!(monitor.sync_baseline().unwrap(), 0);
        assert_eq!(monitor.poll_change().unwrap(), None);

        backend.simulate_copy("hello").unwrap();
        assert_eq!(monitor.poll_change().unwrap(), Some("hello".to_owned()));
        assert_eq!(monitor.poll_change().unwrap(), None);
    }

    #[test]
    fn write_and_sync_prevents_self_echo() {
        let backend = MemoryClipboardBackend::new();
        let mut monitor = ClipboardMonitor::new(backend);
        monitor.write_and_sync("internal").unwrap();
        assert_eq!(monitor.poll_change().unwrap(), None);
    }

    #[test]
    fn oversized_text_is_rejected_without_leaking_content() {
        let backend = MemoryClipboardBackend::new();
        let oversized = "x".repeat(MAX_CLIPBOARD_TEXT_BYTES + 1);
        let err = backend.write_text(&oversized).unwrap_err();
        assert_eq!(
            err,
            ClipboardError::TooLarge {
                size: MAX_CLIPBOARD_TEXT_BYTES + 1,
                limit: MAX_CLIPBOARD_TEXT_BYTES,
            }
        );
        assert!(!err.to_string().contains("xxx"));
    }

    #[test]
    fn system_backend_is_disabled_by_default() {
        let backend = SystemClipboardBackend::default();
        assert!(!backend.is_enabled());
        assert_eq!(backend.change_count(), Err(ClipboardError::Disabled));
        assert_eq!(backend.read_text(), Err(ClipboardError::Disabled));
        assert_eq!(backend.write_text("hi"), Err(ClipboardError::Disabled));
    }
}
