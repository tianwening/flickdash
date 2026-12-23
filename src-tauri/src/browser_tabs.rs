use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrowserTab {
    pub id: i64,
    #[serde(rename = "windowId")]
    pub window_id: i64,
    pub title: String,
    pub url: String,
    pub active: bool,
}

#[allow(dead_code)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "method", rename_all = "camelCase")]
pub enum TabRequest {
    ListTabs { id: String },
    ActivateTab { id: String, #[serde(rename = "tabId")] tab_id: i64 },
    CloseTab { id: String, #[serde(rename = "tabId")] tab_id: i64 },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TabResponse {
    pub id: String,
    pub ok: bool,
    #[serde(default)]
    pub result: Option<Vec<BrowserTab>>,
    #[serde(default)]
    pub error: Option<String>,
}

/// In-memory browser tab session bridge. Tabs are never persisted or logged.
#[derive(Debug, Default, Clone)]
pub struct BrowserTabSession {
    tabs: Arc<Mutex<Vec<BrowserTab>>>,
    connected: Arc<Mutex<bool>>,
}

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

    /// Updates the in-memory tab snapshot from a Native Messaging response.
    pub fn apply_response(&self, resp: TabResponse) -> Result<(), String> {
        if !resp.ok {
            return Err(resp.error.unwrap_or_else(|| "extension error".into()));
        }
        if let Some(items) = resp.result {
            if let Ok(mut tabs) = self.tabs.lock() {
                *tabs = items;
            }
        }
        Ok(())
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
    }

    #[test]
    fn round_trips_protocol_and_frontmost_tab() {
        let req = TabRequest::ListTabs { id: "1".into() };
        let json = serde_json::to_string(&req).expect("serialize");
        assert!(json.contains("listTabs"));

        let session = BrowserTabSession::new();
        session.set_connected(true);
        let resp = TabResponse {
            id: "1".into(),
            ok: true,
            result: Some(vec![
                BrowserTab {
                    id: 10,
                    window_id: 1,
                    title: "Example".into(),
                    url: "https://example.com".into(),
                    active: true,
                },
                BrowserTab {
                    id: 11,
                    window_id: 1,
                    title: "Other".into(),
                    url: "https://rust-lang.org".into(),
                    active: false,
                },
            ]),
            error: None,
        };
        session.apply_response(resp).expect("apply");
        assert_eq!(session.get_tabs().len(), 2);
        assert_eq!(session.get_frontmost_tab().expect("active").id, 10);

        session.set_connected(false);
        assert!(session.get_tabs().is_empty());
    }
}
