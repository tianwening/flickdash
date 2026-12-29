//! The messages that travel over the browser bridge.
//!
//! Three peers use the protocol: the app, the native messaging host and the
//! browser extension. The host is a transparent proxy, so the app and the
//! extension exchange the same messages without knowing each other.

use serde::{Deserialize, Serialize};

/// The requests the app sends to a browser.
pub const METHODS: [&str; 3] = ["listTabs", "activateTab", "closeTab"];

/// One browser tab as the extension reports it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrowserTab {
    /// The tab id inside its browser. It is only unique per browser.
    pub id: i64,
    /// The window the tab lives in.
    #[serde(rename = "windowId", default)]
    pub window_id: i64,
    /// The title of the page.
    pub title: String,
    /// The address of the page.
    pub url: String,
    /// Whether the tab is the one the user is looking at.
    #[serde(default)]
    pub active: bool,
    /// The icon of the page, when the browser offers one.
    #[serde(
        rename = "faviconUrl",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub favicon_url: Option<String>,
}

/// What a browser tells the app when it connects.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hello {
    /// The family of the browser, for example `chrome` or `firefox`.
    pub browser: String,
    /// The version of the browser.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    /// The profile of the browser, when the extension can name it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<String>,
    /// The id of the extension that opened the connection.
    #[serde(
        rename = "extensionId",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub extension_id: Option<String>,
}

/// A message on the bridge.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum BridgeMessage {
    /// The first message of a connection. It carries the secret that the app
    /// wrote into its descriptor file, so only a process that can read the
    /// file of the user may talk to the app.
    Auth {
        /// The secret of the running app.
        token: String,
    },
    /// The extension connected and names the browser it belongs to.
    Hello {
        /// The family of the browser.
        browser: String,
        /// The version of the browser.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        version: Option<String>,
        /// The profile of the browser.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        profile: Option<String>,
        /// The id of the extension.
        #[serde(
            rename = "extensionId",
            default,
            skip_serializing_if = "Option::is_none"
        )]
        extension_id: Option<String>,
    },
    /// The app asks the browser to do something.
    Request {
        /// The id that the answer carries back.
        id: String,
        /// The method to call, one of [`METHODS`].
        method: String,
        /// The tab the method works on.
        #[serde(rename = "tabId", default, skip_serializing_if = "Option::is_none")]
        tab_id: Option<i64>,
    },
    /// The browser answers a request.
    Response {
        /// The id of the answered request.
        id: String,
        /// Whether the call succeeded.
        ok: bool,
        /// The tabs of a successful `listTabs` call.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        result: Option<Vec<BrowserTab>>,
        /// Why the call failed.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        error: Option<String>,
    },
}

impl BridgeMessage {
    /// The hello of a message, when it carries one.
    pub fn hello(&self) -> Option<Hello> {
        match self {
            Self::Hello {
                browser,
                version,
                profile,
                extension_id,
            } => Some(Hello {
                browser: browser.clone(),
                version: version.clone(),
                profile: profile.clone(),
                extension_id: extension_id.clone(),
            }),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_request_is_written_in_the_way_the_extension_expects() {
        let message = BridgeMessage::Request {
            id: "7".into(),
            method: "activateTab".into(),
            tab_id: Some(42),
        };
        let json = serde_json::to_string(&message).expect("serialize");
        assert_eq!(
            json,
            r#"{"type":"request","id":"7","method":"activateTab","tabId":42}"#
        );
    }

    #[test]
    fn a_list_request_has_no_tab() {
        let message = BridgeMessage::Request {
            id: "1".into(),
            method: "listTabs".into(),
            tab_id: None,
        };
        let json = serde_json::to_string(&message).expect("serialize");
        assert_eq!(json, r#"{"type":"request","id":"1","method":"listTabs"}"#);
    }

    #[test]
    fn a_hello_round_trips() {
        let message = BridgeMessage::Hello {
            browser: "chrome".into(),
            version: Some("120.0".into()),
            profile: None,
            extension_id: Some("abcdef".into()),
        };
        let json = serde_json::to_string(&message).expect("serialize");
        assert!(json.contains("\"extensionId\":\"abcdef\""));
        let back: BridgeMessage = serde_json::from_str(&json).expect("parse");
        assert_eq!(back, message);
    }

    #[test]
    fn a_response_carries_tabs() {
        let message = BridgeMessage::Response {
            id: "3".into(),
            ok: true,
            result: Some(vec![BrowserTab {
                id: 1,
                window_id: 2,
                title: "Example".into(),
                url: "https://example.com".into(),
                active: true,
                favicon_url: None,
            }]),
            error: None,
        };
        let json = serde_json::to_string(&message).expect("serialize");
        let back: BridgeMessage = serde_json::from_str(&json).expect("parse");
        assert_eq!(back, message);
    }

    #[test]
    fn an_unknown_message_is_rejected() {
        assert!(serde_json::from_str::<BridgeMessage>(r#"{"type":"nope"}"#).is_err());
    }
}
