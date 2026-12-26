use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex};

pub use flickdash_browser_bridge::protocol::BrowserTab;

/// Point-in-time snapshot of the in-memory browser tab session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrowserTabSnapshot {
    pub connected: bool,
    pub tabs: Vec<BrowserTab>,
    pub frontmost: Option<BrowserTab>,
}

/// In-memory browser tab session bridge. Tabs are never persisted or logged.
#[derive(Debug, Default, Clone)]
pub struct BrowserTabSession {
    tabs: Arc<Mutex<Vec<BrowserTab>>>,
    connected: Arc<Mutex<bool>>,
}

/// Stable error code for a call that needs a connected browser extension.
pub const ERR_NOT_CONNECTED: &str = "error.browser_extension.not_connected";

#[allow(dead_code)]
impl BrowserTabSession {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set_connected(&self, connected: bool) {
        if let Ok(mut guard) = self.connected.lock() {
            *guard = connected;
        }
        if !connected {
            if let Ok(mut tabs) = self.tabs.lock() {
                tabs.clear();
            }
        }
    }

    pub fn is_connected(&self) -> bool {
        self.connected.lock().map(|g| *g).unwrap_or(false)
    }

    /// Fails when no browser extension is connected.
    ///
    /// The host answers a call about the browser tabs with this code instead
    /// of an empty list, so a plugin can tell "no browser is connected" from
    /// "the browser has no tabs".
    pub fn require_connected(&self) -> Result<(), String> {
        if self.is_connected() {
            Ok(())
        } else {
            Err(ERR_NOT_CONNECTED.to_string())
        }
    }

    /// Reserved for `BrowserExtension.getTabs` in `plugin-runtime/src/api.js`.
    /// Returns an empty list gracefully when no extension is connected.
    pub fn get_tabs(&self) -> Vec<BrowserTab> {
        if !self.is_connected() {
            return Vec::new();
        }
        self.tabs.lock().map(|g| g.clone()).unwrap_or_default()
    }

    /// Reserved for `getFrontmostBrowserTab` in `plugin-runtime/src/api.js`.
    pub fn get_frontmost_tab(&self) -> Option<BrowserTab> {
        self.get_tabs().into_iter().find(|tab| tab.active)
    }

    /// Looks up a tab by ID while connected.
    pub fn find_tab(&self, tab_id: i64) -> Option<BrowserTab> {
        self.get_tabs().into_iter().find(|tab| tab.id == tab_id)
    }

    /// Returns a consistent snapshot suitable for host diagnostics or bridge dispatch.
    pub fn snapshot(&self) -> BrowserTabSnapshot {
        let connected = self.is_connected();
        let tabs = if connected {
            self.tabs.lock().map(|g| g.clone()).unwrap_or_default()
        } else {
            Vec::new()
        };
        let frontmost = tabs.iter().find(|tab| tab.active).cloned();
        BrowserTabSnapshot {
            connected,
            tabs,
            frontmost,
        }
    }

    /// Replaces the current tab snapshot only when connected.
    pub fn replace_tabs(&self, items: Vec<BrowserTab>) {
        if !self.is_connected() {
            return;
        }
        if let Ok(mut tabs) = self.tabs.lock() {
            *tabs = items;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn degrades_gracefully_when_disconnected() {
        let session = BrowserTabSession::new();
        assert!(!session.is_connected());
        assert!(session.get_tabs().is_empty());
        assert!(session.get_frontmost_tab().is_none());
        assert_eq!(
            session.require_connected().unwrap_err(),
            ERR_NOT_CONNECTED.to_string()
        );
    }

    #[test]
    fn keeps_the_frontmost_tab_of_the_snapshot() {
        let session = BrowserTabSession::new();
        session.set_connected(true);
        session.replace_tabs(vec![
            BrowserTab {
                id: 10,
                window_id: 1,
                title: "Example".into(),
                url: "https://example.com".into(),
                active: true,
                favicon_url: None,
            },
            BrowserTab {
                id: 11,
                window_id: 1,
                title: "Other".into(),
                url: "https://rust-lang.org".into(),
                active: false,
                favicon_url: None,
            },
        ]);
        assert_eq!(session.get_tabs().len(), 2);
        assert_eq!(session.get_frontmost_tab().expect("active").id, 10);

        session.set_connected(false);
        assert!(session.get_tabs().is_empty());
    }

    #[test]
    fn a_snapshot_holds_the_tabs_and_the_frontmost_one() {
        let session = BrowserTabSession::new();
        session.set_connected(true);
        session.replace_tabs(vec![BrowserTab {
            id: 42,
            window_id: 2,
            title: "Docs".into(),
            url: "https://example.org".into(),
            active: false,
            favicon_url: None,
        }]);
        assert!(session.get_frontmost_tab().is_none());
        assert_eq!(session.find_tab(42).expect("tab").title, "Docs");

        let snap = session.snapshot();
        assert!(snap.connected);
        assert_eq!(snap.tabs.len(), 1);
        assert!(snap.frontmost.is_none());
    }

    #[test]
    fn a_tab_is_written_with_the_names_the_extension_uses() {
        let tab = BrowserTab {
            id: 3,
            window_id: 9,
            title: "Example".into(),
            url: "https://example.com".into(),
            active: true,
            favicon_url: Some("https://example.com/icon.png".into()),
        };
        let json = serde_json::to_string(&tab).expect("serialize");
        assert!(json.contains("\"windowId\":9"));
        assert!(json.contains("\"faviconUrl\""));
    }
}
