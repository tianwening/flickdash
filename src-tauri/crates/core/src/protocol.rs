use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::model::PluginMode;
use crate::tree::RenderTree;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BootConfig {
    #[serde(default)]
    pub platform: String,
    #[serde(default)]
    pub locale: String,
    #[serde(default)]
    pub app_version: String,
    #[serde(default)]
    pub data_dir: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum HostMessage {
    Boot {
        config: BootConfig,
    },
    Start {
        #[serde(rename = "sessionId")]
        session_id: String,
        entry: String,
        mode: PluginMode,
        #[serde(default)]
        context: Value,
    },
    Dispatch {
        #[serde(rename = "sessionId")]
        session_id: String,
        #[serde(rename = "handlerId")]
        handler_id: String,
        #[serde(default)]
        args: Vec<Value>,
    },
    HostResult {
        #[serde(rename = "sessionId")]
        session_id: String,
        #[serde(rename = "callId")]
        call_id: u64,
        ok: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        value: Option<Value>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        error: Option<String>,
    },
    PopNavigation {
        #[serde(rename = "sessionId")]
        session_id: String,
    },
    Stop {
        #[serde(rename = "sessionId")]
        session_id: String,
    },
    Shutdown,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum RuntimeMessage {
    Ready {
        #[serde(rename = "nodeVersion")]
        node_version: String,
    },
    Render {
        #[serde(rename = "sessionId")]
        session_id: String,
        tree: RenderTree,
    },
    HostCall {
        #[serde(rename = "sessionId")]
        session_id: String,
        #[serde(rename = "callId")]
        call_id: u64,
        api: String,
        method: String,
        #[serde(default)]
        args: Vec<Value>,
    },
    CancelHostCall {
        #[serde(rename = "sessionId")]
        session_id: String,
        #[serde(rename = "callId")]
        call_id: u64,
    },
    Finished {
        #[serde(rename = "sessionId")]
        session_id: String,
    },
    Failed {
        #[serde(rename = "sessionId")]
        session_id: String,
        message: String,
    },
    Log {
        level: String,
        message: String,
    },
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn host_messages_use_camel_case_tags() {
        let message = HostMessage::Dispatch {
            session_id: "s1".into(),
            handler_id: "3:onAction".into(),
            args: vec![json!("x")],
        };
        let encoded = serde_json::to_value(&message).expect("encode");
        assert_eq!(encoded["type"], "dispatch");
        assert_eq!(encoded["sessionId"], "s1");
        assert_eq!(encoded["handlerId"], "3:onAction");

        let decoded: HostMessage = serde_json::from_value(encoded).expect("decode");
        assert_eq!(decoded, message);
    }

    #[test]
    fn start_message_carries_mode_and_context() {
        let message = HostMessage::Start {
            session_id: "s2".into(),
            entry: "/plugins/hello/greet.js".into(),
            mode: PluginMode::NoView,
            context: json!({"launchType": "userInitiated"}),
        };
        let encoded = serde_json::to_string(&message).expect("encode");
        assert!(encoded.contains("\"mode\":\"no-view\""));
        let decoded: HostMessage = serde_json::from_str(&encoded).expect("decode");
        assert_eq!(decoded, message);
    }

    #[test]
    fn runtime_messages_decode_from_wire_format() {
        let ready: RuntimeMessage =
            serde_json::from_str(r#"{"type":"ready","nodeVersion":"v24.0.0"}"#).expect("decode");
        assert_eq!(
            ready,
            RuntimeMessage::Ready {
                node_version: "v24.0.0".into()
            }
        );

        let render: RuntimeMessage = serde_json::from_str(
            r#"{"type":"render","sessionId":"s1","tree":{"children":[{"id":1,"type":"List","props":{},"children":[]}]}}"#,
        )
        .expect("decode");
        match render {
            RuntimeMessage::Render { session_id, tree } => {
                assert_eq!(session_id, "s1");
                assert_eq!(tree.children.len(), 1);
                assert_eq!(tree.children[0].kind, "List");
            }
            other => panic!("unexpected message: {other:?}"),
        }
    }

    #[test]
    fn cancel_host_call_decodes_from_wire_format() {
        let cancel: RuntimeMessage =
            serde_json::from_str(r#"{"type":"cancelHostCall","sessionId":"s1","callId":9}"#)
                .expect("decode");
        assert_eq!(
            cancel,
            RuntimeMessage::CancelHostCall {
                session_id: "s1".into(),
                call_id: 9,
            }
        );
    }

    #[test]
    fn host_result_omits_absent_fields() {
        let message = HostMessage::HostResult {
            session_id: "s1".into(),
            call_id: 7,
            ok: false,
            value: None,
            error: Some("denied".into()),
        };
        let encoded = serde_json::to_value(&message).expect("encode");
        assert_eq!(encoded["callId"], 7);
        assert_eq!(encoded["sessionId"], "s1");
        assert!(encoded.get("value").is_none());
        assert_eq!(encoded["error"], "denied");
    }

    #[test]
    fn a_host_result_carries_the_session_that_owns_the_call() {
        // The runtime counts its calls with one counter per process, and that
        // counter starts over when the runtime restarts. A result without the
        // session it belongs to could therefore answer the call of an
        // unrelated session.
        let message = HostMessage::HostResult {
            session_id: "s9".into(),
            call_id: 1,
            ok: true,
            value: Some(json!(true)),
            error: None,
        };
        let encoded = serde_json::to_value(&message).expect("encode");
        assert_eq!(encoded["sessionId"], "s9");
        let decoded: HostMessage = serde_json::from_value(encoded).expect("decode");
        assert_eq!(decoded, message);
    }
}
